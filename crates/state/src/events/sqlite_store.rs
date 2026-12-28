//! Placeholder for the future SQLite-backed event storage.

use thiserror::Error;

use crate::{ActorId, ActorSeq, EventHash, EventKey};

use super::{EventStorage, RemoteInsert, StoreMetadata, StoredEvent};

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
    type Error = SqliteStorageError;

    fn metadata(&self) -> Result<Option<StoreMetadata>, Self::Error> {
        todo!("SQLite event storage is not implemented")
    }

    fn initialize_metadata(
        &mut self,
        _metadata: StoreMetadata,
    ) -> Result<StoreMetadata, Self::Error> {
        todo!("SQLite event storage is not implemented")
    }

    fn replace_metadata(
        &mut self,
        _expected: StoreMetadata,
        _updated: StoreMetadata,
    ) -> Result<(), Self::Error> {
        todo!("SQLite event storage is not implemented")
    }

    fn append_local(
        &mut self,
        _expected: StoreMetadata,
        _event: StoredEvent,
        _updated: StoreMetadata,
    ) -> Result<(), Self::Error> {
        todo!("SQLite event storage is not implemented")
    }

    fn insert_remote(
        &mut self,
        _event: StoredEvent,
        _updated: StoreMetadata,
    ) -> Result<RemoteInsert, Self::Error> {
        todo!("SQLite event storage is not implemented")
    }

    fn event(&self, _key: EventKey) -> Result<Option<StoredEvent>, Self::Error> {
        todo!("SQLite event storage is not implemented")
    }

    fn event_by_hash(&self, _hash: EventHash) -> Result<Option<StoredEvent>, Self::Error> {
        todo!("SQLite event storage is not implemented")
    }

    fn actor_events(
        &self,
        _actor: ActorId,
        _after: Option<ActorSeq>,
        _limit: usize,
    ) -> Result<Vec<StoredEvent>, Self::Error> {
        todo!("SQLite event storage is not implemented")
    }
}
