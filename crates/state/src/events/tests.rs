use super::{
    ActorSeq, EventEnvelope, EventEnvelopeError, EventHash, EventKey, EventMap, EventType,
    EventValue, LamportCounter, SchemaVersion, StoreMetadata, StoredEvent,
};

use super::test_support::sample_event_envelope;

#[test]
fn envelopes_expose_typed_fields_and_derive_their_key() {
    let actor = crate::ActorId::generate();
    let seq = ActorSeq::new(3).unwrap();
    let lamport = LamportCounter::new(9);
    let event_type = EventType::new("document.created").unwrap();
    let schema_version = SchemaVersion::new(1).unwrap();
    let payload = EventValue::Map(EventMap::new([]).unwrap());

    let envelope = EventEnvelope::new(
        schema_version,
        event_type.clone(),
        actor,
        seq,
        lamport,
        payload.clone(),
    )
    .unwrap();

    assert_eq!(envelope.schema_version(), schema_version);
    assert_eq!(envelope.event_type(), &event_type);
    assert_eq!(envelope.actor_id(), actor);
    assert_eq!(envelope.seq(), seq);
    assert_eq!(envelope.lamport(), lamport);
    assert_eq!(envelope.payload(), &payload);
    assert_eq!(envelope.event_key(), EventKey::new(actor, seq));
}

#[test]
fn envelopes_reject_zero_lamport_values() {
    let result = EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("document.created").unwrap(),
        crate::ActorId::generate(),
        ActorSeq::first(),
        LamportCounter::zero(),
        EventValue::Null,
    );
    assert_eq!(result, Err(EventEnvelopeError::ZeroLamport));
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
