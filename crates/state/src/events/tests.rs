use super::{
    ActorSeq, EventEnvelope, EventEnvelopeError, EventHash, EventHashError, EventInteger, EventKey,
    EventMap, EventMapError, EventPayload, EventType, EventTypeError, EventValue, LamportCounter,
    MAX_EVENT_TYPE_LEN, SchemaVersion, StoreMetadata, StoredEvent, encode_event, hash_event_body,
    verify_event_body,
};

use super::test_support::{TestTextPayload, sample_event_envelope};

fn text(value: &str) -> EventValue {
    EventValue::Text(value.to_owned())
}

#[test]
fn integers_use_one_canonical_representation() {
    assert_eq!(EventInteger::from_i64(0), EventInteger::from_u64(0));
    assert_eq!(EventInteger::from_i64(42), EventInteger::from_u64(42));
    assert_eq!(EventInteger::from_i64(-1).as_u64(), None);
    assert_eq!(EventInteger::from_i64(-1).as_i64(), Some(-1));
    assert_eq!(EventInteger::from_u64(u64::MAX).as_i64(), None);
    assert_eq!(EventInteger::from_u64(u64::MAX).as_u64(), Some(u64::MAX));
}

#[test]
fn maps_reject_duplicate_keys() {
    let result = EventMap::new([
        ("same".to_owned(), text("a")),
        ("other".to_owned(), text("b")),
        ("same".to_owned(), text("c")),
    ]);
    assert_eq!(result, Err(EventMapError::DuplicateKey));
}

#[test]
fn maps_are_sorted_by_canonical_encoded_key_order() {
    let forward = EventMap::new([
        ("a".to_owned(), EventValue::Bool(true)),
        ("z".to_owned(), EventValue::Bool(false)),
        ("aa".to_owned(), EventValue::Null),
    ])
    .unwrap();
    let reversed = EventMap::new([
        ("aa".to_owned(), EventValue::Null),
        ("z".to_owned(), EventValue::Bool(false)),
        ("a".to_owned(), EventValue::Bool(true)),
    ])
    .unwrap();

    assert_eq!(forward, reversed);
    let keys: Vec<_> = forward.iter().map(|(key, _)| key).collect();
    assert_eq!(keys, ["a", "z", "aa"]);
    assert_eq!(forward.get("z"), Some(&EventValue::Bool(false)));
    assert_eq!(forward.get("missing"), None);
    assert_eq!(forward.len(), 3);
    assert!(!forward.is_empty());
}

#[test]
fn actor_sequences_start_at_one_and_increment_without_wrapping() {
    assert_eq!(ActorSeq::new(0), None);
    assert_eq!(ActorSeq::first().get(), 1);
    assert_eq!(ActorSeq::new(2).unwrap().get(), 2);
    let mut seq = ActorSeq::first();
    for expected in 2..=4 {
        seq = seq.next().unwrap();
        assert_eq!(seq.get(), expected);
    }
    assert_eq!(ActorSeq::new(u64::MAX).unwrap().next(), None);
}

#[test]
fn lamport_clock_ticks_and_observes_without_decreasing() {
    let mut clock = LamportCounter::zero();
    assert_eq!(clock.get(), 0);
    assert_eq!(clock.tick().unwrap().get(), 1);
    assert_eq!(clock.tick().unwrap().get(), 2);

    clock.observe(LamportCounter::new(7));
    assert_eq!(clock.get(), 7);
    clock.observe(LamportCounter::new(3));
    assert_eq!(clock.get(), 7);
    assert_eq!(clock.tick().unwrap().get(), 8);

    let mut maximum = LamportCounter::new(u64::MAX);
    assert_eq!(maximum.tick(), None);
    assert_eq!(maximum.get(), u64::MAX);
}

#[test]
fn schema_versions_must_be_positive() {
    assert_eq!(SchemaVersion::new(0), None);
    assert_eq!(SchemaVersion::new(1).unwrap().get(), 1);
    assert_eq!(SchemaVersion::new(u16::MAX).unwrap().get(), u16::MAX);
}

