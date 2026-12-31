#[cfg(test)]
mod tests;

use std::{cmp::Ordering, collections::HashSet};

use ciborium::{Value, value::CanonicalValue};
use thiserror::Error;

use super::PayloadError;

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

impl EventValue {
    /// Extracts an array with exactly `N` elements.
    pub fn into_array<const N: usize>(self, field: &str) -> Result<[EventValue; N], PayloadError> {
        let EventValue::Array(items) = self else {
            return Err(PayloadError::new(format!("{field} must be an array")));
        };
        let actual = items.len();
        items
            .try_into()
            .map_err(|_| PayloadError::new(format!("{field} must have {N} elements, got {actual}")))
    }

    /// Extracts text.
    pub fn into_text(self, field: &str) -> Result<String, PayloadError> {
        match self {
            EventValue::Text(text) => Ok(text),
            _ => Err(PayloadError::new(format!("{field} must be text"))),
        }
    }

    /// Extracts bytes.
    pub fn into_bytes(self, field: &str) -> Result<Vec<u8>, PayloadError> {
        match self {
            EventValue::Bytes(bytes) => Ok(bytes),
            _ => Err(PayloadError::new(format!("{field} must be bytes"))),
        }
    }

    /// Extracts a fixed-size byte array.
    pub fn into_byte_array<const N: usize>(self, field: &str) -> Result<[u8; N], PayloadError> {
        let bytes = self.into_bytes(field)?;
        let actual = bytes.len();
        bytes
            .try_into()
            .map_err(|_| PayloadError::new(format!("{field} must be {N} bytes, got {actual}")))
    }

    /// Extracts an integer.
    pub fn into_integer(self, field: &str) -> Result<EventInteger, PayloadError> {
        match self {
            EventValue::Integer(integer) => Ok(integer),
            _ => Err(PayloadError::new(format!("{field} must be an integer"))),
        }
    }

    /// Extracts an unsigned 64-bit integer.
    pub fn into_u64(self, field: &str) -> Result<u64, PayloadError> {
        self.into_integer(field)?
            .as_u64()
            .ok_or_else(|| PayloadError::new(format!("{field} must be unsigned")))
    }

    /// Extracts a signed 64-bit integer.
    pub fn into_i64(self, field: &str) -> Result<i64, PayloadError> {
        self.into_integer(field)?.as_i64().ok_or_else(|| {
            PayloadError::new(format!("{field} must fit in a signed 64-bit integer"))
        })
    }

    /// Extracts a boolean.
    pub fn into_bool(self, field: &str) -> Result<bool, PayloadError> {
        match self {
            EventValue::Bool(value) => Ok(value),
            _ => Err(PayloadError::new(format!("{field} must be a boolean"))),
        }
    }

    /// Extracts a map.
    pub fn into_map(self, field: &str) -> Result<EventMap, PayloadError> {
        match self {
            EventValue::Map(map) => Ok(map),
            _ => Err(PayloadError::new(format!("{field} must be a map"))),
        }
    }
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
