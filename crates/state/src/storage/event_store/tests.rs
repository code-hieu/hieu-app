use std::fmt::Debug;

use proptest::prelude::*;

use super::{EventStore, EventStoreError};
use crate::storage::tests::StorageFactory;
use crate::{
    ActorSeq, EventCodecError, EventDescriptor, EventPayload, EventStorage, EventType, EventValue,
    LamportCounter, LogPosition, PayloadError, SchemaVersion, decode_event, verify_event_body,
};

#[derive(Debug, PartialEq, Eq)]
struct TextPayload(String);

impl EventPayload for TextPayload {
    fn descriptor() -> EventDescriptor {
        EventDescriptor::new(
            EventType::new("test.text").unwrap(),
            SchemaVersion::new(1).unwrap(),
        )
    }

    fn to_value(&self) -> EventValue {
        EventValue::Text(self.0.clone())
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        match value {
            EventValue::Text(text) => Ok(Self(text)),
            _ => Err(PayloadError::new("expected text")),
        }
    }
}

struct DeepPayload;

impl EventPayload for DeepPayload {
    fn descriptor() -> EventDescriptor {
        EventDescriptor::new(
            EventType::new("test.deep").unwrap(),
            SchemaVersion::new(1).unwrap(),
        )
    }

    fn to_value(&self) -> EventValue {
        let mut value = EventValue::Null;
        for _ in 0..40 {
            value = EventValue::Array(vec![value]);
        }
        value
    }

    fn from_value(_: EventValue) -> Result<Self, PayloadError> {
        Err(PayloadError::new("not decoded"))
    }
}

pub(crate) fn local_appends_allocate_contiguous_sequence_and_lamport_values<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();

    let first = store.append(&TextPayload("first".to_owned())).unwrap();
    let second = store.append(&TextPayload("second".to_owned())).unwrap();

    assert_eq!(first.key().actor(), actor);
    assert_eq!(first.key().seq().get(), 1);
    assert_eq!(first.envelope().lamport().get(), 1);
    assert_eq!(second.key().seq().get(), 2);
    assert_eq!(second.envelope().lamport().get(), 2);
    assert!(verify_event_body(first.body(), first.hash()).is_ok());
    assert_eq!(
        decode_event(first.body()).unwrap().envelope(),
        first.envelope()
    );
    assert_eq!(
        store.metadata().unwrap().last_local_seq(),
        Some(ActorSeq::new(2).unwrap())
    );
    assert_eq!(store.metadata().unwrap().lamport().get(), 2);
    assert_eq!(store.storage.event(first.key()).unwrap(), Some(first));
    assert_eq!(store.storage.event(second.key()).unwrap(), Some(second));
}

pub(crate) fn reopen_retains_existing_metadata_and_sequence<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();
    let first = store.append(&TextPayload("first".to_owned())).unwrap();
    let storage = store.into_storage();

    let other_actor = crate::ActorId::generate();
    let mut reopened = EventStore::open(storage, other_actor).unwrap();
    assert_eq!(reopened.metadata().unwrap().local_actor(), actor);
    assert_eq!(
        reopened.metadata().unwrap().log_head(),
        LogPosition::first()
    );
    let log = reopened.events_after(LogPosition::zero(), 10).unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].position(), LogPosition::first());
    assert_eq!(log[0].event(), &first);

    let second = reopened.append(&TextPayload("second".to_owned())).unwrap();
    assert_eq!(second.key().seq().get(), 2);
    assert_eq!(second.envelope().lamport().get(), 2);
    assert_eq!(
        reopened.metadata().unwrap().log_head(),
        LogPosition::new(2).unwrap()
    );
    let log = reopened.events_after(LogPosition::first(), 10).unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].position(), LogPosition::new(2).unwrap());
    assert_eq!(log[0].event(), &second);
}

pub(crate) fn fork_uses_a_new_actor_and_resets_only_local_sequence<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let first_actor = crate::ActorId::generate();
    let second_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, first_actor).unwrap();
    let old_event = store.append(&TextPayload("old".to_owned())).unwrap();
    let lamport_before = store.metadata().unwrap().lamport();

    assert!(matches!(
        store.fork_actor(first_actor),
        Err(EventStoreError::ActorUnchanged)
    ));
    store.fork_actor(second_actor).unwrap();
    assert_eq!(store.metadata().unwrap().local_actor(), second_actor);
    assert_eq!(store.metadata().unwrap().last_local_seq(), None);
    assert_eq!(store.metadata().unwrap().lamport(), lamport_before);

    let new_event = store.append(&TextPayload("new".to_owned())).unwrap();
    assert_eq!(new_event.key().actor(), second_actor);
    assert_eq!(new_event.key().seq().get(), 1);
    assert_eq!(new_event.envelope().lamport().get(), 2);
    assert_eq!(
        store.storage.event(old_event.key()).unwrap(),
        Some(old_event)
    );
}

