//! State model, change events, and state projection.

mod actors;
mod documents;
mod events;
mod translations;

pub use actors::ActorId;
pub use documents::{ContentHash, DocumentId};
pub use events::{
    ActorSeq, EventCodecError, EventInteger, EventMap, EventMapError, EventValue, LamportCounter,
    MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, decode_event_value, encode_event_value,
};
