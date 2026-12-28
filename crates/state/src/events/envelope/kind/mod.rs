#[cfg(test)]
mod tests;

use std::{fmt, str::FromStr};

use thiserror::Error;

/// Maximum wire-identifier length of an event type.
pub const MAX_EVENT_TYPE_LEN: usize = 128;

/// Positive schema version for one event type's payload semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SchemaVersion(u16);

impl fmt::Display for SchemaVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

impl SchemaVersion {
    /// Creates a schema version, rejecting zero.
    pub const fn new(value: u16) -> Option<Self> {
        if value == 0 { None } else { Some(Self(value)) }
    }

    /// Returns the numeric version.
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// A validated, stable wire identifier for an event kind.
///
/// Identifiers contain one or more dot-separated segments. Each segment begins
/// with an ASCII lowercase letter and continues with lowercase letters, digits,
/// or underscores. Unknown valid identifiers are preserved for forward-compatible
/// storage and forwarding.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventType(String);

impl EventType {
    /// Parses and validates an event type identifier.
    pub fn new(value: &str) -> Result<Self, EventTypeError> {
        if value.is_empty() {
            return Err(EventTypeError::Empty);
        }
        if value.len() > MAX_EVENT_TYPE_LEN {
            return Err(EventTypeError::TooLong {
                limit: MAX_EVENT_TYPE_LEN,
            });
        }
        if !value.split('.').all(valid_segment) {
            return Err(EventTypeError::InvalidSegment);
        }
        Ok(Self(value.to_owned()))
    }

    /// Returns the wire identifier.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn valid_segment(segment: &str) -> bool {
    let mut bytes = segment.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

impl fmt::Display for EventType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl FromStr for EventType {
    type Err = EventTypeError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::new(value)
    }
}

/// Why an event type identifier is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EventTypeError {
    #[error("event type must not be empty")]
    Empty,
    #[error("event type exceeds maximum length {limit}")]
    TooLong { limit: usize },
    #[error(
        "event type segments must start with a lowercase letter and use lowercase letters, digits, or underscores"
    )]
    InvalidSegment,
}
