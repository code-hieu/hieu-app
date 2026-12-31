use thiserror::Error;

use crate::{
    ActorId, ActorSeq, EventCodecError, EventDecodeError, EventEnvelope, EventEnvelopeError,
    EventHash, EventHashError, EventKey, EventPayload, LogPosition, LoggedEvent, decode_event,
    encode_event, verify_event_body,
};

use super::{EventStorage, RemoteInsert, StorageError, StoreMetadata, StoredEvent};

#[cfg(test)]
pub(crate) mod tests;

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
    pub fn metadata(&mut self) -> Result<StoreMetadata, EventStoreError<S::BackendError>> {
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
        if !self.storage.actor_events(new_actor, None, 1)?.is_empty() {
            return Err(EventStoreError::ActorAlreadyUsed);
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
        let log_head = current
            .log_head()
            .next()
            .ok_or(EventStoreError::LogPositionExhausted)?;
        let envelope = EventEnvelope::from_payload(payload, current.local_actor(), seq, lamport)?;
        let encoded = encode_event(&envelope)?;
        let event = StoredEvent::new(envelope, encoded.body().to_vec(), encoded.hash());
        let updated = current.after_local_event(seq, lamport);
        debug_assert_eq!(updated.log_head(), log_head);
        self.storage.append_local(current, event.clone(), updated)?;
        Ok(event)
    }

    /// Accepts a wire-encoded remote event after verifying and decoding it.
    ///
    /// A new event advances the local Lamport clock to the maximum of the current
    /// and remote values. Duplicate and conflicting events do not change metadata.
    /// A new event claiming the local actor is rejected.
    pub fn accept_remote(
        &mut self,
        body: &[u8],
        expected_hash: EventHash,
    ) -> Result<RemoteInsert, EventStoreError<S::BackendError>> {
        verify_event_body(body, expected_hash)?;
        let decoded = decode_event(body)?;
        let key = decoded.envelope().event_key();
        let local_actor = self.metadata()?.local_actor();

        if decoded.envelope().actor_id() == local_actor {
            return match self.storage.event(key)? {
                Some(existing) if existing.hash() == expected_hash => {
                    Ok(RemoteInsert::AlreadyPresent)
                }
                Some(_) => Ok(RemoteInsert::Conflict),
                None => Err(EventStoreError::LocalActorEvent),
            };
        }

        let current = self.metadata()?;
        let lamport = current.lamport().max(decoded.envelope().lamport());
        let log_head = current
            .log_head()
            .next()
            .ok_or(EventStoreError::LogPositionExhausted)?;
        let updated = current.after_remote_event(lamport);
        debug_assert_eq!(updated.log_head(), log_head);
        let event = StoredEvent::new(decoded.into_envelope(), body.to_vec(), expected_hash);
        Ok(self.storage.insert_remote(event, updated)?)
    }

    /// Looks up a stored event by its actor and sequence.
    pub fn event(
        &mut self,
        key: EventKey,
    ) -> Result<Option<StoredEvent>, EventStoreError<S::BackendError>> {
        Ok(self.storage.event(key)?)
    }

    /// Looks up a stored event by its content hash.
    pub fn event_by_hash(
        &mut self,
        hash: EventHash,
    ) -> Result<Option<StoredEvent>, EventStoreError<S::BackendError>> {
        Ok(self.storage.event_by_hash(hash)?)
    }

    /// Returns ordered events for one actor, optionally after a sequence.
    pub fn actor_events(
        &mut self,
        actor: ActorId,
        after: Option<ActorSeq>,
        limit: usize,
    ) -> Result<Vec<StoredEvent>, EventStoreError<S::BackendError>> {
        Ok(self.storage.actor_events(actor, after, limit)?)
    }

    /// Returns stored events in ascending local insertion order after `after`.
    pub fn events_after(
        &mut self,
        after: LogPosition,
        limit: usize,
    ) -> Result<Vec<LoggedEvent>, EventStoreError<S::BackendError>> {
        Ok(self.storage.events_after(after, limit)?)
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
    #[error("local log position is exhausted")]
    LogPositionExhausted,
    #[error("fork must select a different actor ID")]
    ActorUnchanged,
    #[error("fork actor ID already has stored events")]
    ActorAlreadyUsed,
    #[error("event is not canonical or its hash does not match")]
    Hash(#[from] EventHashError),
    #[error("event body could not be decoded: {0}")]
    Decode(#[from] EventDecodeError),
    #[error("remote event claims the local actor without matching stored history")]
    LocalActorEvent,
}
