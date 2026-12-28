#[cfg(test)]
mod tests;

use thiserror::Error;

use crate::{ActorId, ActorSeq, EventKey, LamportCounter};

mod kind;
mod payload;

pub use kind::{EventType, EventTypeError, MAX_EVENT_TYPE_LEN, SchemaVersion};
pub use payload::{
    EventDescriptor, EventInteger, EventMap, EventMapError, EventPayload, EventValue, PayloadError,
};

/// Immutable content of an event before canonical encoding and hashing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventEnvelope {
    schema_version: SchemaVersion,
    event_type: EventType,
    actor_id: ActorId,
    seq: ActorSeq,
    lamport: LamportCounter,
    payload: EventValue,
}

impl EventEnvelope {
    /// Builds an envelope, rejecting a zero event Lamport value.
    pub fn new(
        schema_version: SchemaVersion,
        event_type: EventType,
        actor_id: ActorId,
        seq: ActorSeq,
        lamport: LamportCounter,
        payload: EventValue,
    ) -> Result<Self, EventEnvelopeError> {
        if lamport.get() == 0 {
            return Err(EventEnvelopeError::ZeroLamport);
        }
        Ok(Self {
            schema_version,
            event_type,
            actor_id,
            seq,
            lamport,
            payload,
        })
    }

    /// Builds an envelope from a typed payload and its declared descriptor.
    pub fn from_payload<P: EventPayload>(
        payload: &P,
        actor_id: ActorId,
        seq: ActorSeq,
        lamport: LamportCounter,
    ) -> Result<Self, EventEnvelopeError> {
        let descriptor = P::descriptor();
        let schema_version = descriptor.schema_version();
        let event_type = descriptor.event_type().clone();
        Self::new(
            schema_version,
            event_type,
            actor_id,
            seq,
            lamport,
            payload.to_value(),
        )
    }

    /// Schema version of the event type's payload semantics.
    pub fn schema_version(&self) -> SchemaVersion {
        self.schema_version
    }

    /// Stable wire identifier of the event kind.
    pub fn event_type(&self) -> &EventType {
        &self.event_type
    }

    /// Actor that authored the event.
    pub fn actor_id(&self) -> ActorId {
        self.actor_id
    }

    /// Sequence within the author's stream.
    pub fn seq(&self) -> ActorSeq {
        self.seq
    }

    /// Event Lamport value.
    pub fn lamport(&self) -> LamportCounter {
        self.lamport
    }

    /// Restricted canonical payload value.
    pub fn payload(&self) -> &EventValue {
        &self.payload
    }

    /// Position of this event in its author's stream.
    pub fn event_key(&self) -> EventKey {
        EventKey::new(self.actor_id, self.seq)
    }
}

/// Why an event envelope is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EventEnvelopeError {
    #[error("event Lamport counter must be positive")]
    ZeroLamport,
}