pub(crate) fn exhausted_counters_fail_before_storage_changes<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();
    let current = store.metadata().unwrap();
    let seq_max = ActorSeq::new(i64::MAX as u64).unwrap();
    let updated = current.after_local_event(seq_max, LamportCounter::new(1).unwrap());
    store.storage.replace_metadata(current, updated).unwrap();

    assert!(matches!(
        store.append(&TextPayload("sequence".to_owned())),
        Err(EventStoreError::SequenceExhausted)
    ));
    assert_eq!(store.metadata().unwrap(), updated);

    let current = store.metadata().unwrap();
    let max_lamport = current.after_local_event(
        ActorSeq::new(1).unwrap(),
        LamportCounter::new(i64::MAX as u64).unwrap(),
    );
    store
        .storage
        .replace_metadata(current, max_lamport)
        .unwrap();
    assert!(matches!(
        store.append(&TextPayload("lamport".to_owned())),
        Err(EventStoreError::LamportExhausted)
    ));
    assert_eq!(store.metadata().unwrap(), max_lamport);
    assert!(
        store
            .storage
            .actor_events(actor, None, 10)
            .unwrap()
            .is_empty()
    );
}

pub(crate) fn encoding_failure_does_not_consume_sequence_or_lamport<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();
    let initial = store.metadata().unwrap();

    assert!(matches!(
        store.append(&DeepPayload),
        Err(EventStoreError::Codec(EventCodecError::DepthLimit { .. }))
    ));
    assert_eq!(store.metadata().unwrap(), initial);
    assert!(
        store
            .storage
            .actor_events(actor, None, 10)
            .unwrap()
            .is_empty()
    );
}

fn encoded_remote_event(
    actor: crate::ActorId,
    seq: u64,
    lamport: u64,
    text: &str,
) -> crate::EncodedEvent {
    let envelope = crate::EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("test.remote").unwrap(),
        actor,
        ActorSeq::new(seq).unwrap(),
        LamportCounter::new(lamport).unwrap(),
        EventValue::Text(text.to_owned()),
    )
    .unwrap();
    crate::encode_event(&envelope).unwrap()
}

pub(crate) fn remote_events_are_inserted_and_advance_lamport_only<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let local_event = store.append(&TextPayload("local".to_owned())).unwrap();
    let remote = encoded_remote_event(remote_actor, 1, 5, "remote");

    assert!(matches!(
        store.accept_remote(remote.body(), remote.hash()).unwrap(),
        crate::RemoteInsert::Inserted(_)
    ));

    let metadata = store.metadata().unwrap();
    assert_eq!(metadata.local_actor(), local_actor);
    assert_eq!(metadata.last_local_seq(), Some(ActorSeq::first()));
    assert_eq!(metadata.lamport().get(), 5);
    assert_eq!(
        store
            .storage
            .event_by_hash(remote.hash())
            .unwrap()
            .unwrap()
            .body(),
        remote.body()
    );
    assert_eq!(
        store.storage.event(local_event.key()).unwrap(),
        Some(local_event)
    );
}

pub(crate) fn remote_duplicate_and_conflict_leave_metadata_unchanged<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let remote = encoded_remote_event(remote_actor, 1, 5, "remote");
    store.accept_remote(remote.body(), remote.hash()).unwrap();
    let metadata = store.metadata().unwrap();

    assert!(matches!(
        store.accept_remote(remote.body(), remote.hash()).unwrap(),
        crate::RemoteInsert::AlreadyPresent
    ));
    assert_eq!(store.metadata().unwrap(), metadata);

    let conflict = encoded_remote_event(remote_actor, 1, 9, "conflict");
    assert!(matches!(
        store
            .accept_remote(conflict.body(), conflict.hash())
            .unwrap(),
        crate::RemoteInsert::Conflict
    ));
    assert_eq!(store.metadata().unwrap(), metadata);
    assert_eq!(
        store
            .storage
            .event_by_hash(remote.hash())
            .unwrap()
            .unwrap()
            .body(),
        remote.body()
    );
}

