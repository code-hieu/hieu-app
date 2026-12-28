use thiserror::Error;

use crate::{
    ActorId, ActorSeq, EventCodecError, EventEnvelope, EventEnvelopeError, EventPayload,
    encode_event,
};

use super::{EventStorage, StorageError, StoreMetadata, StoredEvent};

#[cfg(test)]
mod tests;

/// Local event-store coordinator that owns sequence and Lamport allocation.
pub struct EventStore<S: EventStorage> {
    storage: S,
}

impl<S: EventStorage> EventStore<S> {
    /// Opens a store, initializing metadata with `actor_id` if it is empty.
    ///
    /// Existing metadata is retained on reopen.
    pub fn open(
        mut storage: S,
        actor_id: ActorId,
    ) -> Result<Self, EventStoreError<S::BackendError>> {
        storage.initialize_metadata(StoreMetadata::new(actor_id))?;
        Ok(Self { storage })
    }

    /// Returns the current persistent store metadata.
    pub fn metadata(&self) -> Result<StoreMetadata, EventStoreError<S::BackendError>> {
        Ok(self
            .storage
            .metadata()?
            .ok_or(StorageError::MetadataMissing)?)
    }

    /// Replaces the local actor while retaining events and the Lamport clock.
    ///
    /// The new actor has no local sequence yet, so its first event uses sequence 1.
    pub fn fork_actor(
        &mut self,
        new_actor: ActorId,
    ) -> Result<(), EventStoreError<S::BackendError>> {
        let current = self.metadata()?;
        if current.local_actor() == new_actor {
            return Err(EventStoreError::ActorUnchanged);
        }
        let updated = current.forked(new_actor);
        self.storage.replace_metadata(current, updated)?;
        Ok(())
    }

    /// Encodes and appends one locally authored event.
    ///
    /// Sequence and Lamport values are allocated in the same storage operation as
    /// the event insertion. Encoding or overflow failure leaves all metadata
    /// unchanged.
    pub fn append<P: EventPayload>(
        &mut self,
        payload: &P,
    ) -> Result<StoredEvent, EventStoreError<S::BackendError>> {
        let current = self.metadata()?;
        let seq = match current.last_local_seq() {
            None => ActorSeq::first(),
            Some(seq) => seq.next().ok_or(EventStoreError::SequenceExhausted)?,
        };
        let mut clock = current.lamport();
        let lamport = clock.tick().ok_or(EventStoreError::LamportExhausted)?;
        let envelope = EventEnvelope::from_payload(payload, current.local_actor(), seq, lamport)?;
        let encoded = encode_event(&envelope)?;
        let event = StoredEvent::new(envelope, encoded.body().to_vec(), encoded.hash());
        let updated = current.after_local_event(seq, lamport);
        self.storage.append_local(current, event.clone(), updated)?;
        Ok(event)
    }

    /// Borrows the underlying storage backend.
    pub fn storage(&self) -> &S {
        &self.storage
    }

    /// Consumes the store and returns its storage backend.
    pub fn into_storage(self) -> S {
        self.storage
    }
}

/// Why an event-store operation failed.
#[derive(Debug, Error)]
pub enum EventStoreError<E> {
    #[error(transparent)]
    Storage(#[from] StorageError<E>),
    #[error(transparent)]
    Codec(#[from] EventCodecError),
    #[error(transparent)]
    Envelope(#[from] EventEnvelopeError),
    #[error("actor sequence is exhausted")]
    SequenceExhausted,
    #[error("Lamport clock is exhausted")]
    LamportExhausted,
    #[error("fork must select a different actor ID")]
    ActorUnchanged,
}
