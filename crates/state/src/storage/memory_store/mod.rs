#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};

use crate::{ActorId, ActorSeq, EventHash, EventKey};

use crate::storage::{
    EventStorage, LogPosition, LoggedEvent, RemoteInsert, StorageError, StoreMetadata, StoredEvent,
};

/// In-memory append-only event storage for tests and non-persistent use.
#[derive(Debug, Default)]
pub struct MemoryEventStorage {
    metadata: Option<StoreMetadata>,
    events: BTreeMap<EventKey, StoredEvent>,
    positions: BTreeMap<LogPosition, EventKey>,
    hash_index: HashMap<EventHash, EventKey>,
}

impl MemoryEventStorage {
    /// Creates an empty store with no metadata or events.
    pub fn new() -> Self {
        Self::default()
    }
}

impl EventStorage for MemoryEventStorage {
    type BackendError = std::convert::Infallible;

    fn metadata(&mut self) -> Result<Option<StoreMetadata>, StorageError<Self::BackendError>> {
        Ok(self.metadata)
    }

    fn initialize_metadata(
        &mut self,
        metadata: StoreMetadata,
    ) -> Result<StoreMetadata, StorageError<Self::BackendError>> {
        Ok(*self.metadata.get_or_insert(metadata))
    }

    fn replace_metadata(
        &mut self,
        expected: StoreMetadata,
        updated: StoreMetadata,
    ) -> Result<(), StorageError<Self::BackendError>> {
        if self.metadata != Some(expected) {
            return Err(StorageError::MetadataMismatch);
        }
        self.metadata = Some(updated);
        Ok(())
    }

    fn append_local(
        &mut self,
        expected: StoreMetadata,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<LogPosition, StorageError<Self::BackendError>> {
        if self.metadata.is_none() {
            return Err(StorageError::MetadataMissing);
        }
        if self.metadata != Some(expected) {
            return Err(StorageError::MetadataMismatch);
        }
        let key = event.key();
        if self.events.contains_key(&key) {
            return Err(StorageError::DuplicateKey);
        }
        if self.hash_index.contains_key(&event.hash()) {
            return Err(StorageError::DuplicateHash);
        }
        let position = updated.log_head();
        self.hash_index.insert(event.hash(), key);
        self.positions.insert(position, key);
        self.events.insert(key, event);
        self.metadata = Some(updated);
        Ok(position)
    }

    fn insert_remote(
        &mut self,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<RemoteInsert, StorageError<Self::BackendError>> {
        if self.metadata.is_none() {
            return Err(StorageError::MetadataMissing);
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
            return Err(StorageError::DuplicateHash);
        }
        let position = updated.log_head();
        self.hash_index.insert(event.hash(), key);
        self.positions.insert(position, key);
        self.events.insert(key, event);
        self.metadata = Some(updated);
        Ok(RemoteInsert::Inserted(position))
    }

    fn events_after(
        &mut self,
        after: LogPosition,
        limit: usize,
    ) -> Result<Vec<LoggedEvent>, StorageError<Self::BackendError>> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        Ok(self
            .positions
            .iter()
            .filter(|(position, _)| **position > after)
            .take(limit)
            .filter_map(|(position, key)| {
                self.events
                    .get(key)
                    .map(|event| LoggedEvent::new(*position, event.clone()))
            })
            .collect())
    }

    fn event(
        &mut self,
        key: EventKey,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        Ok(self.events.get(&key).cloned())
    }

    fn event_by_hash(
        &mut self,
        hash: EventHash,
    ) -> Result<Option<StoredEvent>, StorageError<Self::BackendError>> {
        Ok(self
            .hash_index
            .get(&hash)
            .and_then(|key| self.events.get(key))
            .cloned())
    }

    fn actor_events(
        &mut self,
        actor: ActorId,
        after: Option<ActorSeq>,
        limit: usize,
    ) -> Result<Vec<StoredEvent>, StorageError<Self::BackendError>> {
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