pub(crate) fn remote_events_cannot_create_new_local_actor_history<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let metadata = store.metadata().unwrap();
    let claimed = encoded_remote_event(local_actor, 2, 5, "forged");

    assert!(matches!(
        store.accept_remote(claimed.body(), claimed.hash()),
        Err(EventStoreError::LocalActorEvent)
    ));
    assert_eq!(store.metadata().unwrap(), metadata);
    assert!(
        store
            .storage
            .actor_events(local_actor, None, 10)
            .unwrap()
            .is_empty()
    );
}

pub(crate) fn remote_events_must_verify_and_decode_before_mutation<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let metadata = store.metadata().unwrap();
    let remote_actor = crate::ActorId::generate();
    let remote = encoded_remote_event(remote_actor, 1, 5, "remote");

    let wrong_hash = crate::EventHash::from_bytes([0; 32]);
    assert!(matches!(
        store.accept_remote(remote.body(), wrong_hash),
        Err(EventStoreError::Hash(_))
    ));
    assert!(matches!(
        store.accept_remote(&[0xff], remote.hash()),
        Err(EventStoreError::Hash(_)) | Err(EventStoreError::Decode(_))
    ));
    assert_eq!(store.metadata().unwrap(), metadata);
    assert!(
        store
            .storage
            .actor_events(remote_actor, None, 10)
            .unwrap()
            .is_empty()
    );
}

pub(crate) fn stored_local_event_returned_remotely_is_already_present<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();
    let event = store.append(&TextPayload("local".to_owned())).unwrap();

    assert!(matches!(
        store.accept_remote(event.body(), event.hash()).unwrap(),
        crate::RemoteInsert::AlreadyPresent
    ));
}

pub(crate) fn lookups_return_exact_stored_events_or_none<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();
    let saved = store.append(&TextPayload("first".to_owned())).unwrap();

    assert_eq!(store.event(saved.key()).unwrap(), Some(saved.clone()));
    assert_eq!(
        store.event_by_hash(saved.hash()).unwrap(),
        Some(saved.clone())
    );
    assert_eq!(
        store
            .event(crate::EventKey::new(
                crate::ActorId::generate(),
                ActorSeq::first()
            ))
            .unwrap(),
        None
    );
    assert_eq!(
        store
            .event_by_hash(crate::EventHash::from_bytes([9; 32]))
            .unwrap(),
        None
    );
    let decoded = crate::decode_event(saved.body()).unwrap();
    assert_eq!(decoded.envelope(), saved.envelope());
    assert_eq!(decoded.hash(), saved.hash());
}

pub(crate) fn actor_streams_are_ordered_filtered_limited_and_isolated<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let other_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    store.append(&TextPayload("one".to_owned())).unwrap();
    store.append(&TextPayload("two".to_owned())).unwrap();

    for seq in [3, 1, 2] {
        let event = encoded_remote_event(remote_actor, seq, 1, &format!("remote-{seq}"));
        assert!(matches!(
            store.accept_remote(event.body(), event.hash()).unwrap(),
            crate::RemoteInsert::Inserted(_)
        ));
    }

    let local: Vec<_> = store
        .actor_events(local_actor, None, 10)
        .unwrap()
        .into_iter()
        .map(|event| event.key().seq().get())
        .collect();
    assert_eq!(local, [1, 2]);

    let remote = store.actor_events(remote_actor, None, 10).unwrap();
    let seqs: Vec<_> = remote.iter().map(|event| event.key().seq().get()).collect();
    assert_eq!(seqs, [1, 2, 3]);

    let page = store
        .actor_events(remote_actor, Some(ActorSeq::first()), 1)
        .unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].key().seq().get(), 2);
    assert!(
        store
            .actor_events(remote_actor, None, 0)
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .actor_events(other_actor, None, 10)
            .unwrap()
            .is_empty()
    );
}

pub(crate) fn fork_rejects_actor_ids_with_existing_events<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let existing_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let remote = encoded_remote_event(existing_actor, 1, 1, "remote");
    store.accept_remote(remote.body(), remote.hash()).unwrap();
    let metadata = store.metadata().unwrap();

    assert!(matches!(
        store.fork_actor(existing_actor),
        Err(EventStoreError::ActorAlreadyUsed)
    ));
    assert_eq!(store.metadata().unwrap(), metadata);
}

