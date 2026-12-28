use super::{EventStore, EventStoreError};
use crate::{
    ActorSeq, EventCodecError, EventDescriptor, EventPayload, EventStorage, EventType, EventValue,
    LamportCounter, MemoryEventStorage, PayloadError, SchemaVersion, decode_event,
    verify_event_body,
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

#[test]
fn local_appends_allocate_contiguous_sequence_and_lamport_values() {
    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), actor).unwrap();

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

#[test]
fn reopen_retains_existing_metadata_and_sequence() {
    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), actor).unwrap();
    store.append(&TextPayload("first".to_owned())).unwrap();
    let storage = store.into_storage();

    let other_actor = crate::ActorId::generate();
    let mut reopened = EventStore::open(storage, other_actor).unwrap();
    assert_eq!(reopened.metadata().unwrap().local_actor(), actor);
    let second = reopened.append(&TextPayload("second".to_owned())).unwrap();
    assert_eq!(second.key().seq().get(), 2);
    assert_eq!(second.envelope().lamport().get(), 2);
}

#[test]
fn fork_uses_a_new_actor_and_resets_only_local_sequence() {
    let first_actor = crate::ActorId::generate();
    let second_actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), first_actor).unwrap();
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

#[test]
fn exhausted_counters_fail_before_storage_changes() {
    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), actor).unwrap();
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

#[test]
fn encoding_failure_does_not_consume_sequence_or_lamport() {
    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), actor).unwrap();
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

#[test]
fn remote_events_are_inserted_and_advance_lamport_only() {
    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), local_actor).unwrap();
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

#[test]
fn remote_duplicate_and_conflict_leave_metadata_unchanged() {
    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), local_actor).unwrap();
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

#[test]
fn remote_events_cannot_create_new_local_actor_history() {
    let local_actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), local_actor).unwrap();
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

#[test]
fn remote_events_must_verify_and_decode_before_mutation() {
    let local_actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), local_actor).unwrap();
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

#[test]
fn stored_local_event_returned_remotely_is_already_present() {
    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), actor).unwrap();
    let event = store.append(&TextPayload("local".to_owned())).unwrap();

    assert!(matches!(
        store.accept_remote(event.body(), event.hash()).unwrap(),
        crate::RemoteInsert::AlreadyPresent
    ));
}

#[test]
fn lookups_return_exact_stored_events_or_none() {
    let actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), actor).unwrap();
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

#[test]
fn actor_streams_are_ordered_filtered_limited_and_isolated() {
    let local_actor = crate::ActorId::generate();
    let remote_actor = crate::ActorId::generate();
    let other_actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), local_actor).unwrap();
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

#[test]
fn fork_rejects_actor_ids_with_existing_events() {
    let local_actor = crate::ActorId::generate();
    let existing_actor = crate::ActorId::generate();
    let mut store = EventStore::open(MemoryEventStorage::new(), local_actor).unwrap();
    let remote = encoded_remote_event(existing_actor, 1, 1, "remote");
    store.accept_remote(remote.body(), remote.hash()).unwrap();
    let metadata = store.metadata().unwrap();

    assert!(matches!(
        store.fork_actor(existing_actor),
        Err(EventStoreError::ActorAlreadyUsed)
    ));
    assert_eq!(store.metadata().unwrap(), metadata);
}
