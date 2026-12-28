//! State model, change events, and state projection.

mod actors;
mod documents;
mod events;
mod storage;
mod translations;

pub use actors::ActorId;
pub use documents::{ContentHash, DocumentId};
pub use events::{
    ActorSeq, DecodedEvent, EncodedEvent, EventCodecError, EventDecodeError, EventDescriptor,
    EventEnvelope, EventEnvelopeError, EventHash, EventHashError, EventInteger, EventKey, EventMap,
    EventMapError, EventPayload, EventStorage, EventType, EventTypeError, EventValue,
    LamportCounter, MAX_EVENT_TYPE_LEN, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH,
    MemoryEventStorage, PayloadError, RemoteInsert, SchemaVersion, SqliteEventStorage,
    SqliteStorageError, StorageError, StoreMetadata, StoredEvent, TypedDecodeError, decode_event,
    decode_event_value, decode_payload, encode_event, encode_event_body, encode_event_value,
    hash_event_body, verify_event_body,
};