pub(crate) fn mixed_local_and_remote_activity_preserves_counter_invariants<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();

    let first_local = store.append(&TextPayload("local-1".to_owned())).unwrap();
    assert_eq!(
        (
            first_local.key().seq().get(),
            first_local.envelope().lamport().get()
        ),
        (1, 1)
    );

    let high_remote = encoded_remote_event(remote_actor, 1, 5, "remote-high");
    assert!(matches!(
        store
            .accept_remote(high_remote.body(), high_remote.hash())
            .unwrap(),
        crate::RemoteInsert::Inserted(_)
    ));
    assert_eq!(
        store.metadata().unwrap().last_local_seq(),
        Some(ActorSeq::first())
    );
    assert_eq!(store.metadata().unwrap().lamport().get(), 5);

    let low_remote = encoded_remote_event(remote_actor, 2, 3, "remote-low");
    assert!(matches!(
        store
            .accept_remote(low_remote.body(), low_remote.hash())
            .unwrap(),
        crate::RemoteInsert::Inserted(_)
    ));
    assert_eq!(
        store.metadata().unwrap().last_local_seq(),
        Some(ActorSeq::first())
    );
    assert_eq!(store.metadata().unwrap().lamport().get(), 5);

    let second_local = store.append(&TextPayload("local-2".to_owned())).unwrap();
    assert_eq!(
        (
            second_local.key().seq().get(),
            second_local.envelope().lamport().get()
        ),
        (2, 6)
    );
    assert_eq!(
        store.metadata().unwrap().last_local_seq(),
        Some(ActorSeq::new(2).unwrap())
    );
    assert_eq!(store.metadata().unwrap().lamport().get(), 6);
}

pub(crate) fn failed_operations_do_not_consume_seq_or_advance_lamport<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let initial = store.metadata().unwrap();
    let remote = encoded_remote_event(remote_actor, 1, 5, "remote");

    let wrong_hash = crate::EventHash::from_bytes([0; 32]);
    assert!(matches!(
        store.accept_remote(remote.body(), wrong_hash),
        Err(EventStoreError::Hash(_))
    ));
    assert_eq!(store.metadata().unwrap(), initial);

    let invalid_body = [0xffu8];
    let invalid_hash = crate::hash_event_body(&invalid_body);
    assert!(matches!(
        store.accept_remote(&invalid_body, invalid_hash),
        Err(EventStoreError::Decode(_))
    ));
    assert_eq!(store.metadata().unwrap(), initial);

    assert!(matches!(
        store.accept_remote(remote.body(), remote.hash()).unwrap(),
        crate::RemoteInsert::Inserted(_)
    ));
    let after_remote = store.metadata().unwrap();
    assert_eq!(after_remote.lamport().get(), 5);

    let conflict = encoded_remote_event(remote_actor, 1, 9, "conflict");
    assert!(matches!(
        store
            .accept_remote(conflict.body(), conflict.hash())
            .unwrap(),
        crate::RemoteInsert::Conflict
    ));
    assert_eq!(store.metadata().unwrap(), after_remote);

    let forged = encoded_remote_event(local_actor, 2, 9, "forged");
    assert!(matches!(
        store.accept_remote(forged.body(), forged.hash()),
        Err(EventStoreError::LocalActorEvent)
    ));
    assert_eq!(store.metadata().unwrap(), after_remote);

    assert!(matches!(
        store.append(&DeepPayload),
        Err(EventStoreError::Codec(EventCodecError::DepthLimit { .. }))
    ));
    assert_eq!(store.metadata().unwrap(), after_remote);

    let next = store.append(&TextPayload("next".to_owned())).unwrap();
    assert_eq!(next.key().seq().get(), 1);
    assert_eq!(next.envelope().lamport().get(), 6);
}

pub(crate) fn reopen_preserves_mixed_local_and_remote_history<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let first_local = store.append(&TextPayload("local-1".to_owned())).unwrap();
    let remote = encoded_remote_event(remote_actor, 1, 5, "remote");
    store.accept_remote(remote.body(), remote.hash()).unwrap();
    let second_local = store.append(&TextPayload("local-2".to_owned())).unwrap();

    let storage = store.into_storage();
    let reopened_actor = crate::ActorId::generate();
    let mut reopened = EventStore::open(storage, reopened_actor).unwrap();
    let metadata = reopened.metadata().unwrap();
    assert_eq!(metadata.local_actor(), local_actor);
    assert_eq!(metadata.last_local_seq(), Some(ActorSeq::new(2).unwrap()));
    assert_eq!(metadata.lamport().get(), 6);
    assert_eq!(metadata.log_head(), LogPosition::new(3).unwrap());
    let log = reopened.events_after(LogPosition::zero(), 10).unwrap();
    let positions: Vec<_> = log.iter().map(|logged| logged.position()).collect();
    assert_eq!(
        positions,
        [
            LogPosition::new(1).unwrap(),
            LogPosition::new(2).unwrap(),
            LogPosition::new(3).unwrap(),
        ]
    );
    assert_eq!(log[0].event(), &first_local);
    assert_eq!(log[1].event().hash(), remote.hash());
    assert_eq!(log[2].event(), &second_local);
    assert_eq!(
        reopened.event(first_local.key()).unwrap(),
        Some(first_local)
    );
    assert_eq!(
        reopened.event(second_local.key()).unwrap(),
        Some(second_local)
    );
    assert_eq!(
        reopened
            .event_by_hash(remote.hash())
            .unwrap()
            .unwrap()
            .key()
            .actor(),
        remote_actor
    );
}

