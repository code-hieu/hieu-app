//! Restricted, canonical event values.

mod codec;
mod counters;
mod decoding;
mod encoding;
mod envelope;
mod hash;
mod identity;
mod kind;
mod payload;
mod value;

pub use codec::{
    EventCodecError, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, decode_event_value,
    encode_event_value,
};
pub use counters::{ActorSeq, LamportCounter};
pub use decoding::{
    DecodedEvent, EventDecodeError, TypedDecodeError, decode_event, decode_payload,
};
pub use encoding::{EncodedEvent, encode_event, encode_event_body};
pub use envelope::{EventEnvelope, EventEnvelopeError};
pub use hash::{EventHashError, hash_event_body, verify_event_body};
pub use identity::{EventHash, EventKey};
pub use kind::{EventType, EventTypeError, MAX_EVENT_TYPE_LEN, SchemaVersion};
pub use payload::{EventDescriptor, EventPayload, PayloadError};
pub use value::{EventInteger, EventMap, EventMapError, EventValue};

#[cfg(test)]
mod tests;
