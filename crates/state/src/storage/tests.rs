use proptest::prelude::*;
use std::fmt::Debug;

use crate::{
    ActorSeq, EventEnvelope, EventHash, EventStorage, EventType, EventValue, LamportCounter,
    LogPosition, LoggedEvent, MemoryEventStorage, RemoteInsert, SchemaVersion, SqliteEventStorage,
    StorageError, StoreMetadata, StoredEvent, encode_event,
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
        LamportCounter::new(3).unwrap(),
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
    assert_eq!(initial.log_head(), LogPosition::zero());

    let seq = ActorSeq::new(5).unwrap();
    let lamport = LamportCounter::new(9).unwrap();
    let updated = initial
        .after_local_event(seq, lamport)
        .with_lamport(LamportCounter::new(11).unwrap());
    assert_eq!(updated.local_actor(), actor);
    assert_eq!(updated.last_local_seq(), Some(seq));
    assert_eq!(updated.lamport().get(), 11);
    assert_eq!(updated.log_head(), LogPosition::first());

    let forked_actor = crate::ActorId::generate();
    let forked = updated.forked(forked_actor);
    assert_eq!(forked.local_actor(), forked_actor);
    assert_eq!(forked.last_local_seq(), None);
    assert_eq!(forked.lamport().get(), 11);
    assert_eq!(forked.log_head(), LogPosition::first());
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

pub(crate) trait StorageFactory {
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
        LamportCounter::new(lamport).unwrap(),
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
    let lamport = LamportCounter::new(4).unwrap();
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
    let event = stored_event_for(actor, 1, 1, "first");
    let seq = ActorSeq::new(1).unwrap();
    let updated = metadata.after_local_event(seq, LamportCounter::new(1).unwrap());
    assert!(matches!(
        storage.append_local(metadata, event.clone(), updated),
        Err(StorageError::MetadataMissing)
    ));
    assert_eq!(storage.event(event.key()).unwrap(), None);

    storage.initialize_metadata(metadata).unwrap();
    assert!(matches!(
        storage.append_local(
            metadata.after_local_event(seq, LamportCounter::new(0).unwrap()),
            event.clone(),
            updated
        ),
        Err(StorageError::MetadataMismatch)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(metadata));
    assert_eq!(storage.event(event.key()).unwrap(), None);

    let position = storage
        .append_local(metadata, event.clone(), updated)
        .unwrap();
    assert_eq!(position, LogPosition::first());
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
    assert_eq!(storage.event(event.key()).unwrap(), Some(event.clone()));

    let same_hash_other_key = StoredEvent::new(
        stored_event_for(crate::ActorId::generate(), 1, 1, "other")
            .envelope()
            .clone(),
        event.body().to_vec(),
        event.hash(),
    );
    assert!(matches!(
        storage.append_local(updated, same_hash_other_key, updated),
        Err(StorageError::DuplicateHash)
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
    let updated = metadata.after_remote_event(LamportCounter::new(5).unwrap());
    assert_eq!(
        storage.insert_remote(remote.clone(), updated).unwrap(),
        RemoteInsert::Inserted(LogPosition::first())
    );
    assert_eq!(storage.metadata().unwrap(), Some(updated));

    let duplicate_update = metadata.with_lamport(LamportCounter::new(99).unwrap());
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
    let initial = StoreMetadata::new(local_actor);
    storage.initialize_metadata(initial).unwrap();

    let local_first = stored_event_for(local_actor, 1, 1, "local-1");
    let after_first = initial.after_local_event(ActorSeq::first(), LamportCounter::new(1).unwrap());
    storage
        .append_local(initial, local_first, after_first)
        .unwrap();
    let local_second = stored_event_for(local_actor, 2, 2, "local-2");
    let after_second =
        after_first.after_local_event(ActorSeq::new(2).unwrap(), LamportCounter::new(2).unwrap());
    storage
        .append_local(after_first, local_second, after_second)
        .unwrap();

    let mut metadata = after_second;
    let remote_actor = crate::ActorId::generate();
    for seq in [3, 1, 2] {
        let event = stored_event_for(remote_actor, seq, 1, &format!("event-{seq}"));
        let updated = metadata.after_remote_event(metadata.lamport());
        assert_eq!(
            storage.insert_remote(event, updated).unwrap(),
            RemoteInsert::Inserted(updated.log_head())
        );
        metadata = updated;
    }

    let local_seqs: Vec<_> = storage
        .actor_events(local_actor, None, 10)
        .unwrap()
        .into_iter()
        .map(|event| event.key().seq().get())
        .collect();
    assert_eq!(local_seqs, [1, 2]);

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
            .actor_events(crate::ActorId::generate(), None, 10)
            .unwrap()
            .is_empty()
    );
}

fn event_lookup_by_key_and_hash_returns_exact_records<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let metadata = StoreMetadata::new(local_actor);
    storage.initialize_metadata(metadata).unwrap();

    let local = stored_event_for(local_actor, 1, 1, "local");
    let updated = metadata.after_local_event(ActorSeq::first(), LamportCounter::new(1).unwrap());
    storage
        .append_local(metadata, local.clone(), updated)
        .unwrap();
    let remote = stored_event_for(remote_actor, 1, 2, "remote");
    let updated = updated.after_remote_event(LamportCounter::new(2).unwrap());
    storage.insert_remote(remote.clone(), updated).unwrap();

    assert_eq!(storage.event(local.key()).unwrap(), Some(local.clone()));
    assert_eq!(
        storage.event_by_hash(local.hash()).unwrap(),
        Some(local.clone())
    );
    assert_eq!(storage.event(remote.key()).unwrap(), Some(remote.clone()));
    assert_eq!(storage.event_by_hash(remote.hash()).unwrap(), Some(remote));
    assert_eq!(
        storage
            .event(crate::EventKey::new(
                crate::ActorId::generate(),
                ActorSeq::first()
            ))
            .unwrap(),
        None
    );
    assert_eq!(
        storage
            .event_by_hash(EventHash::from_bytes([9; 32]))
            .unwrap(),
        None
    );
}

fn counters_round_trip_at_i64_max<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let max = i64::MAX as u64;
    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let max_seq = ActorSeq::new(max).unwrap();
    let max_lamport = LamportCounter::new(max).unwrap();
    let metadata = StoreMetadata::new(local_actor).after_local_event(max_seq, max_lamport);
    let after_local = metadata.after_remote_event(max_lamport);
    storage.initialize_metadata(metadata).unwrap();

    let local = stored_event_for(local_actor, max, max, "local-max");
    assert_eq!(
        storage
            .append_local(metadata, local.clone(), after_local)
            .unwrap(),
        after_local.log_head()
    );
    assert_eq!(storage.event(local.key()).unwrap(), Some(local.clone()));
    assert_eq!(
        storage.event_by_hash(local.hash()).unwrap(),
        Some(local.clone())
    );
    assert_eq!(
        storage.actor_events(local_actor, None, 10).unwrap(),
        vec![local]
    );
    assert!(
        storage
            .actor_events(local_actor, Some(max_seq), 10)
            .unwrap()
            .is_empty()
    );

    let remote = stored_event_for(remote_actor, max, max, "remote-max");
    let after_remote = after_local.after_remote_event(max_lamport);
    assert_eq!(
        storage.insert_remote(remote.clone(), after_remote).unwrap(),
        RemoteInsert::Inserted(after_remote.log_head())
    );
    assert_eq!(storage.event(remote.key()).unwrap(), Some(remote));
    assert_eq!(storage.metadata().unwrap(), Some(after_remote));
}

fn large_counter_ranges_order_and_filter_correctly<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let actor = crate::ActorId::generate();
    let mut metadata = StoreMetadata::new(actor);
    storage.initialize_metadata(metadata).unwrap();
    let base = i32::MAX as u64 + 100;

    for seq in [base + 2, base, base + 1] {
        let event = stored_event_for(actor, seq, 1, &format!("event-{seq}"));
        let updated = metadata.after_remote_event(metadata.lamport());
        assert_eq!(
            storage.insert_remote(event, updated).unwrap(),
            RemoteInsert::Inserted(updated.log_head())
        );
        metadata = updated;
    }

    let seqs: Vec<_> = storage
        .actor_events(actor, None, 10)
        .unwrap()
        .into_iter()
        .map(|event| event.key().seq().get())
        .collect();
    assert_eq!(seqs, [base, base + 1, base + 2]);

    let after = storage
        .actor_events(actor, Some(ActorSeq::new(base + 1).unwrap()), 1)
        .unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].key().seq().get(), base + 2);
}

