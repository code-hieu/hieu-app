use std::fmt::Debug;

use crate::{
    ActorSeq, EventEnvelope, EventHash, EventStorage, EventType, EventValue, LamportCounter,
    MemoryEventStorage, RemoteInsert, SchemaVersion, StorageError, StoreMetadata, StoredEvent,
    encode_event,
};

fn sample_event_envelope() -> EventEnvelope {
    let actor = crate::ActorId::from_uuid(uuid::Uuid::from_bytes([
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ]));
    EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("document.created").unwrap(),
        actor,
        ActorSeq::new(2).unwrap(),
        LamportCounter::new(3),
        EventValue::Text("hello".to_owned()),
    )
    .unwrap()
}

#[test]
fn store_metadata_tracks_local_sequence_lamport_and_forking() {
    let actor = crate::ActorId::generate();
    let initial = StoreMetadata::new(actor);
    assert_eq!(initial.local_actor(), actor);
    assert_eq!(initial.last_local_seq(), None);
    assert_eq!(initial.lamport(), LamportCounter::zero());

    let seq = ActorSeq::new(5).unwrap();
    let lamport = LamportCounter::new(9);
    let updated = initial
        .after_local_event(seq, lamport)
        .with_lamport(LamportCounter::new(11));
    assert_eq!(updated.local_actor(), actor);
    assert_eq!(updated.last_local_seq(), Some(seq));
    assert_eq!(updated.lamport().get(), 11);

    let forked_actor = crate::ActorId::generate();
    let forked = updated.forked(forked_actor);
    assert_eq!(forked.local_actor(), forked_actor);
    assert_eq!(forked.last_local_seq(), None);
    assert_eq!(forked.lamport().get(), 11);
}

#[test]
fn stored_events_expose_identity_bytes_and_hash() {
    let envelope = sample_event_envelope();
    let body = vec![1, 2, 3];
    let hash = EventHash::from_bytes([7; 32]);
    let stored = StoredEvent::new(envelope.clone(), body.clone(), hash);

    assert_eq!(stored.envelope(), &envelope);
    assert_eq!(stored.body(), body.as_slice());
    assert_eq!(stored.hash(), hash);
    assert_eq!(stored.key(), envelope.event_key());
}

pub(super) trait StorageFactory {
    type Storage: EventStorage;
    type Guard;

    fn create(&mut self) -> (Self::Storage, Self::Guard);
}

fn stored_event_for(actor: crate::ActorId, seq: u64, lamport: u64, text: &str) -> StoredEvent {
    let envelope = EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("test.event").unwrap(),
        actor,
        ActorSeq::new(seq).unwrap(),
        LamportCounter::new(lamport),
        EventValue::Text(text.to_owned()),
    )
    .unwrap();
    let encoded = encode_event(&envelope).unwrap();
    StoredEvent::new(envelope, encoded.body().to_vec(), encoded.hash())
}

fn metadata_initializes_once_and_replaces_only_when_expected<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    assert_eq!(storage.metadata().unwrap(), None);

    let actor = crate::ActorId::generate();
    let initial = StoreMetadata::new(actor);
    assert_eq!(storage.initialize_metadata(initial).unwrap(), initial);

    let other = StoreMetadata::new(crate::ActorId::generate());
    assert_eq!(storage.initialize_metadata(other).unwrap(), initial);
    assert!(matches!(
        storage.replace_metadata(other, other),
        Err(StorageError::MetadataMismatch)
    ));

    let seq = ActorSeq::first();
    let lamport = LamportCounter::new(4);
    let updated = initial.after_local_event(seq, lamport);
    storage.replace_metadata(initial, updated).unwrap();
    assert_eq!(storage.metadata().unwrap(), Some(updated));
}

