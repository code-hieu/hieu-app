use super::{
    ActorSeq, EventEnvelope, EventEnvelopeError, EventKey, EventMap, EventType, EventValue,
    LamportCounter, SchemaVersion,
};

#[test]
fn envelopes_expose_typed_fields_and_derive_their_key() {
    let actor = crate::ActorId::generate();
    let seq = ActorSeq::new(3).unwrap();
    let lamport = LamportCounter::new(9).unwrap();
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