fn positions_are_shared_ordered_and_paginated<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let initial = StoreMetadata::new(local_actor);
    storage.initialize_metadata(initial).unwrap();
    let mut metadata = initial;

    let local_first = stored_event_for(local_actor, 1, 5, "local-first");
    let updated = metadata.after_local_event(ActorSeq::first(), LamportCounter::new(5).unwrap());
    let first_position = storage
        .append_local(metadata, local_first.clone(), updated)
        .unwrap();
    assert_eq!(first_position, LogPosition::new(1).unwrap());
    metadata = updated;

    let remote_first = stored_event_for(remote_actor, 9, 2, "remote-first");
    let updated = metadata.after_remote_event(metadata.lamport());
    assert_eq!(
        storage
            .insert_remote(remote_first.clone(), updated)
            .unwrap(),
        RemoteInsert::Inserted(LogPosition::new(2).unwrap())
    );
    metadata = updated;

    let local_second = stored_event_for(local_actor, 2, 6, "local-second");
    let updated =
        metadata.after_local_event(ActorSeq::new(2).unwrap(), LamportCounter::new(6).unwrap());
    let third_position = storage
        .append_local(metadata, local_second.clone(), updated)
        .unwrap();
    assert_eq!(third_position, LogPosition::new(3).unwrap());
    metadata = updated;

    let remote_second = stored_event_for(remote_actor, 1, 1, "remote-second");
    let updated = metadata.after_remote_event(metadata.lamport());
    assert_eq!(
        storage
            .insert_remote(remote_second.clone(), updated)
            .unwrap(),
        RemoteInsert::Inserted(LogPosition::new(4).unwrap())
    );
    metadata = updated;

    assert_eq!(metadata.log_head(), LogPosition::new(4).unwrap());
    assert_eq!(storage.metadata().unwrap(), Some(metadata));

    let expected = vec![
        LoggedEvent::new(LogPosition::new(1).unwrap(), local_first),
        LoggedEvent::new(LogPosition::new(2).unwrap(), remote_first),
        LoggedEvent::new(LogPosition::new(3).unwrap(), local_second),
        LoggedEvent::new(LogPosition::new(4).unwrap(), remote_second),
    ];
    assert_eq!(
        storage.events_after(LogPosition::zero(), 10).unwrap(),
        expected
    );
    assert_eq!(
        storage.events_after(LogPosition::zero(), 2).unwrap(),
        expected[..2].to_vec()
    );
    assert_eq!(
        storage
            .events_after(LogPosition::new(2).unwrap(), 10)
            .unwrap(),
        expected[2..].to_vec()
    );
    assert_eq!(
        storage
            .events_after(LogPosition::new(2).unwrap(), 1)
            .unwrap(),
        expected[2..3].to_vec()
    );
    assert_eq!(
        storage
            .events_after(LogPosition::new(1).unwrap(), 2)
            .unwrap(),
        expected[1..3].to_vec()
    );
    assert!(
        storage
            .events_after(LogPosition::zero(), 0)
            .unwrap()
            .is_empty()
    );
    assert!(
        storage
            .events_after(LogPosition::new(4).unwrap(), 10)
            .unwrap()
            .is_empty()
    );
}