pub(crate) fn fork_with_mixed_history_retains_old_events_and_continues_safely<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let old_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let new_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, old_actor).unwrap();
    let old_event = store.append(&TextPayload("old".to_owned())).unwrap();
    let remote = encoded_remote_event(remote_actor, 1, 5, "remote");
    store.accept_remote(remote.body(), remote.hash()).unwrap();

    store.fork_actor(new_actor).unwrap();
    let new_event = store.append(&TextPayload("new".to_owned())).unwrap();
    assert_eq!(new_event.key().actor(), new_actor);
    assert_eq!(new_event.key().seq().get(), 1);
    assert_eq!(new_event.envelope().lamport().get(), 6);
    assert_eq!(store.event(old_event.key()).unwrap(), Some(old_event));
    assert_eq!(
        store
            .event_by_hash(remote.hash())
            .unwrap()
            .unwrap()
            .key()
            .actor(),
        remote_actor
    );
    assert!(matches!(
        store.accept_remote(remote.body(), remote.hash()).unwrap(),
        crate::RemoteInsert::AlreadyPresent
    ));
    let conflict = encoded_remote_event(remote_actor, 1, 9, "conflict");
    let before = store.metadata().unwrap();
    assert!(matches!(
        store
            .accept_remote(conflict.body(), conflict.hash())
            .unwrap(),
        crate::RemoteInsert::Conflict
    ));
    assert_eq!(store.metadata().unwrap(), before);
}

pub(crate) fn lookups_and_streams_agree_after_mixed_operations<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();
    let local = store.append(&TextPayload("local".to_owned())).unwrap();
    let remote1 = encoded_remote_event(remote_actor, 1, 2, "remote-1");
    let remote2 = encoded_remote_event(remote_actor, 2, 3, "remote-2");
    store.accept_remote(remote1.body(), remote1.hash()).unwrap();
    store.accept_remote(remote2.body(), remote2.hash()).unwrap();

    let stream = store.actor_events(remote_actor, None, 10).unwrap();
    assert_eq!(stream.len(), 2);
    for (stored, expected) in stream.iter().zip([&remote1, &remote2]) {
        assert_eq!(stored.hash(), expected.hash());
        assert_eq!(store.event(stored.key()).unwrap().as_ref(), Some(stored));
        assert_eq!(
            store.event_by_hash(stored.hash()).unwrap().as_ref(),
            Some(stored)
        );
        let decoded = decode_event(stored.body()).unwrap();
        assert_eq!(decoded.envelope(), stored.envelope());
        assert_eq!(decoded.hash(), stored.hash());
        verify_event_body(stored.body(), stored.hash()).unwrap();
    }
    assert_eq!(store.event(local.key()).unwrap(), Some(local));
}

