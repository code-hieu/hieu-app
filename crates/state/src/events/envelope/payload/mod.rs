#[cfg(test)]
mod tests;

use std::fmt;

use thiserror::Error;

use super::kind::{EventType, SchemaVersion};

mod value;

pub use value::{EventInteger, EventMap, EventMapError, EventValue};

/// Stable type and payload schema version for an event payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventDescriptor {
    event_type: EventType,
    schema_version: SchemaVersion,
}

impl EventDescriptor {
    /// Creates a descriptor from already validated components.
    pub const fn new(event_type: EventType, schema_version: SchemaVersion) -> Self {
        Self {
            event_type,
            schema_version,
        }
    }

    /// The event type wire identifier.
    pub fn event_type(&self) -> &EventType {
        &self.event_type
    }

    /// The payload schema version.
    pub const fn schema_version(&self) -> SchemaVersion {
        self.schema_version
    }
}

/// A typed event payload encoded as restricted event values.
pub trait EventPayload: Sized {
    /// Event type and schema version used by this payload.
    fn descriptor() -> EventDescriptor;

    /// Converts the typed payload into an event value.
    fn to_value(&self) -> EventValue;

    /// Converts an event value back into this payload, validating its shape.
    fn from_value(value: EventValue) -> Result<Self, PayloadError>;
}

/// Why an event value is not a valid payload for its event type.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub struct PayloadError {
    reason: String,
}

impl PayloadError {
    /// Creates a payload error with a human-readable reason.
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            reason: reason.into(),
        }
    }

    /// Returns the diagnostic reason.
    pub fn reason(&self) -> &str {
        &self.reason
    }
}

impl fmt::Display for PayloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "invalid event payload: {}", self.reason)
    }
}
