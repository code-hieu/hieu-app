//! Storage contract and backends for the local event store.

#[cfg(test)]
mod tests;

mod event_store;
mod log;
mod memory_store;
mod sqlite_store;

pub use event_store::{EventStore, EventStoreError};
pub use log::{LogPosition, LoggedEvent};
pub use memory_store::MemoryEventStorage;
pub use sqlite_store::{SqliteEventStorage, SqliteStorageError};

use thiserror::Error;

use crate::{ActorId, ActorSeq, EventEnvelope, EventHash, EventKey, LamportCounter};

/// Persistent metadata for one local writable event store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreMetadata {
    local_actor: ActorId,
    last_local_seq: Option<ActorSeq>,
    lamport: LamportCounter,
    log_head: LogPosition,
}

impl StoreMetadata {
    /// Creates metadata for a new store with no local events.
    pub const fn new(local_actor: ActorId) -> Self {
        Self::from_parts(
            local_actor,
            None,
            LamportCounter::zero(),
            LogPosition::zero(),
        )
    }

    pub(crate) const fn from_parts(
        local_actor: ActorId,
        last_local_seq: Option<ActorSeq>,
        lamport: LamportCounter,
        log_head: LogPosition,
    ) -> Self {
        Self {
            local_actor,
            last_local_seq,
            lamport,
            log_head,
        }
    }

    /// The actor that authors local events.
    pub const fn local_actor(self) -> ActorId {
        self.local_actor
    }

    /// The most recent locally allocated sequence, if any.
    pub const fn last_local_seq(self) -> Option<ActorSeq> {
        self.last_local_seq
    }

    /// The local Lamport clock high-water mark.
    pub const fn lamport(self) -> LamportCounter {
        self.lamport
    }

    /// The local insertion position of the most recently stored event.
    pub const fn log_head(self) -> LogPosition {
        self.log_head
    }

    pub(crate) fn after_local_event(self, seq: ActorSeq, lamport: LamportCounter) -> Self {
        Self::from_parts(
            self.local_actor,
            Some(seq),
            lamport,
            self.log_head
                .next()
                .expect("log position availability checked before local append"),
        )
    }

    pub(crate) fn after_remote_event(self, lamport: LamportCounter) -> Self {
        Self::from_parts(
            self.local_actor,
            self.last_local_seq,
            lamport,
            self.log_head
                .next()
                .expect("log position availability checked before remote insert"),
        )
    }

    #[cfg(test)]
    pub(crate) const fn with_lamport(mut self, lamport: LamportCounter) -> Self {
        self.lamport = lamport;
        self
    }

    #[cfg(test)]
    pub(crate) const fn with_log_head(mut self, log_head: LogPosition) -> Self {
        self.log_head = log_head;
        self
    }

    pub(crate) const fn forked(self, local_actor: ActorId) -> Self {
        Self::from_parts(local_actor, None, self.lamport, self.log_head)
    }
}

/// An immutable stored event with its canonical bytes and content hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEvent {
    envelope: EventEnvelope,
    body: Vec<u8>,
    hash: EventHash,
}

impl StoredEvent {
    pub(crate) fn new(envelope: EventEnvelope, body: Vec<u8>, hash: EventHash) -> Self {
        Self {
            envelope,
            body,
            hash,
        }
    }

    /// The decoded immutable envelope.
    pub fn envelope(&self) -> &EventEnvelope {
        &self.envelope
    }

    /// Canonical CBOR body bytes.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Content-addressed event hash.
    pub const fn hash(&self) -> EventHash {
        self.hash
    }

    /// Position in the authoring actor's stream.
    pub fn key(&self) -> EventKey {
        self.envelope.event_key()
    }
}

/// Result of attempting to store a remote event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteInsert {
    /// The event was new and inserted at the returned local position.
    Inserted(LogPosition),
    /// The same key and hash were already stored.
    AlreadyPresent,
    /// The key was already stored with a different hash.
    Conflict,
}

/// Shared behavior errors plus an implementation-specific backend failure.
#[derive(Debug, PartialEq, Eq, Error)]
pub enum StorageError<E> {
    #[error("event store metadata has not been initialized")]
    MetadataMissing,
    #[error("event store metadata no longer matches the expected value")]
    MetadataMismatch,
    #[error("event key already exists")]
    DuplicateKey,
    #[error("event hash already exists under a different key")]
    DuplicateHash,
    #[error(transparent)]
    Backend(E),
}

/// Storage contract for the event store.
///
/// Mutation methods must apply their event and metadata changes atomically.
/// Implementations may use internal transactions, but no transaction API is
/// exposed here. Failed operations must leave storage unchanged.
pub trait EventStorage {
    type BackendError;

    /// Reads the store metadata, if initialized.
    fn metadata(&mut self) -> Result<Option<StoreMetadata>, StorageError<Self::BackendError>>;

    /// Inserts metadata if absent and returns the active metadata.
    ///
    /// If metadata already exists, it is returned unchanged.
    fn initialize_metadata(
        &mut self,
        metadata: StoreMetadata,
    ) -> Result<StoreMetadata, StorageError<Self::BackendError>>;

    /// Replaces metadata only when it still equals `expected`.
    fn replace_metadata(
        &mut self,
        expected: StoreMetadata,
        updated: StoreMetadata,
    ) -> Result<(), StorageError<Self::BackendError>>;

    /// Atomically inserts a local event and advances local metadata.
    ///
    /// Metadata must still equal `expected` and the event key must be absent.
    /// Returns the position assigned to the inserted event.
    fn append_local(
        &mut self,
        expected: StoreMetadata,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<LogPosition, StorageError<Self::BackendError>>;

    /// Atomically classifies and inserts a remote event.
    ///
    /// A new event is inserted and metadata is set to `updated`. Duplicate or
    /// conflicting events leave metadata unchanged.
    fn insert_remote(
        &mut self,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<RemoteInsert, StorageError<Self::BackendError>>;

    /// Returns events in ascending local insertion order after `after`.
    fn events_after(
        &mut self,
        after: LogPosition,
        limit: usize,
    ) -> Result<Vec<LoggedEvent>, StorageError<Self::BackendError>>;

    /// Looks up an event by its author and sequence.
    fn event(
        &mut self,
        key: EventKey,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>>;

    /// Looks up an event by content hash.
    fn event_by_hash(
        &mut self,
        hash: EventHash,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>>;

    /// Returns events for one actor in ascending sequence order.
    ///
    /// If `after` is supplied, only sequences greater than it are returned.
    fn actor_events(
        &mut self,
        actor: ActorId,
        after: Option<ActorSeq>,
        limit: usize,
    ) -> Result<Vec<StoredEvent>, StorageError<Self::BackendError>>;
}
