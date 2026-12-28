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
