//! State model, change events, and state projection.

mod actors;
mod documents;
mod events;
mod translations;

pub use actors::ActorId;
pub use documents::{ContentHash, DocumentId};
pub use events::{
    ActorSeq, EventCodecError, EventDescriptor, EventEnvelope, EventEnvelopeError, EventHash,
    EventInteger, EventKey, EventMap, EventMapError, EventPayload, EventType, EventTypeError,
    EventValue, LamportCounter, MAX_EVENT_TYPE_LEN, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH,
    PayloadError, SchemaVersion, decode_event_value, encode_event_value,
};
