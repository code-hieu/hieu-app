//! State model, change events, and state projection.

mod actors;
mod documents;
mod events;
mod merge;
mod storage;
mod translations;

pub use actors::ActorId;
pub use documents::{
    BlobId, DocumentCreated, DocumentDeleted, DocumentFormat, DocumentFormatError, DocumentId,
    DocumentIdError,
};
pub use events::{
    ActorSeq, DecodedEvent, EncodedEvent, EventCodecError, EventDecodeError, EventDescriptor,
    EventEnvelope, EventEnvelopeError, EventHash, EventHashError, EventInteger, EventKey, EventMap,
    EventMapError, EventPayload, EventType, EventTypeError, EventValue, LamportCounter,
    MAX_EVENT_TYPE_LEN, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, PayloadError, SchemaVersion,
    TypedDecodeError, decode_event, decode_event_value, decode_payload, encode_event,
    encode_event_body, encode_event_value, hash_event_body, verify_event_body,
};
pub use merge::{EventVersion, Lww, OptionalLww};
pub use storage::{
    EventStorage, EventStore, EventStoreError, LogPosition, LoggedEvent, MemoryEventStorage,
    RemoteInsert, SqliteEventStorage, SqliteStorageError, StorageError, StoreMetadata, StoredEvent,
};