fn failed_operations_do_not_consume_positions<F>(mut factory: F)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let actor = crate::ActorId::generate();
    let other_actor = crate::ActorId::generate();
    let initial = StoreMetadata::new(actor);
    storage.initialize_metadata(initial).unwrap();

    let first = stored_event_for(actor, 1, 1, "first");
    let after_first = initial.after_local_event(ActorSeq::first(), LamportCounter::new(1).unwrap());
    assert!(matches!(
        storage.append_local(
            StoreMetadata::new(crate::ActorId::generate()),
            first.clone(),
            after_first
        ),
        Err(StorageError::MetadataMismatch)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(initial));

    let first_position = storage
        .append_local(initial, first.clone(), after_first)
        .unwrap();
    assert_eq!(first_position, LogPosition::first());

    let next_metadata = after_first.after_remote_event(LamportCounter::new(2).unwrap());
    let duplicate_key = stored_event_for(actor, 1, 2, "duplicate-key");
    assert!(matches!(
        storage.append_local(after_first, duplicate_key, next_metadata),
        Err(StorageError::DuplicateKey)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(after_first));

    let same_hash_other_key = StoredEvent::new(
        stored_event_for(other_actor, 1, 1, "other")
            .envelope()
            .clone(),
        first.body().to_vec(),
        first.hash(),
    );
    assert!(matches!(
        storage.append_local(after_first, same_hash_other_key, next_metadata),
        Err(StorageError::DuplicateHash)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(after_first));

    assert_eq!(
        storage.insert_remote(first.clone(), next_metadata).unwrap(),
        RemoteInsert::AlreadyPresent
    );
    assert_eq!(storage.metadata().unwrap(), Some(after_first));

    let conflict = stored_event_for(actor, 1, 9, "conflict");
    assert_eq!(
        storage.insert_remote(conflict, next_metadata).unwrap(),
        RemoteInsert::Conflict
    );
    assert_eq!(storage.metadata().unwrap(), Some(after_first));

    let duplicate_hash = StoredEvent::new(
        stored_event_for(other_actor, 2, 2, "other-two")
            .envelope()
            .clone(),
        first.body().to_vec(),
        first.hash(),
    );
    assert!(matches!(
        storage.insert_remote(duplicate_hash, next_metadata),
        Err(StorageError::DuplicateHash)
    ));
    assert_eq!(storage.metadata().unwrap(), Some(after_first));

    let next = stored_event_for(other_actor, 3, 3, "next");
    let after_next = after_first.after_remote_event(LamportCounter::new(3).unwrap());
    assert_eq!(
        storage.insert_remote(next.clone(), after_next).unwrap(),
        RemoteInsert::Inserted(LogPosition::new(2).unwrap())
    );
    assert_eq!(
        storage.events_after(LogPosition::zero(), 10).unwrap(),
        vec![
            LoggedEvent::new(LogPosition::new(1).unwrap(), first),
            LoggedEvent::new(LogPosition::new(2).unwrap(), next),
        ]
    );
}

macro_rules! storage_backend_tests {
    ($module:ident, $factory:expr) => {
        mod $module {
            use proptest::prelude::*;

            proptest! {
                #[test]
                fn generated_storage_operations_match_model(
                    ops in super::storage_op_sequence(),
                ) {
                    super::generated_storage_operations_match_model($factory, ops);
                }

                #[test]
                fn generated_event_store_operations_match_model(
                    ops in crate::storage::event_store::tests::event_store_op_sequence(),
                ) {
                    crate::storage::event_store::tests::generated_event_store_operations_match_model(
                        $factory,
                        ops,
                    );
                }
            }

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

            #[test]
            fn event_lookup_by_key_and_hash() {
                super::event_lookup_by_key_and_hash_returns_exact_records($factory);
            }

            #[test]
            fn counters_round_trip_at_i64_max() {
                super::counters_round_trip_at_i64_max($factory);
            }

            #[test]
            fn large_counter_ranges_order_and_filter_correctly() {
                super::large_counter_ranges_order_and_filter_correctly($factory);
            }

            #[test]
            fn positions_are_shared_ordered_and_paginated() {
                super::positions_are_shared_ordered_and_paginated($factory);
            }

            #[test]
            fn failed_operations_do_not_consume_positions() {
                super::failed_operations_do_not_consume_positions($factory);
            }

            #[test]
            fn event_store_local_appends_allocate_contiguous_sequence_and_lamport_values() {
                crate::storage::event_store::tests::local_appends_allocate_contiguous_sequence_and_lamport_values($factory);
            }

            #[test]
            fn event_store_reopen_retains_existing_metadata_and_sequence() {
                crate::storage::event_store::tests::reopen_retains_existing_metadata_and_sequence($factory);
            }

            #[test]
            fn event_store_fork_uses_a_new_actor_and_resets_only_local_sequence() {
                crate::storage::event_store::tests::fork_uses_a_new_actor_and_resets_only_local_sequence($factory);
            }

            #[test]
            fn event_store_exhausted_counters_fail_before_storage_changes() {
                crate::storage::event_store::tests::exhausted_counters_fail_before_storage_changes($factory);
            }

            #[test]
            fn event_store_encoding_failure_does_not_consume_sequence_or_lamport() {
                crate::storage::event_store::tests::encoding_failure_does_not_consume_sequence_or_lamport($factory);
            }

            #[test]
            fn event_store_remote_events_are_inserted_and_advance_lamport_only() {
                crate::storage::event_store::tests::remote_events_are_inserted_and_advance_lamport_only($factory);
            }

            #[test]
            fn event_store_remote_duplicate_and_conflict_leave_metadata_unchanged() {
                crate::storage::event_store::tests::remote_duplicate_and_conflict_leave_metadata_unchanged($factory);
            }

            #[test]
            fn event_store_remote_events_cannot_create_new_local_actor_history() {
                crate::storage::event_store::tests::remote_events_cannot_create_new_local_actor_history($factory);
            }

            #[test]
            fn event_store_remote_events_must_verify_and_decode_before_mutation() {
                crate::storage::event_store::tests::remote_events_must_verify_and_decode_before_mutation($factory);
            }

            #[test]
            fn event_store_stored_local_event_returned_remotely_is_already_present() {
                crate::storage::event_store::tests::stored_local_event_returned_remotely_is_already_present($factory);
            }

            #[test]
            fn event_store_lookups_return_exact_stored_events_or_none() {
                crate::storage::event_store::tests::lookups_return_exact_stored_events_or_none($factory);
            }

            #[test]
            fn event_store_actor_streams_are_ordered_filtered_limited_and_isolated() {
                crate::storage::event_store::tests::actor_streams_are_ordered_filtered_limited_and_isolated($factory);
            }

            #[test]
            fn event_store_fork_rejects_actor_ids_with_existing_events() {
                crate::storage::event_store::tests::fork_rejects_actor_ids_with_existing_events($factory);
            }

            #[test]
            fn event_store_mixed_local_and_remote_activity_preserves_counter_invariants() {
                crate::storage::event_store::tests::mixed_local_and_remote_activity_preserves_counter_invariants($factory);
            }

            #[test]
            fn event_store_failed_operations_do_not_consume_seq_or_advance_lamport() {
                crate::storage::event_store::tests::failed_operations_do_not_consume_seq_or_advance_lamport($factory);
            }

            #[test]
            fn event_store_reopen_preserves_mixed_local_and_remote_history() {
                crate::storage::event_store::tests::reopen_preserves_mixed_local_and_remote_history($factory);
            }

            #[test]
            fn event_store_fork_with_mixed_history_retains_old_events_and_continues_safely() {
                crate::storage::event_store::tests::fork_with_mixed_history_retains_old_events_and_continues_safely($factory);
            }

            #[test]
            fn event_store_lookups_and_streams_agree_after_mixed_operations() {
                crate::storage::event_store::tests::lookups_and_streams_agree_after_mixed_operations($factory);
            }

            #[test]
            fn event_store_positions_are_shared_and_failures_do_not_consume_them() {
                crate::storage::event_store::tests::positions_are_shared_and_failures_do_not_consume_them($factory);
            }

            #[test]
            fn event_store_exhausted_log_position_fails_before_storage_changes() {
                crate::storage::event_store::tests::exhausted_log_position_fails_before_storage_changes($factory);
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

struct SqliteFactory;

impl StorageFactory for SqliteFactory {
    type Storage = SqliteEventStorage;
    type Guard = ();

    fn create(&mut self) -> (Self::Storage, Self::Guard) {
        (SqliteEventStorage::open_in_memory().unwrap(), ())
    }
}

storage_backend_tests!(memory, super::MemoryFactory);
storage_backend_tests!(sqlite, super::SqliteFactory);

#[derive(Debug, Clone)]
enum StorageOp {
    Initialize {
        actor: u8,
        seq: u8,
        lamport: u8,
    },
    Replace {
        actor: u8,
        seq: u8,
        lamport: u8,
        stale: bool,
    },
    AppendLocal {
        actor: u8,
        seq: u8,
        lamport: u8,
        text: u8,
        stale: bool,
        next_lamport: u8,
    },
    InsertRemote {
        actor: u8,
        seq: u8,
        lamport: u8,
        text: u8,
        next_lamport: u8,
    },
    LookupKey {
        actor: u8,
        seq: u8,
    },
    LookupHash {
        seed: u8,
    },
    ActorEvents {
        actor: u8,
        after: Option<u8>,
        limit: u8,
    },
}

fn storage_op_strategy() -> impl Strategy<Value = StorageOp> {
    prop_oneof![
        (0u8..=2, 0u8..=8, 0u8..=10).prop_map(|(actor, seq, lamport)| StorageOp::Initialize {
            actor,
            seq,
            lamport
        }),
        (0u8..=2, 0u8..=8, 0u8..=10, any::<bool>()).prop_map(|(actor, seq, lamport, stale)| {
            StorageOp::Replace {
                actor,
                seq,
                lamport,
                stale,
            }
        }),
        (0u8..=2, 1u8..=8, 1u8..=10, 0u8..=4, any::<bool>(), 0u8..=12).prop_map(
            |(actor, seq, lamport, text, stale, next_lamport)| StorageOp::AppendLocal {
                actor,
                seq,
                lamport,
                text,
                stale,
                next_lamport
            }
        ),
        (0u8..=2, 1u8..=8, 1u8..=10, 0u8..=4, 0u8..=12).prop_map(
            |(actor, seq, lamport, text, next_lamport)| StorageOp::InsertRemote {
                actor,
                seq,
                lamport,
                text,
                next_lamport
            }
        ),
        (0u8..=2, 1u8..=8).prop_map(|(actor, seq)| StorageOp::LookupKey { actor, seq }),
        any::<u8>().prop_map(|seed| StorageOp::LookupHash { seed }),
        (0u8..=2, proptest::option::of(0u8..=8), 0u8..=6).prop_map(|(actor, after, limit)| {
            StorageOp::ActorEvents {
                actor,
                after,
                limit,
            }
        }),
    ]
}

fn storage_op_sequence() -> impl Strategy<Value = Vec<StorageOp>> {
    proptest::collection::vec(storage_op_strategy(), 0..=24)
}

fn actor_for(index: u8) -> crate::ActorId {
    crate::ActorId::from_uuid(uuid::Uuid::from_bytes([index; 16]))
}

fn metadata_for(actor: u8, seq: u8, lamport: u8) -> StoreMetadata {
    let mut metadata = StoreMetadata::new(actor_for(actor))
        .with_lamport(LamportCounter::new(u64::from(lamport)).unwrap());
    if seq != 0 {
        metadata = metadata.after_local_event(
            ActorSeq::new(u64::from(seq)).unwrap(),
            LamportCounter::new(u64::from(lamport)).unwrap(),
        );
    }
    metadata
}

fn event_for(actor: u8, seq: u8, lamport: u8, text: u8) -> StoredEvent {
    stored_event_for(
        actor_for(actor),
        u64::from(seq),
        u64::from(lamport),
        &format!("text-{text}"),
    )
}

#[derive(Default)]
struct StorageModel {
    metadata: Option<StoreMetadata>,
    events: std::collections::BTreeMap<crate::EventKey, StoredEvent>,
    positions: std::collections::BTreeMap<LogPosition, crate::EventKey>,
    hashes: std::collections::HashMap<EventHash, crate::EventKey>,
}

enum ExpectedStorageError {
    MetadataMissing,
    MetadataMismatch,
    DuplicateKey,
    DuplicateHash,
}

fn assert_storage_error<T: Debug, E: Debug>(
    result: Result<T, StorageError<E>>,
    expected: ExpectedStorageError,
) {
    match (result, expected) {
        (Err(StorageError::MetadataMissing), ExpectedStorageError::MetadataMissing)
        | (Err(StorageError::MetadataMismatch), ExpectedStorageError::MetadataMismatch)
        | (Err(StorageError::DuplicateKey), ExpectedStorageError::DuplicateKey)
        | (Err(StorageError::DuplicateHash), ExpectedStorageError::DuplicateHash) => {}
        (other, _) => panic!("unexpected storage result: {:?}", other),
    }
}

impl StorageModel {
    fn append_local(
        &mut self,
        expected: StoreMetadata,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<LogPosition, ExpectedStorageError> {
        if self.metadata.is_none() {
            return Err(ExpectedStorageError::MetadataMissing);
        }
        if self.metadata != Some(expected) {
            return Err(ExpectedStorageError::MetadataMismatch);
        }
        let key = event.key();
        if self.events.contains_key(&key) {
            return Err(ExpectedStorageError::DuplicateKey);
        }
        if self.hashes.contains_key(&event.hash()) {
            return Err(ExpectedStorageError::DuplicateHash);
        }
        let position = updated.log_head();
        self.hashes.insert(event.hash(), key);
        self.positions.insert(position, key);
        self.events.insert(key, event);
        self.metadata = Some(updated);
        Ok(position)
    }

    fn insert_remote(
        &mut self,
        event: StoredEvent,
        updated: StoreMetadata,
    ) -> Result<RemoteInsert, ExpectedStorageError> {
        if self.metadata.is_none() {
            return Err(ExpectedStorageError::MetadataMissing);
        }
        let key = event.key();
        if let Some(existing) = self.events.get(&key) {
            return Ok(if existing.hash() == event.hash() {
                RemoteInsert::AlreadyPresent
            } else {
                RemoteInsert::Conflict
            });
        }
        if self.hashes.contains_key(&event.hash()) {
            return Err(ExpectedStorageError::DuplicateHash);
        }
        let position = updated.log_head();
        self.hashes.insert(event.hash(), key);
        self.positions.insert(position, key);
        self.events.insert(key, event);
        self.metadata = Some(updated);
        Ok(RemoteInsert::Inserted(position))
    }
}

fn generated_storage_operations_match_model<F>(mut factory: F, ops: Vec<StorageOp>)
where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (mut storage, _guard) = factory.create();
    let mut model = StorageModel::default();

    for op in ops {
        match op {
            StorageOp::Initialize {
                actor,
                seq,
                lamport,
            } => {
                let requested = metadata_for(actor, seq, lamport);
                let expected = model.metadata.unwrap_or(requested);
                assert_eq!(storage.initialize_metadata(requested).unwrap(), expected);
                model.metadata = Some(expected);
            }
            StorageOp::Replace {
                actor,
                seq,
                lamport,
                stale,
            } => {
                let current_head = model
                    .metadata
                    .map(|metadata| metadata.log_head())
                    .unwrap_or(LogPosition::zero());
                let updated = metadata_for(actor, seq, lamport).with_log_head(current_head);
                let expected = model.metadata.unwrap_or(updated);
                let expected_actual = if stale {
                    expected
                        .with_lamport(LamportCounter::new(expected.lamport().get() + 1).unwrap())
                } else {
                    expected
                };
                let result = storage.replace_metadata(expected_actual, updated);
                if model.metadata == Some(expected_actual) {
                    result.unwrap();
                    model.metadata = Some(updated);
                } else {
                    assert!(matches!(result, Err(StorageError::MetadataMismatch)));
                }
            }
            StorageOp::AppendLocal {
                actor,
                seq,
                lamport,
                text,
                stale,
                next_lamport,
            } => {
                let event = event_for(actor, seq, lamport, text);
                let expected = model.metadata.unwrap_or_else(|| metadata_for(0, 0, 0));
                let actual_expected = if stale {
                    expected
                        .with_lamport(LamportCounter::new(expected.lamport().get() + 1).unwrap())
                } else {
                    expected
                };
                let next_log_head = actual_expected
                    .log_head()
                    .next()
                    .expect("test histories stay below the log position limit");
                let updated = metadata_for(actor, seq, next_lamport)
                    .after_local_event(
                        event.key().seq(),
                        LamportCounter::new(u64::from(next_lamport)).unwrap(),
                    )
                    .with_log_head(next_log_head);
                match (
                    model.append_local(actual_expected, event.clone(), updated),
                    storage.append_local(actual_expected, event, updated),
                ) {
                    (Ok(expected_position), Ok(actual_position)) => {
                        assert_eq!(actual_position, expected_position)
                    }
                    (Err(expected_error), actual) => assert_storage_error(actual, expected_error),
                    (Ok(_), Err(error)) => {
                        panic!("storage rejected expected success: {:?}", error)
                    }
                }
            }
            StorageOp::InsertRemote {
                actor,
                seq,
                lamport,
                text,
                next_lamport,
            } => {
                let event = event_for(actor, seq, lamport, text);
                let current = model.metadata.unwrap_or_else(|| metadata_for(0, 0, 0));
                let next_log_head = current
                    .log_head()
                    .next()
                    .expect("test histories stay below the log position limit");
                let updated = current
                    .with_lamport(LamportCounter::new(u64::from(next_lamport)).unwrap())
                    .with_log_head(next_log_head);
                let expected = model.insert_remote(event.clone(), updated);
                let actual = storage.insert_remote(event, updated);
                match (expected, actual) {
                    (Ok(expected), Ok(actual)) => assert_eq!(actual, expected),
                    (Err(expected_error), actual) => assert!(matches!(
                        (actual, expected_error),
                        (
                            Err(StorageError::MetadataMissing),
                            ExpectedStorageError::MetadataMissing
                        ) | (
                            Err(StorageError::DuplicateHash),
                            ExpectedStorageError::DuplicateHash
                        )
                    )),
                    (Ok(_), Err(error)) => panic!("storage rejected expected outcome: {:?}", error),
                }
            }
            StorageOp::LookupKey { actor, seq } => {
                let key =
                    crate::EventKey::new(actor_for(actor), ActorSeq::new(u64::from(seq)).unwrap());
                assert_eq!(storage.event(key).unwrap(), model.events.get(&key).cloned());
            }
            StorageOp::LookupHash { seed } => {
                let hash = EventHash::from_bytes([seed; 32]);
                let expected = model
                    .hashes
                    .get(&hash)
                    .and_then(|key| model.events.get(key))
                    .cloned();
                assert_eq!(storage.event_by_hash(hash).unwrap(), expected);
            }
            StorageOp::ActorEvents {
                actor,
                after,
                limit,
            } => {
                let actor_id = actor_for(actor);
                let after = after.and_then(|seq| ActorSeq::new(u64::from(seq)));
                let expected: Vec<_> = model
                    .events
                    .iter()
                    .filter(|(key, _)| key.actor() == actor_id)
                    .filter(|(key, _)| after.is_none_or(|after| key.seq().get() > after.get()))
                    .take(usize::from(limit))
                    .map(|(_, event)| event.clone())
                    .collect();
                assert_eq!(
                    storage
                        .actor_events(actor_id, after, usize::from(limit))
                        .unwrap(),
                    expected
                );
            }
        }
        assert_eq!(storage.metadata().unwrap(), model.metadata);
    }

    for (key, event) in &model.events {
        assert_eq!(storage.event(*key).unwrap().as_ref(), Some(event));
        assert_eq!(
            storage.event_by_hash(event.hash()).unwrap().as_ref(),
            Some(event)
        );
    }
    let expected_log: Vec<LoggedEvent> = model
        .positions
        .iter()
        .map(|(position, key)| LoggedEvent::new(*position, model.events[key].clone()))
        .collect();
    assert_eq!(
        storage.events_after(LogPosition::zero(), 100).unwrap(),
        expected_log
    );
}
