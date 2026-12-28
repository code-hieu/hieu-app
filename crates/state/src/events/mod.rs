//! Restricted, canonical event values and immutable event records.
//!
//! Changes to the event envelope or production payload wire formats are guarded
//! by golden fixtures under `tests/fixtures/events`. Every production payload
//! type adds a fixture for each schema version it supports.

mod codec;
mod counters;
mod envelope;
mod hash;
mod identity;

pub use codec::{
    DecodedEvent, EncodedEvent, EventCodecError, EventDecodeError, MAX_EVENT_VALUE_BYTES,
    MAX_EVENT_VALUE_DEPTH, TypedDecodeError, decode_event, decode_event_value, decode_payload,
    encode_event, encode_event_body, encode_event_value,
};
pub use counters::{ActorSeq, LamportCounter};
pub use envelope::{
    EventDescriptor, EventEnvelope, EventEnvelopeError, EventInteger, EventMap, EventMapError,
    EventPayload, EventType, EventTypeError, EventValue, MAX_EVENT_TYPE_LEN, PayloadError,
    SchemaVersion,
};
pub use hash::{EventHash, EventHashError, hash_event_body, verify_event_body};
pub use identity::EventKey;

#[cfg(test)]
mod tests;