#[test]
fn event_type_accepts_only_stable_wire_identifiers() {
    for valid in [
        "created",
        "document.created",
        "state_v2.document_created",
        "a.b.c",
    ] {
        let event_type = EventType::new(valid).unwrap();
        assert_eq!(event_type.as_str(), valid);
        assert_eq!(event_type.to_string(), valid);
        assert_eq!(valid.parse::<EventType>().unwrap(), event_type);
    }

    for (invalid, expected) in [
        ("", EventTypeError::Empty),
        ("document..created", EventTypeError::InvalidSegment),
        (".document", EventTypeError::InvalidSegment),
        ("document.", EventTypeError::InvalidSegment),
        ("Document.created", EventTypeError::InvalidSegment),
        ("document-created", EventTypeError::InvalidSegment),
        ("document.1created", EventTypeError::InvalidSegment),
        ("document.créé", EventTypeError::InvalidSegment),
    ] {
        assert_eq!(EventType::new(invalid), Err(expected), "input: {invalid:?}");
    }

    let too_long = "a".repeat(MAX_EVENT_TYPE_LEN + 1);
    assert_eq!(
        EventType::new(&too_long),
        Err(EventTypeError::TooLong {
            limit: MAX_EVENT_TYPE_LEN
        })
    );
    assert!(EventType::new(&"a".repeat(MAX_EVENT_TYPE_LEN)).is_ok());
}

#[test]
fn unknown_valid_event_types_are_preserved_verbatim() {
    let future = EventType::new("future_kind.new_event").unwrap();
    assert_eq!(future.as_str(), "future_kind.new_event");
}

#[test]
fn event_hashes_compare_as_unsigned_bytes_and_format_as_hex() {
    let mut low = [0u8; 32];
    low[31] = 1;
    let mut high = [0u8; 32];
    high[0] = 1;
    let low = EventHash::from_bytes(low);
    let high = EventHash::from_bytes(high);

    assert!(low < high);
    assert_eq!(low.as_bytes()[31], 1);
    assert_eq!(low.to_hex().len(), 64);
    assert_eq!(low.to_string(), low.to_hex());
    assert_eq!(
        low.to_hex(),
        "0000000000000000000000000000000000000000000000000000000000000001"
    );
}

#[test]
fn event_keys_combine_actor_and_sequence() {
    let actor = crate::ActorId::generate();
    let seq = ActorSeq::new(7).unwrap();
    let key = EventKey::new(actor, seq);

    assert_eq!(key.actor(), actor);
    assert_eq!(key.seq(), seq);
    assert_eq!(key.to_string(), format!("{actor}:7"));
    assert_eq!(key, EventKey::new(actor, seq));
}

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
fn typed_payloads_round_trip_and_construct_envelopes() {
    let payload = TestTextPayload("hello".to_owned());
    let actor = crate::ActorId::generate();
    let seq = ActorSeq::first();
    let lamport = LamportCounter::new(4);
    let envelope = EventEnvelope::from_payload(&payload, actor, seq, lamport).unwrap();

    assert_eq!(
        envelope.event_type().as_str(),
        TestTextPayload::descriptor().event_type().as_str()
    );
    assert_eq!(
        envelope.schema_version(),
        TestTextPayload::descriptor().schema_version()
    );
    assert_eq!(envelope.payload(), &EventValue::Text("hello".to_owned()));
    assert_eq!(envelope.event_key(), EventKey::new(actor, seq));

    let value = payload.to_value();
    assert_eq!(TestTextPayload::from_value(value).unwrap(), payload);
    assert_eq!(
        TestTextPayload::from_value(EventValue::Null)
            .unwrap_err()
            .reason(),
        "expected text"
    );
}

#[test]
fn event_hash_uses_the_domain_separator_and_known_vector() {
    let encoded = encode_event(&sample_event_envelope()).unwrap();

    assert_eq!(
        encoded.body().len(),
        44,
        "encoded body unexpectedly changed size"
    );
    assert_eq!(
        encoded.hash().to_hex(),
        "35e71991174ca5033f4fcf5278ac966a31f1c605e1c8943452b3157d2d69058e"
    );
    assert_ne!(
        encoded.hash().to_hex(),
        "74c3ba3874f2f5ce8c0c674758c65be6b2462797e734e59d91903aea38541303",
        "event hash must not equal an undomained hash of the body"
    );
    assert_eq!(hash_event_body(encoded.body()), encoded.hash());
    verify_event_body(encoded.body(), encoded.hash()).unwrap();
}

#[test]
fn verification_rejects_tampered_event_bodies() {
    let encoded = encode_event(&sample_event_envelope()).unwrap();
    let mut tampered = encoded.body().to_vec();
    tampered.push(0);

    let error = verify_event_body(&tampered, encoded.hash()).unwrap_err();
    let EventHashError::Mismatch { expected, actual } = error;
    assert_eq!(expected, encoded.hash());
    assert_eq!(actual, hash_event_body(&tampered));
    assert_ne!(actual, expected);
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
