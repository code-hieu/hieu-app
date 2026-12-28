#[cfg(test)]
mod tests;

use std::{cmp::Ordering, collections::HashSet};

use ciborium::{Value, value::CanonicalValue};
use thiserror::Error;

/// A canonical integer value for event payloads.
///
/// Nonnegative signed inputs are stored in the unsigned form so each numeric
/// value has one representation. The internal representation is private.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EventInteger(IntegerRepr);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum IntegerRepr {
    Unsigned(u64),
    Negative(i64),
}

impl EventInteger {
    /// Creates an unsigned integer.
    pub const fn from_u64(value: u64) -> Self {
        Self(IntegerRepr::Unsigned(value))
    }

    /// Creates an integer, normalizing nonnegative values to unsigned form.
    pub const fn from_i64(value: i64) -> Self {
        if value < 0 {
            Self(IntegerRepr::Negative(value))
        } else {
            Self(IntegerRepr::Unsigned(value as u64))
        }
    }

    /// Returns the value if it is nonnegative.
    pub const fn as_u64(self) -> Option<u64> {
        match self.0 {
            IntegerRepr::Unsigned(value) => Some(value),
            IntegerRepr::Negative(_) => None,
        }
    }

    /// Returns the value if it fits in a signed 64-bit integer.
    pub const fn as_i64(self) -> Option<i64> {
        match self.0 {
            IntegerRepr::Unsigned(value) if value <= i64::MAX as u64 => Some(value as i64),
            IntegerRepr::Unsigned(_) => None,
            IntegerRepr::Negative(value) => Some(value),
        }
    }
}

/// A restricted event value.
///
/// Maps and integers use opaque types so duplicate/unsorted keys and
/// noncanonical integer representations cannot be constructed directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventValue {
    Null,
    Bool(bool),
    Integer(EventInteger),
    Text(String),
    Bytes(Vec<u8>),
    Array(Vec<EventValue>),
    Map(EventMap),
}

/// Why an event map could not be constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EventMapError {
    #[error("duplicate event map key")]
    DuplicateKey,
}

/// A map with unique text keys stored in canonical CBOR key order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventMap {
    entries: Vec<(String, EventValue)>,
}

impl EventMap {
    /// Builds a map, rejecting duplicate keys and sorting entries canonically.
    pub fn new(
        entries: impl IntoIterator<Item = (String, EventValue)>,
    ) -> Result<Self, EventMapError> {
        let mut entries: Vec<_> = entries.into_iter().collect();
        let mut seen = HashSet::new();
        for (key, _) in &entries {
            if !seen.insert(key.as_str()) {
                return Err(EventMapError::DuplicateKey);
            }
        }
        entries.sort_by(|(left, _), (right, _)| compare_keys(left, right));
        Ok(Self { entries })
    }

    /// Iterates entries in canonical key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &EventValue)> {
        self.entries
            .iter()
            .map(|(key, value)| (key.as_str(), value))
    }

    /// Looks up a value by key.
    pub fn get(&self, key: &str) -> Option<&EventValue> {
        self.entries
            .binary_search_by(|(stored, _)| compare_keys(stored, key))
            .ok()
            .map(|index| &self.entries[index].1)
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the map is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn compare_keys(left: &str, right: &str) -> Ordering {
    CanonicalValue::from(Value::Text(left.to_owned()))
        .cmp(&CanonicalValue::from(Value::Text(right.to_owned())))
}
