use crate::{
    ActorSeq, EventEnvelope, EventHash, EventType, EventValue, LamportCounter, SchemaVersion,
    StoreMetadata, StoredEvent,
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
