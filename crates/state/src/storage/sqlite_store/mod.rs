//! Placeholder for the future SQLite-backed event storage.

#[cfg(test)]
mod tests;

use thiserror::Error;

use crate::{ActorId, ActorSeq, EventHash, EventKey};

use crate::storage::{EventStorage, RemoteInsert, StorageError, StoreMetadata, StoredEvent};

/// Placeholder error type for the unimplemented SQLite backend.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("SQLite event storage is not implemented")]
pub struct SqliteStorageError;

/// Placeholder SQLite event storage.
///
/// This type exists so generic event-store and contract-test code can be
/// type-checked against a second backend before its implementation is added.
pub struct SqliteEventStorage {
    _private: (),
}

impl EventStorage for SqliteEventStorage {
    type BackendError = SqliteStorageError;

    fn metadata(&self) -> Result<Option<StoreMetadata>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn initialize_metadata(
        &mut self,
        _metadata: StoreMetadata,
    ) -> Result<StoreMetadata, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn replace_metadata(
        &mut self,
        _expected: StoreMetadata,
        _updated: StoreMetadata,
    ) -> Result<(), StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn append_local(
        &mut self,
        _expected: StoreMetadata,
        _event: StoredEvent,
        _updated: StoreMetadata,
    ) -> Result<(), StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn insert_remote(
        &mut self,
        _event: StoredEvent,
        _updated: StoreMetadata,
    ) -> Result<RemoteInsert, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn event(
        &self,
        _key: EventKey,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn event_by_hash(
        &self,
        _hash: EventHash,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }

    fn actor_events(
        &self,
        _actor: ActorId,
        _after: Option<ActorSeq>,
        _limit: usize,
    ) -> Result<Vec<StoredEvent>, StorageError<Self::BackendError>> {
        todo!("SQLite event storage is not implemented")
    }
}
