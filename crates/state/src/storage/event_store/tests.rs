use std::fmt::Debug;

use super::{EventStore, EventStoreError};
use crate::storage::tests::StorageFactory;
use crate::{
    ActorSeq, EventCodecError, EventDescriptor, EventPayload, EventStorage, EventType, EventValue,
    LamportCounter, PayloadError, SchemaVersion, decode_event, verify_event_body,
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
    assert_eq!(store.storage().event(first.key()).unwrap(), Some(first));
    assert_eq!(store.storage().event(second.key()).unwrap(), Some(second));
}

pub(crate) fn reopen_retains_existing_metadata_and_sequence<F: StorageFactory>(mut factory: F)
where
    <F::Storage as EventStorage>::BackendError: Debug,
{
    let (storage, _guard) = factory.create();

    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(storage, actor).unwrap();
    store.append(&TextPayload("first".to_owned())).unwrap();
    let storage = store.into_storage();

    let other_actor = crate::ActorId::generate();
    let mut reopened = EventStore::open(storage, other_actor).unwrap();
    assert_eq!(reopened.metadata().unwrap().local_actor(), actor);
    let second = reopened.append(&TextPayload("second".to_owned())).unwrap();
    assert_eq!(second.key().seq().get(), 2);
    assert_eq!(second.envelope().lamport().get(), 2);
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
        store.storage().event(old_event.key()).unwrap(),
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
    let seq_max = ActorSeq::new(u64::MAX).unwrap();
    let updated = current.after_local_event(seq_max, LamportCounter::new(1));
    store.storage.replace_metadata(current, updated).unwrap();

    assert!(matches!(
        store.append(&TextPayload("sequence".to_owned())),
        Err(EventStoreError::SequenceExhausted)
    ));
    assert_eq!(store.metadata().unwrap(), updated);

    let current = store.metadata().unwrap();
    let max_lamport =
        current.after_local_event(ActorSeq::new(1).unwrap(), LamportCounter::new(u64::MAX));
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
            .storage()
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
            .storage()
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
        LamportCounter::new(lamport),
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
        crate::RemoteInsert::Inserted
    ));

    let metadata = store.metadata().unwrap();
    assert_eq!(metadata.local_actor(), local_actor);
    assert_eq!(metadata.last_local_seq(), Some(ActorSeq::first()));
    assert_eq!(metadata.lamport().get(), 5);
    assert_eq!(
        store
            .storage()
            .event_by_hash(remote.hash())
            .unwrap()
            .unwrap()
            .body(),
        remote.body()
    );
    assert_eq!(
        store.storage().event(local_event.key()).unwrap(),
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
            .storage()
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
            .storage()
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
            .storage()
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
            crate::RemoteInsert::Inserted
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
        crate::RemoteInsert::Inserted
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
        crate::RemoteInsert::Inserted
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
        crate::RemoteInsert::Inserted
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
    let reopened = EventStore::open(storage, reopened_actor).unwrap();
    let metadata = reopened.metadata().unwrap();
    assert_eq!(metadata.local_actor(), local_actor);
    assert_eq!(metadata.last_local_seq(), Some(ActorSeq::new(2).unwrap()));
    assert_eq!(metadata.lamport().get(), 6);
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