pub(crate) fn positions_are_shared_and_failures_do_not_consume_them<F: StorageFactory>(
    mut factory: F,
) where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();
    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, local_actor).unwrap();

    let first = store.append(&TextPayload("first".to_owned())).unwrap();
    assert_eq!(store.metadata().unwrap().log_head(), LogPosition::first());

    let remote = encoded_remote_event(remote_actor, 1, 5, "remote");
    assert_eq!(
        store.accept_remote(remote.body(), remote.hash()).unwrap(),
        crate::RemoteInsert::Inserted(LogPosition::new(2).unwrap())
    );
    let metadata = store.metadata().unwrap();
    assert_eq!(metadata.log_head(), LogPosition::new(2).unwrap());

    assert_eq!(
        store.accept_remote(remote.body(), remote.hash()).unwrap(),
        crate::RemoteInsert::AlreadyPresent
    );
    assert_eq!(store.metadata().unwrap(), metadata);

    let conflict = encoded_remote_event(remote_actor, 1, 9, "conflict");
    assert_eq!(
        store
            .accept_remote(conflict.body(), conflict.hash())
            .unwrap(),
        crate::RemoteInsert::Conflict
    );
    assert_eq!(store.metadata().unwrap(), metadata);

    let wrong_hash = crate::EventHash::from_bytes([0; 32]);
    assert!(matches!(
        store.accept_remote(remote.body(), wrong_hash),
        Err(EventStoreError::Hash(_))
    ));
    assert!(matches!(
        store.append(&DeepPayload),
        Err(EventStoreError::Codec(EventCodecError::DepthLimit { .. }))
    ));
    assert_eq!(store.metadata().unwrap(), metadata);

    let second = store.append(&TextPayload("second".to_owned())).unwrap();
    assert_eq!(second.key().seq().get(), 2);
    assert_eq!(second.envelope().lamport().get(), 6);
    assert_eq!(
        store.metadata().unwrap().log_head(),
        LogPosition::new(3).unwrap()
    );

    let log = store.events_after(LogPosition::zero(), 10).unwrap();
    assert_eq!(log.len(), 3);
    assert_eq!(log[0].position(), LogPosition::first());
    assert_eq!(log[0].event(), &first);
    assert_eq!(log[1].position(), LogPosition::new(2).unwrap());
    assert_eq!(log[1].event().hash(), remote.hash());
    assert_eq!(log[2].position(), LogPosition::new(3).unwrap());
    assert_eq!(log[2].event(), &second);

    let page = store.events_after(LogPosition::first(), 1).unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].position(), LogPosition::new(2).unwrap());
}

pub(crate) fn exhausted_log_position_fails_before_storage_changes<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();
    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();
    let current = store.metadata().unwrap();
    let exhausted = crate::StoreMetadata::from_parts(
        current.local_actor(),
        current.last_local_seq(),
        current.lamport(),
        LogPosition::new(i64::MAX as u64).unwrap(),
    );
    store.storage.replace_metadata(current, exhausted).unwrap();

    assert!(matches!(
        store.append(&TextPayload("local".to_owned())),
        Err(EventStoreError::LogPositionExhausted)
    ));
    assert_eq!(store.metadata().unwrap(), exhausted);

    let remote_actor = crate::ActorId::generate();
    let remote = encoded_remote_event(remote_actor, 1, 1, "remote");
    assert!(matches!(
        store.accept_remote(remote.body(), remote.hash()),
        Err(EventStoreError::LogPositionExhausted)
    ));
    assert_eq!(store.metadata().unwrap(), exhausted);
    assert!(
        store
            .events_after(LogPosition::zero(), 10)
            .unwrap()
            .is_empty()
    );
}

#[derive(Debug, Clone)]
pub(crate) enum EventStoreOp {
    AppendLocal {
        text: u8,
    },
    AcceptRemote {
        actor: u8,
        seq: u8,
        lamport: u8,
        text: u8,
    },
    DuplicateExisting {
        index: u8,
    },
    ConflictExisting {
        index: u8,
        lamport: u8,
        text: u8,
    },
    BadHash {
        actor: u8,
        seq: u8,
        lamport: u8,
        text: u8,
        hash: u8,
    },
    InvalidBytes,
    Fork {
        actor: u8,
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

pub(crate) fn event_store_op_sequence() -> impl Strategy<Value = Vec<EventStoreOp>> {
    let op = prop_oneof![
        3 => (0u8..=4).prop_map(|text| EventStoreOp::AppendLocal { text }),
        4 => (0u8..=2, 1u8..=5, 1u8..=6, 0u8..=4).prop_map(|(actor, seq, lamport, text)| EventStoreOp::AcceptRemote { actor, seq, lamport, text }),
        1 => any::<u8>().prop_map(|index| EventStoreOp::DuplicateExisting { index }),
        1 => (any::<u8>(), 1u8..=6, 0u8..=4).prop_map(|(index, lamport, text)| EventStoreOp::ConflictExisting { index, lamport, text }),
        1 => (0u8..=2, 1u8..=5, 1u8..=6, 0u8..=4, any::<u8>()).prop_map(|(actor, seq, lamport, text, hash)| EventStoreOp::BadHash { actor, seq, lamport, text, hash }),
        1 => Just(EventStoreOp::InvalidBytes),
        1 => (0u8..=4).prop_map(|actor| EventStoreOp::Fork { actor }),
        1 => (0u8..=3, 1u8..=5).prop_map(|(actor, seq)| EventStoreOp::LookupKey { actor, seq }),
        1 => any::<u8>().prop_map(|seed| EventStoreOp::LookupHash { seed }),
        1 => (0u8..=3, proptest::option::of(0u8..=5), 0u8..=5).prop_map(|(actor, after, limit)| EventStoreOp::ActorEvents { actor, after, limit }),
    ];
    proptest::collection::vec(op, 0..=24)
}

fn actor_for(index: u8) -> crate::ActorId {
    crate::ActorId::from_uuid(uuid::Uuid::from_bytes([index; 16]))
}

fn local_event(actor: crate::ActorId, seq: u8, lamport: u8, text: u8) -> crate::StoredEvent {
    let envelope = crate::EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("test.text").unwrap(),
        actor,
        ActorSeq::new(u64::from(seq)).unwrap(),
        LamportCounter::new(u64::from(lamport)).unwrap(),
        EventValue::Text(format!("text-{text}")),
    )
    .unwrap();
    let encoded = crate::encode_event(&envelope).unwrap();
    crate::StoredEvent::new(envelope, encoded.body().to_vec(), encoded.hash())
}

fn remote_event(actor: crate::ActorId, seq: u8, lamport: u8, text: u8) -> crate::EncodedEvent {
    let envelope = crate::EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("test.remote").unwrap(),
        actor,
        ActorSeq::new(u64::from(seq)).unwrap(),
        LamportCounter::new(u64::from(lamport)).unwrap(),
        EventValue::Text(format!("remote-{text}")),
    )
    .unwrap();
    crate::encode_event(&envelope).unwrap()
}

