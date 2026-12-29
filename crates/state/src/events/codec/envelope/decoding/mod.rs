#[cfg(test)]
mod tests;

use thiserror::Error;

use crate::{ActorId, ActorSeq, LamportCounter, SchemaVersion};

use super::super::values::{EventCodecError, decode_event_value};
use super::DecodedEvent;
use crate::{
    EventEnvelope, EventEnvelopeError, EventPayload, EventType, EventTypeError, EventValue,
    PayloadError, hash_event_body,
};

/// Decodes canonical CBOR event body bytes and computes their hash.
pub fn decode_event(bytes: &[u8]) -> Result<DecodedEvent, EventDecodeError> {
    let value = decode_event_value(bytes)?;
    let EventValue::Array(fields) = value else {
        return Err(EventDecodeError::NotArray);
    };
    if fields.len() != 6 {
        return Err(EventDecodeError::Length {
            actual: fields.len(),
        });
    }
    let mut fields = fields.into_iter();

    let schema_version = match fields.next().expect("length checked") {
        EventValue::Integer(integer) => integer
            .as_u64()
            .and_then(|value| u16::try_from(value).ok())
            .and_then(SchemaVersion::new)
            .ok_or(EventDecodeError::InvalidSchemaVersion)?,
        _ => return Err(EventDecodeError::InvalidField("schema_version")),
    };
    let event_type = match fields.next().expect("length checked") {
        EventValue::Text(text) => EventType::new(&text)?,
        _ => return Err(EventDecodeError::InvalidField("event_type")),
    };
    let actor_id = match fields.next().expect("length checked") {
        EventValue::Bytes(bytes) => {
            let bytes: [u8; 16] = bytes
                .try_into()
                .map_err(|_| EventDecodeError::InvalidActorId)?;
            ActorId::from_uuid(uuid::Uuid::from_bytes(bytes))
        }
        _ => return Err(EventDecodeError::InvalidField("actor_id")),
    };
    let seq = match fields.next().expect("length checked") {
        EventValue::Integer(integer) => integer
            .as_u64()
            .and_then(ActorSeq::new)
            .ok_or(EventDecodeError::InvalidSequence)?,
        _ => return Err(EventDecodeError::InvalidField("seq")),
    };
    let lamport = match fields.next().expect("length checked") {
        EventValue::Integer(integer) => integer
            .as_u64()
            .filter(|&value| value != 0)
            .and_then(LamportCounter::new)
            .ok_or(EventDecodeError::InvalidLamport)?,
        _ => return Err(EventDecodeError::InvalidField("lamport")),
    };
    let payload = fields.next().expect("length checked");
    let envelope = EventEnvelope::new(schema_version, event_type, actor_id, seq, lamport, payload)
        .map_err(|error| match error {
            EventEnvelopeError::ZeroLamport => EventDecodeError::InvalidLamport,
        })?;
    Ok(DecodedEvent {
        envelope,
        hash: hash_event_body(bytes),
    })
}

/// Decodes a typed payload from an envelope with a matching descriptor.
pub fn decode_payload<P: EventPayload>(envelope: &EventEnvelope) -> Result<P, TypedDecodeError> {
    let descriptor = P::descriptor();
    if envelope.event_type() != descriptor.event_type() {
        return Err(TypedDecodeError::WrongEventType {
            expected: descriptor.event_type().clone(),
            actual: envelope.event_type().clone(),
        });
    }
    if envelope.schema_version() != descriptor.schema_version() {
        return Err(TypedDecodeError::UnsupportedSchemaVersion {
            event_type: envelope.event_type().clone(),
            expected: descriptor.schema_version(),
            actual: envelope.schema_version(),
        });
    }
    P::from_value(envelope.payload().clone()).map_err(TypedDecodeError::InvalidPayload)
}

/// Why canonical event bytes could not be decoded into an envelope.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EventDecodeError {
    #[error(transparent)]
    Codec(#[from] EventCodecError),
    #[error("event envelope must be a CBOR array")]
    NotArray,
    #[error("event envelope must have 6 fields, got {actual}")]
    Length { actual: usize },
    #[error("invalid envelope field: {0}")]
    InvalidField(&'static str),
    #[error("invalid event schema version")]
    InvalidSchemaVersion,
    #[error(transparent)]
    InvalidEventType(#[from] EventTypeError),
    #[error("invalid event actor ID")]
    InvalidActorId,
    #[error("invalid actor sequence")]
    InvalidSequence,
    #[error("invalid event Lamport counter")]
    InvalidLamport,
}

/// Why an envelope could not be decoded as a specific typed payload.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TypedDecodeError {
    #[error("wrong event type: expected {expected}, got {actual}")]
    WrongEventType {
        expected: EventType,
        actual: EventType,
    },
    #[error("unsupported schema version for {event_type}: expected {expected}, got {actual}")]
    UnsupportedSchemaVersion {
        event_type: EventType,
        expected: SchemaVersion,
        actual: SchemaVersion,
    },
    #[error(transparent)]
    InvalidPayload(#[from] PayloadError),
}
