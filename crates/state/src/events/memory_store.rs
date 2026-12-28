use std::collections::{BTreeMap, HashMap};

use thiserror::Error;

use crate::{ActorId, ActorSeq, EventHash, EventKey};

use super::{EventStorage, RemoteInsert, StoreMetadata, StoredEvent};

/// Why a mutation against the in-memory event store was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum MemoryStorageError {
    #[error("event store metadata has not been initialized")]
    MetadataMissing,
    #[error("event store metadata no longer matches the expected value")]
    MetadataMismatch,
    #[error("event key already exists")]
    DuplicateKey,
    #[error("event hash already exists under a different key")]
    DuplicateHash,
}

/// In-memory append-only event storage for tests and non-persistent use.
#[derive(Debug, Default)]
pub struct MemoryEventStorage {
    metadata: Option<StoreMetadata>,
    events: BTreeMap<EventKey, StoredEvent>,
    hash_index: HashMap<EventHash, EventKey>,
}

impl MemoryEventStorage {
    /// Creates an empty store with no metadata or events.
    pub fn new() -> Self {
        Self::default()
    }
}

impl EventStorage for MemoryEventStorage {
    type Error = MemoryStorageError;

    fn metadata(&self) -> Result<Option<StoreMetadata>, Self::Error> {
        Ok(self.metadata)
    }

    fn initialize_metadata(
        &mut self,
        metadata: StoreMetadata,
    ) -> Result<StoreMetadata, Self::Error> {
        Ok(*self.metadata.get_or_insert(metadata))
    }

    fn replace_metadata(
        &mut self,
        expected: StoreMetadata,
        updated: StoreMetadata,
    ) -> Result<(), Self::Error> {
        if self.metadata != Some(expected) {
            return Err(MemoryStorageError::MetadataMismatch);
        }
        self.metadata = Some(updated);
        Ok(())
    }

    fn append_local(
        &mut self,
        expected: StoreMetadata,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<(), Self::Error> {
        if self.metadata.is_none() {
            return Err(MemoryStorageError::MetadataMissing);
        }
        if self.metadata != Some(expected) {
            return Err(MemoryStorageError::MetadataMismatch);
        }
        let key = event.key();
        if self.events.contains_key(&key) {
            return Err(MemoryStorageError::DuplicateKey);
        }
        if self.hash_index.contains_key(&event.hash()) {
            return Err(MemoryStorageError::DuplicateHash);
        }
        self.hash_index.insert(event.hash(), key);
        self.events.insert(key, event);
        self.metadata = Some(updated);
        Ok(())
    }

    fn insert_remote(
        &mut self,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<RemoteInsert, Self::Error> {
        if self.metadata.is_none() {
            return Err(MemoryStorageError::MetadataMissing);
        }
        let key = event.key();
        if let Some(existing) = self.events.get(&key) {
            return Ok(if existing.hash() == event.hash() {
                RemoteInsert::AlreadyPresent
            } else {
                RemoteInsert::Conflict
            });
        }
        if self.hash_index.contains_key(&event.hash()) {
            return Err(MemoryStorageError::DuplicateHash);
        }
        self.hash_index.insert(event.hash(), key);
        self.events.insert(key, event);
        self.metadata = Some(updated);
        Ok(RemoteInsert::Inserted)
    }

    fn event(&self, key: EventKey) -> Result<Option<StoredEvent>, Self::Error> {
        Ok(self.events.get(&key).cloned())
    }

    fn event_by_hash(&self, hash: EventHash) -> Result<Option<StoredEvent>, Self::Error> {
        Ok(self
            .hash_index
            .get(&hash)
            .and_then(|key| self.events.get(key))
            .cloned())
    }

    fn actor_events(
        &self,
        actor: ActorId,
        after: Option<ActorSeq>,
        limit: usize,
    ) -> Result<Vec<StoredEvent>, Self::Error> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        Ok(self
            .events
            .iter()
            .filter(|(key, _)| key.actor() == actor)
            .filter(|(key, _)| after.is_none_or(|after| key.seq().get() > after.get()))
            .take(limit)
            .map(|(_, event)| event.clone())
            .collect())
    }
}