struct EventStoreModel {
    local_actor: crate::ActorId,
    last_seq: Option<ActorSeq>,
    lamport: LamportCounter,
    log_head: crate::LogPosition,
    events: std::collections::BTreeMap<crate::EventKey, crate::StoredEvent>,
    hashes: std::collections::HashMap<crate::EventHash, crate::EventKey>,
}

impl EventStoreModel {
    fn new(actor: crate::ActorId) -> Self {
        Self {
            local_actor: actor,
            last_seq: None,
            lamport: LamportCounter::zero(),
            log_head: crate::LogPosition::zero(),
            events: std::collections::BTreeMap::new(),
            hashes: std::collections::HashMap::new(),
        }
    }

    fn next_seq(&self) -> ActorSeq {
        match self.last_seq {
            None => ActorSeq::first(),
            Some(seq) => seq.next().unwrap(),
        }
    }
}

pub(crate) fn generated_event_store_operations_match_model<F>(
    mut factory: F,
    ops: Vec<EventStoreOp>,
) where
    F: StorageFactory,
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let initial_actor = actor_for(0);
    let (backend, _guard) = factory.create();
    let mut store = EventStore::open(backend, initial_actor).unwrap();
    let mut model = EventStoreModel::new(initial_actor);

    for op in ops {
        match op {
            EventStoreOp::AppendLocal { text } => {
                let seq = model.next_seq();
                let lamport = model.lamport.get() + 1;
                let expected = local_event(model.local_actor, seq.get() as u8, lamport as u8, text);
                let actual = store.append(&TextPayload(format!("text-{text}"))).unwrap();
                assert_eq!(actual, expected);
                model.last_seq = Some(seq);
                model.lamport = LamportCounter::new(lamport).unwrap();
                model.log_head = model
                    .log_head
                    .next()
                    .expect("test histories stay below the log position limit");
                model.hashes.insert(actual.hash(), actual.key());
                model.events.insert(actual.key(), actual);
            }
            EventStoreOp::AcceptRemote {
                actor,
                seq,
                lamport,
                text,
            } => {
                let encoded = remote_event(actor_for(actor), seq, lamport, text);
                let envelope = crate::decode_event(encoded.body()).unwrap().into_envelope();
                let key = envelope.event_key();
                if key.actor() == model.local_actor && !model.events.contains_key(&key) {
                    assert!(matches!(
                        store.accept_remote(encoded.body(), encoded.hash()),
                        Err(EventStoreError::LocalActorEvent)
                    ));
                    continue;
                }
                let expected = match model.events.get(&key) {
                    Some(existing) if existing.hash() == encoded.hash() => {
                        crate::RemoteInsert::AlreadyPresent
                    }
                    Some(_) => crate::RemoteInsert::Conflict,
                    None => {
                        model.lamport = model.lamport.max(envelope.lamport());
                        model.log_head = model
                            .log_head
                            .next()
                            .expect("test histories stay below the log position limit");
                        model.hashes.insert(encoded.hash(), key);
                        model.events.insert(
                            key,
                            crate::StoredEvent::new(
                                envelope,
                                encoded.body().to_vec(),
                                encoded.hash(),
                            ),
                        );
                        crate::RemoteInsert::Inserted(model.log_head)
                    }
                };
                assert_eq!(
                    store.accept_remote(encoded.body(), encoded.hash()).unwrap(),
                    expected
                );
            }
            EventStoreOp::DuplicateExisting { index } => {
                if let Some(event) = model.events.values().nth(usize::from(index)).cloned() {
                    assert_eq!(
                        store.accept_remote(event.body(), event.hash()).unwrap(),
                        crate::RemoteInsert::AlreadyPresent
                    );
                }
            }
            EventStoreOp::ConflictExisting {
                index,
                lamport,
                text,
            } => {
                let Some((key, _)) = model
                    .events
                    .iter()
                    .nth(usize::from(index))
                    .map(|(k, v)| (*k, v.clone()))
                else {
                    continue;
                };
                let encoded = remote_event(key.actor(), key.seq().get() as u8, lamport, text);
                let existing = model.events.get(&key).unwrap().clone();
                let expected = if existing.hash() == encoded.hash() {
                    crate::RemoteInsert::AlreadyPresent
                } else {
                    crate::RemoteInsert::Conflict
                };
                assert_eq!(
                    store.accept_remote(encoded.body(), encoded.hash()).unwrap(),
                    expected
                );
            }
            EventStoreOp::BadHash {
                actor,
                seq,
                lamport,
                text,
                hash,
            } => {
                let encoded = remote_event(actor_for(actor), seq, lamport, text);
                let wrong = crate::EventHash::from_bytes([hash; 32]);
                if wrong != encoded.hash() {
                    assert!(matches!(
                        store.accept_remote(encoded.body(), wrong),
                        Err(EventStoreError::Hash(_))
                    ));
                }
            }
            EventStoreOp::InvalidBytes => {
                let body = [0xffu8];
                let hash = crate::hash_event_body(&body);
                assert!(matches!(
                    store.accept_remote(&body, hash),
                    Err(EventStoreError::Decode(_))
                ));
            }
            EventStoreOp::Fork { actor } => {
                let new_actor = actor_for(actor);
                let used = model.events.keys().any(|key| key.actor() == new_actor);
                if new_actor == model.local_actor {
                    assert!(matches!(
                        store.fork_actor(new_actor),
                        Err(EventStoreError::ActorUnchanged)
                    ));
                } else if used {
                    assert!(matches!(
                        store.fork_actor(new_actor),
                        Err(EventStoreError::ActorAlreadyUsed)
                    ));
                } else {
                    store.fork_actor(new_actor).unwrap();
                    model.local_actor = new_actor;
                    model.last_seq = None;
                }
            }
            EventStoreOp::LookupKey { actor, seq } => {
                let key =
                    crate::EventKey::new(actor_for(actor), ActorSeq::new(u64::from(seq)).unwrap());
                assert_eq!(store.event(key).unwrap(), model.events.get(&key).cloned());
            }
            EventStoreOp::LookupHash { seed } => {
                let hash = crate::EventHash::from_bytes([seed; 32]);
                let expected = model
                    .hashes
                    .get(&hash)
                    .and_then(|key| model.events.get(key))
                    .cloned();
                assert_eq!(store.event_by_hash(hash).unwrap(), expected);
            }
            EventStoreOp::ActorEvents {
                actor,
                after,
                limit,
            } => {
                let actor = actor_for(actor);
                let after = after.and_then(|seq| ActorSeq::new(u64::from(seq)));
                let expected: Vec<_> = model
                    .events
                    .iter()
                    .filter(|(key, _)| key.actor() == actor)
                    .filter(|(key, _)| after.is_none_or(|after| key.seq().get() > after.get()))
                    .take(usize::from(limit))
                    .map(|(_, event)| event.clone())
                    .collect();
                assert_eq!(
                    store
                        .actor_events(actor, after, usize::from(limit))
                        .unwrap(),
                    expected
                );
            }
        }
        let metadata = store.metadata().unwrap();
        assert_eq!(metadata.local_actor(), model.local_actor);
        assert_eq!(metadata.last_local_seq(), model.last_seq);
        assert_eq!(metadata.lamport(), model.lamport);
        assert_eq!(metadata.log_head(), model.log_head);
    }
}
