//! Shared codec-level event types.

#[cfg(test)]
mod tests;

use crate::{EventEnvelope, EventHash, EventPayload};

/// Canonical body bytes and content-addressed hash of an encoded event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedEvent {
    body: Vec<u8>,
    hash: EventHash,
}

impl EncodedEvent {
    /// Returns the canonical CBOR body bytes.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Returns the event's content hash.
    pub const fn hash(&self) -> EventHash {
        self.hash
    }
}

/// A decoded immutable event and the hash of its canonical body bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedEvent {
    envelope: EventEnvelope,
    hash: EventHash,
}

impl DecodedEvent {
    /// Returns the decoded envelope.
    pub fn envelope(&self) -> &EventEnvelope {
        &self.envelope
    }

    /// Returns the content hash computed from the canonical body bytes.
    pub const fn hash(&self) -> EventHash {
        self.hash
    }

    /// Consumes the decoded event and returns its envelope.
    pub fn into_envelope(self) -> EventEnvelope {
        self.envelope
    }

    /// Decodes the payload using a typed payload implementation.
    pub fn decode_payload<P: EventPayload>(&self) -> Result<P, self::decoding::TypedDecodeError> {
        self::decoding::decode_payload(&self.envelope)
    }
}

pub use decoding::{EventDecodeError, TypedDecodeError, decode_event, decode_payload};
pub use encoding::{encode_event, encode_event_body};

mod decoding;
mod encoding;
