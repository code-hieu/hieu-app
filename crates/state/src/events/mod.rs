//! Restricted, canonical event values and immutable event records.
//!
//! Changes to the event envelope or production payload wire formats are guarded
//! by golden fixtures under `tests/fixtures/events`. Every production payload
//! type adds a fixture for each schema version it supports.

mod codec;
mod counters;
mod decoding;
mod encoding;
mod envelope;
mod hash;
mod identity;
mod kind;
mod memory_store;
mod payload;
mod sqlite_store;
mod store;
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
pub use memory_store::MemoryEventStorage;
pub use payload::{EventDescriptor, EventPayload, PayloadError};
pub use sqlite_store::{SqliteEventStorage, SqliteStorageError};
pub use store::{EventStorage, RemoteInsert, StorageError, StoreMetadata, StoredEvent};
pub use value::{EventInteger, EventMap, EventMapError, EventValue};

#[cfg(test)]
mod storage_contract;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