fn local_append_is_atomic_on_metadata_and_key_checks<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let actor = crate::ActorId::generate();
    let metadata = StoreMetadata::new(actor);
    storage.initialize_metadata(metadata).unwrap();
    let event = stored_event_for(actor, 1, 1, "first");
    let seq = ActorSeq::new(1).unwrap();
    let updated = metadata.after_local_event(seq, LamportCounter::new(1));

    assert!(matches!(
        storage.append_local(
            metadata.after_local_event(seq, LamportCounter::new(0)),
            event.clone(),
            updated
        ),
        Err(StorageError::MetadataMismatch)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(metadata));
    assert_eq!(storage.event(event.key()).unwrap(), None);

    storage
        .append_local(metadata, event.clone(), updated)
        .unwrap();
    assert_eq!(storage.event(event.key()).unwrap(), Some(event.clone()));
    assert_eq!(
        storage.event_by_hash(event.hash()).unwrap(),
        Some(event.clone())
    );
    assert_eq!(storage.metadata().unwrap(), Some(updated));

    let conflicting = stored_event_for(actor, 1, 2, "different");
    assert!(matches!(
        storage.append_local(updated, conflicting, updated),
        Err(StorageError::DuplicateKey)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(updated));
    assert_eq!(storage.event(event.key()).unwrap(), Some(event));
}

fn remote_insert_handles_duplicate_conflict_and_duplicate_hash<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let local_actor = crate::ActorId::generate();
    let metadata = StoreMetadata::new(local_actor);
    storage.initialize_metadata(metadata).unwrap();

    let remote_actor = crate::ActorId::generate();
    let remote = stored_event_for(remote_actor, 2, 5, "remote");
    let updated = metadata.with_lamport(LamportCounter::new(5));
    assert!(matches!(
        storage.insert_remote(remote.clone(), updated).unwrap(),
        RemoteInsert::Inserted
    ));
    assert_eq!(storage.metadata().unwrap(), Some(updated));

    let duplicate_update = metadata.with_lamport(LamportCounter::new(99));
    assert!(matches!(
        storage
            .insert_remote(remote.clone(), duplicate_update)
            .unwrap(),
        RemoteInsert::AlreadyPresent
    ));
    assert_eq!(storage.metadata().unwrap(), Some(updated));

    let conflict = stored_event_for(remote_actor, 2, 6, "conflict");
    assert!(matches!(
        storage.insert_remote(conflict, duplicate_update).unwrap(),
        RemoteInsert::Conflict
    ));
    assert_eq!(storage.metadata().unwrap(), Some(updated));
    assert_eq!(storage.event(remote.key()).unwrap(), Some(remote.clone()));

    let same_hash_other_key = StoredEvent::new(
        stored_event_for(crate::ActorId::generate(), 1, 1, "other")
            .envelope()
            .clone(),
        remote.body().to_vec(),
        remote.hash(),
    );
    assert!(matches!(
        storage.insert_remote(same_hash_other_key, updated),
        Err(StorageError::DuplicateHash)
    ));
}

fn actor_streams_are_ordered_filtered_and_limited<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let local_actor = crate::ActorId::generate();
    let metadata = StoreMetadata::new(local_actor);
    storage.initialize_metadata(metadata).unwrap();

    let remote_actor = crate::ActorId::generate();
    for seq in [3, 1, 2] {
        let event = stored_event_for(remote_actor, seq, 1, &format!("event-{seq}"));
        assert!(matches!(
            storage.insert_remote(event, metadata).unwrap(),
            RemoteInsert::Inserted
        ));
    }

    let events = storage.actor_events(remote_actor, None, 10).unwrap();
    let seqs: Vec<_> = events.iter().map(|event| event.key().seq().get()).collect();
    assert_eq!(seqs, [1, 2, 3]);

    let after = storage
        .actor_events(remote_actor, Some(ActorSeq::first()), 1)
        .unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].key().seq().get(), 2);
    assert!(
        storage
            .actor_events(remote_actor, None, 0)
            .unwrap()
            .is_empty()
    );
    assert!(
        storage
            .actor_events(local_actor, None, 10)
            .unwrap()
            .is_empty()
    );
}

macro_rules! storage_contract_tests {
    ($module:ident, $factory:expr) => {
        mod $module {
            #[test]
            fn metadata_initialization_and_replacement() {
                super::metadata_initializes_once_and_replaces_only_when_expected($factory);
            }

            #[test]
            fn local_append_atomicity_and_key_checks() {
                super::local_append_is_atomic_on_metadata_and_key_checks($factory);
            }

            #[test]
            fn remote_insert_classification_and_hash_uniqueness() {
                super::remote_insert_handles_duplicate_conflict_and_duplicate_hash($factory);
            }

            #[test]
            fn actor_stream_ordering_filtering_and_limits() {
                super::actor_streams_are_ordered_filtered_and_limited($factory);
            }
        }
    };
}

struct MemoryFactory;

impl StorageFactory for MemoryFactory {
    type Storage = MemoryEventStorage;
    type Guard = ();

    fn create(&mut self) -> (Self::Storage, Self::Guard) {
        (MemoryEventStorage::new(), ())
    }
}

storage_contract_tests!(memory, super::MemoryFactory);
