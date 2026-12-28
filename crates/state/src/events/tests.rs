use super::{
    ActorSeq, DecodedEvent, EventCodecError, EventDecodeError, EventEnvelope, EventEnvelopeError,
    EventHash, EventHashError, EventInteger, EventKey, EventMap, EventMapError, EventPayload,
    EventStorage, EventType, EventTypeError, EventValue, LamportCounter, MAX_EVENT_TYPE_LEN,
    MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, MemoryEventStorage, MemoryStorageError,
    RemoteInsert, SchemaVersion, StoreMetadata, StoredEvent, TypedDecodeError, decode_event,
    decode_event_value, encode_event, encode_event_body, encode_event_value, hash_event_body,
    verify_event_body,
};
use proptest::prelude::*;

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

fn assert_encoding(value: EventValue, expected: &[u8]) {
    assert_eq!(encode_event_value(&value).unwrap(), expected);
}

#[test]
fn encodes_primitive_values_as_shortest_canonical_cbor() {
    assert_encoding(EventValue::Null, &[0xf6]);
    assert_encoding(EventValue::Bool(false), &[0xf4]);
    assert_encoding(EventValue::Bool(true), &[0xf5]);
    assert_encoding(EventValue::Integer(EventInteger::from_u64(0)), &[0x00]);
    assert_encoding(EventValue::Integer(EventInteger::from_u64(23)), &[0x17]);
    assert_encoding(
        EventValue::Integer(EventInteger::from_u64(24)),
        &[0x18, 0x18],
    );
    assert_encoding(
        EventValue::Integer(EventInteger::from_u64(u64::MAX)),
        &[0x1b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff],
    );
    assert_encoding(EventValue::Integer(EventInteger::from_i64(-1)), &[0x20]);
    assert_encoding(
        EventValue::Integer(EventInteger::from_i64(-256)),
        &[0x38, 0xff],
    );
    assert_encoding(EventValue::Text(String::new()), &[0x60]);
    assert_encoding(EventValue::Text("a".to_owned()), &[0x61, b'a']);
    assert_encoding(EventValue::Bytes(Vec::new()), &[0x40]);
    assert_encoding(EventValue::Bytes(vec![1]), &[0x41, 0x01]);
}

#[test]
fn encodes_arrays_and_maps_in_canonical_order() {
    assert_encoding(
        EventValue::Array(vec![
            EventValue::Integer(EventInteger::from_u64(1)),
            EventValue::Bool(true),
            EventValue::Null,
        ]),
        &[0x83, 0x01, 0xf5, 0xf6],
    );

    let map = EventMap::new([
        (
            "aa".to_owned(),
            EventValue::Integer(EventInteger::from_u64(3)),
        ),
        (
            "z".to_owned(),
            EventValue::Integer(EventInteger::from_u64(2)),
        ),
        (
            "a".to_owned(),
            EventValue::Integer(EventInteger::from_u64(1)),
        ),
    ])
    .unwrap();
    assert_encoding(
        EventValue::Map(map),
        &[
            0xa3, 0x61, b'a', 0x01, 0x61, b'z', 0x02, 0x62, b'a', b'a', 0x03,
        ],
    );
}

#[test]
fn rejects_values_beyond_the_depth_limit() {
    let mut allowed = EventValue::Null;
    for _ in 0..MAX_EVENT_VALUE_DEPTH {
        allowed = EventValue::Array(vec![allowed]);
    }
    assert!(encode_event_value(&allowed).is_ok());

    let too_deep = EventValue::Array(vec![allowed]);
    assert_eq!(
        encode_event_value(&too_deep),
        Err(EventCodecError::DepthLimit {
            limit: MAX_EVENT_VALUE_DEPTH
        })
    );
}

#[test]
fn rejects_encoded_values_beyond_the_size_limit() {
    let oversized = EventValue::Bytes(vec![0; MAX_EVENT_VALUE_BYTES]);
    assert_eq!(
        encode_event_value(&oversized),
        Err(EventCodecError::SizeLimit {
            limit: MAX_EVENT_VALUE_BYTES
        })
    );
}

#[test]
fn decodes_canonical_values_to_the_same_representation() {
    let map = EventMap::new([
        ("text".to_owned(), EventValue::Text("café 😀".to_owned())),
        (
            "negative".to_owned(),
            EventValue::Integer(EventInteger::from_i64(i64::MIN)),
        ),
        (
            "unsigned".to_owned(),
            EventValue::Integer(EventInteger::from_u64(u64::MAX)),
        ),
    ])
    .unwrap();
    let value = EventValue::Array(vec![
        EventValue::Null,
        EventValue::Bool(true),
        EventValue::Bytes(vec![0, 1, 255]),
        EventValue::Map(map),
    ]);

    let bytes = encode_event_value(&value).unwrap();
    let decoded = decode_event_value(&bytes).unwrap();
    assert_eq!(decoded, value);
    assert_eq!(encode_event_value(&decoded).unwrap(), bytes);
}

#[test]
fn rejects_trailing_and_invalid_cbor() {
    assert_eq!(
        decode_event_value(&[0xf6, 0x00]),
        Err(EventCodecError::TrailingBytes)
    );
    assert!(matches!(
        decode_event_value(&[0xff]),
        Err(EventCodecError::InvalidCbor(_))
    ));
}

#[test]
fn rejects_noncanonical_and_disallowed_cbor() {
    for bytes in [
        vec![0x18, 0x01],                               // overlong integer 1
        vec![0x9f, 0x01, 0xff],                         // indefinite array
        vec![0xa2, 0x61, b'b', 0x01, 0x61, b'a', 0x02], // unordered map
    ] {
        assert_eq!(
            decode_event_value(&bytes),
            Err(EventCodecError::NonCanonical),
            "bytes: {bytes:?}"
        );
    }

    assert_eq!(
        decode_event_value(&[0xf9, 0x3c, 0x00]),
        Err(EventCodecError::DisallowedValue("float"))
    );
    assert_eq!(
        decode_event_value(&[0xc0, 0x01]),
        Err(EventCodecError::DisallowedValue("tag"))
    );
    assert_eq!(
        decode_event_value(&[0xa2, 0x61, b'a', 0x01, 0x61, b'a', 0x02]),
        Err(EventCodecError::DuplicateMapKey)
    );
    assert_eq!(
        decode_event_value(&[0xa1, 0x01, 0x02]),
        Err(EventCodecError::NonTextMapKey)
    );
    assert_eq!(
        decode_event_value(&[0x3b, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]),
        Err(EventCodecError::IntegerRange)
    );
}

#[test]
fn decoder_enforces_depth_and_size_limits() {
    let mut too_deep = vec![0x81; MAX_EVENT_VALUE_DEPTH + 1];
    too_deep.push(0xf6);
    assert_eq!(
        decode_event_value(&too_deep),
        Err(EventCodecError::DepthLimit {
            limit: MAX_EVENT_VALUE_DEPTH
        })
    );

    let mut extremely_deep = vec![0x81; 100];
    extremely_deep.push(0xf6);
    assert_eq!(
        decode_event_value(&extremely_deep),
        Err(EventCodecError::DepthLimit {
            limit: MAX_EVENT_VALUE_DEPTH
        })
    );

    assert_eq!(
        decode_event_value(&vec![0; MAX_EVENT_VALUE_BYTES + 1]),
        Err(EventCodecError::SizeLimit {
            limit: MAX_EVENT_VALUE_BYTES
        })
    );
}

fn text_strategy() -> impl Strategy<Value = String> {
    let character = prop_oneof![
        3 => proptest::char::range('a', 'z'),
        1 => proptest::sample::select(vec!['é', '字', '😀', '\u{0301}', '\0', '\n']),
        1 => any::<char>(),
    ];
    proptest::collection::vec(character, 0..=6)
        .prop_map(|characters| characters.into_iter().collect())
}

fn integer_strategy() -> impl Strategy<Value = EventInteger> {
    prop_oneof![
        Just(EventInteger::from_u64(0)),
        Just(EventInteger::from_u64(u64::MAX)),
        Just(EventInteger::from_i64(i64::MIN)),
        Just(EventInteger::from_i64(-1)),
        any::<u64>().prop_map(EventInteger::from_u64),
        any::<i64>().prop_map(EventInteger::from_i64),
    ]
}

fn value_strategy() -> BoxedStrategy<EventValue> {
    let leaf = prop_oneof![
        Just(EventValue::Null),
        any::<bool>().prop_map(EventValue::Bool),
        integer_strategy().prop_map(EventValue::Integer),
        text_strategy().prop_map(EventValue::Text),
        proptest::collection::vec(any::<u8>(), 0..=8).prop_map(EventValue::Bytes),
    ];
    leaf.prop_recursive(3, 32, 4, |inner| {
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..=4).prop_map(EventValue::Array),
            proptest::collection::btree_map(text_strategy(), inner, 0..=4)
                .prop_map(|entries| { EventValue::Map(EventMap::new(entries).unwrap()) }),
        ]
    })
    .boxed()
}

proptest! {
    #[test]
    fn generated_values_round_trip_canonically(value in value_strategy()) {
        let bytes = encode_event_value(&value).unwrap();
        let decoded = decode_event_value(&bytes).unwrap();
        prop_assert_eq!(&decoded, &value);
        prop_assert_eq!(encode_event_value(&decoded).unwrap(), bytes);
    }
}

#[test]
fn integer_boundaries_use_the_shortest_encoding() {
    let unsigned = [
        (0, 1),
        (23, 1),
        (24, 2),
        (255, 2),
        (256, 3),
        (65_535, 3),
        (65_536, 5),
        (u32::MAX as u64, 5),
        (u32::MAX as u64 + 1, 9),
        (u64::MAX, 9),
    ];
    for (value, length) in unsigned {
        let integer = EventValue::Integer(EventInteger::from_u64(value));
        let bytes = encode_event_value(&integer).unwrap();
        assert_eq!(bytes.len(), length, "unsigned {value}");
        assert_eq!(decode_event_value(&bytes).unwrap(), integer);
    }

    let negative = [
        (-1, 1),
        (-24, 1),
        (-25, 2),
        (-256, 2),
        (-257, 3),
        (-65_536, 3),
        (-65_537, 5),
        (i64::MIN, 9),
    ];
    for (value, length) in negative {
        let integer = EventValue::Integer(EventInteger::from_i64(value));
        let bytes = encode_event_value(&integer).unwrap();
        assert_eq!(bytes.len(), length, "negative {value}");
        assert_eq!(decode_event_value(&bytes).unwrap(), integer);
    }
}

#[test]
fn unicode_and_binary_values_round_trip_unchanged() {
    for text in ["", "café", "e\u{0301}", "字 😀", "line\n\0end"] {
        let value = EventValue::Text(text.to_owned());
        let bytes = encode_event_value(&value).unwrap();
        assert_eq!(decode_event_value(&bytes).unwrap(), value);
    }

    let bytes: Vec<u8> = (0..=255).collect();
    let value = EventValue::Bytes(bytes);
    let encoded = encode_event_value(&value).unwrap();
    assert_eq!(decode_event_value(&encoded).unwrap(), value);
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

#[derive(Debug, PartialEq, Eq)]
struct TestTextPayload(String);

impl super::EventPayload for TestTextPayload {
    fn descriptor() -> super::EventDescriptor {
        super::EventDescriptor::new(
            EventType::new("test.text").unwrap(),
            SchemaVersion::new(1).unwrap(),
        )
    }

    fn to_value(&self) -> EventValue {
        EventValue::Text(self.0.clone())
    }

    fn from_value(value: EventValue) -> Result<Self, super::PayloadError> {
        match value {
            EventValue::Text(text) => Ok(Self(text)),
            _ => Err(super::PayloadError::new("expected text")),
        }
    }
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
fn event_bodies_use_the_fixed_six_element_array() {
    let actor = crate::ActorId::from_uuid(uuid::Uuid::from_bytes([
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ]));
    let envelope = EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("document.created").unwrap(),
        actor,
        ActorSeq::new(2).unwrap(),
        LamportCounter::new(3),
        EventValue::Text("hello".to_owned()),
    )
    .unwrap();

    let mut expected = vec![0x86, 0x01, 0x70];
    expected.extend_from_slice(b"document.created");
    expected.push(0x50);
    expected.extend(0..16);
    expected.extend_from_slice(&[0x02, 0x03, 0x65]);
    expected.extend_from_slice(b"hello");

    assert_eq!(encode_event_body(&envelope).unwrap(), expected);
}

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

fn raw_event_fields() -> Vec<EventValue> {
    vec![
        EventValue::Integer(EventInteger::from_u64(1)),
        EventValue::Text("document.created".to_owned()),
        EventValue::Bytes(vec![0; 16]),
        EventValue::Integer(EventInteger::from_u64(1)),
        EventValue::Integer(EventInteger::from_u64(1)),
        EventValue::Null,
    ]
}

fn encode_raw_event(fields: Vec<EventValue>) -> Vec<u8> {
    encode_event_value(&EventValue::Array(fields)).unwrap()
}

#[test]
fn decoded_events_round_trip_without_losing_fields_or_hashes() {
    let envelope = sample_event_envelope();
    let encoded = encode_event(&envelope).unwrap();
    let decoded = decode_event(encoded.body()).unwrap();

    assert_eq!(decoded.envelope(), &envelope);
    assert_eq!(decoded.hash(), encoded.hash());
}

#[test]
fn decoding_rejects_invalid_envelope_shapes_and_fields() {
    let not_array = encode_event_value(&EventValue::Null).unwrap();
    assert_eq!(decode_event(&not_array), Err(EventDecodeError::NotArray));

    let mut short = raw_event_fields();
    short.pop();
    assert_eq!(
        decode_event(&encode_raw_event(short)),
        Err(EventDecodeError::Length { actual: 5 })
    );

    let cases: Vec<(usize, EventValue, EventDecodeError)> = vec![
        (
            0,
            EventValue::Null,
            EventDecodeError::InvalidField("schema_version"),
        ),
        (
            0,
            EventValue::Integer(EventInteger::from_u64(0)),
            EventDecodeError::InvalidSchemaVersion,
        ),
        (
            1,
            EventValue::Bool(true),
            EventDecodeError::InvalidField("event_type"),
        ),
        (
            2,
            EventValue::Bytes(vec![0; 15]),
            EventDecodeError::InvalidActorId,
        ),
        (
            3,
            EventValue::Integer(EventInteger::from_u64(0)),
            EventDecodeError::InvalidSequence,
        ),
        (
            4,
            EventValue::Integer(EventInteger::from_u64(0)),
            EventDecodeError::InvalidLamport,
        ),
    ];
    for (index, replacement, expected) in cases {
        let mut fields = raw_event_fields();
        fields[index] = replacement;
        assert_eq!(decode_event(&encode_raw_event(fields)), Err(expected));
    }

    let mut fields = raw_event_fields();
    fields[1] = EventValue::Text("Bad.Type".to_owned());
    assert_eq!(
        decode_event(&encode_raw_event(fields)),
        Err(EventDecodeError::InvalidEventType(
            EventTypeError::InvalidSegment
        ))
    );
}

#[test]
fn typed_payload_decoding_preserves_unknown_events_and_versions() {
    let payload = TestTextPayload("hello".to_owned());
    let actor = crate::ActorId::generate();
    let registered =
        EventEnvelope::from_payload(&payload, actor, ActorSeq::first(), LamportCounter::new(1))
            .unwrap();
    let encoded = encode_event(&registered).unwrap();
    let decoded = decode_event(encoded.body()).unwrap();
    assert_eq!(
        decoded.decode_payload::<TestTextPayload>().unwrap(),
        payload
    );

    let future = EventEnvelope::new(
        SchemaVersion::new(99).unwrap(),
        EventType::new("future.event").unwrap(),
        actor,
        ActorSeq::first(),
        LamportCounter::new(1),
        EventValue::Null,
    )
    .unwrap();
    let decoded = decode_event(encode_event(&future).unwrap().body()).unwrap();
    assert_eq!(decoded.envelope().event_type().as_str(), "future.event");
    assert_eq!(decoded.envelope().schema_version().get(), 99);
    assert_eq!(decoded.envelope().payload(), &EventValue::Null);
    assert!(matches!(
        decoded.decode_payload::<TestTextPayload>(),
        Err(TypedDecodeError::WrongEventType { .. })
    ));

    let newer_schema = EventEnvelope::new(
        SchemaVersion::new(2).unwrap(),
        EventType::new("test.text").unwrap(),
        actor,
        ActorSeq::first(),
        LamportCounter::new(1),
        EventValue::Text("hello".to_owned()),
    )
    .unwrap();
    let decoded = decode_event(encode_event(&newer_schema).unwrap().body()).unwrap();
    assert!(matches!(
        decoded.decode_payload::<TestTextPayload>(),
        Err(TypedDecodeError::UnsupportedSchemaVersion { .. })
    ));

    let invalid_payload = EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("test.text").unwrap(),
        actor,
        ActorSeq::first(),
        LamportCounter::new(1),
        EventValue::Null,
    )
    .unwrap();
    let decoded = decode_event(encode_event(&invalid_payload).unwrap().body()).unwrap();
    assert!(matches!(
        decoded.decode_payload::<TestTextPayload>(),
        Err(TypedDecodeError::InvalidPayload(_))
    ));
}

fn event_type_strategy() -> impl Strategy<Value = EventType> {
    proptest::sample::select(vec![
        "document.created",
        "test.text",
        "future.event",
        "a.b_c.d2",
    ])
    .prop_map(|value| EventType::new(value).unwrap())
}

fn envelope_strategy() -> impl Strategy<Value = EventEnvelope> {
    (
        1u16..u16::MAX,
        event_type_strategy(),
        any::<[u8; 16]>(),
        1u64..u64::MAX,
        1u64..u64::MAX,
        value_strategy(),
    )
        .prop_map(|(schema, event_type, actor, seq, lamport, payload)| {
            EventEnvelope::new(
                SchemaVersion::new(schema).unwrap(),
                event_type,
                crate::ActorId::from_uuid(uuid::Uuid::from_bytes(actor)),
                ActorSeq::new(seq).unwrap(),
                LamportCounter::new(lamport),
                payload,
            )
            .unwrap()
        })
}

proptest! {
    #[test]
    fn generated_envelopes_round_trip_stably(envelope in envelope_strategy()) {
        let encoded = encode_event(&envelope).unwrap();
        let decoded = decode_event(encoded.body()).unwrap();
        prop_assert_eq!(decoded.envelope(), &envelope);
        prop_assert_eq!(decoded.hash(), encoded.hash());

        let reencoded = encode_event(decoded.envelope()).unwrap();
        prop_assert_eq!(reencoded.body(), encoded.body());
        prop_assert_eq!(reencoded.hash(), encoded.hash());
        verify_event_body(encoded.body(), encoded.hash()).unwrap();
    }

    #[test]
    fn changing_any_envelope_field_changes_the_hash(
        envelope in envelope_strategy(),
        alt_actor in any::<[u8; 16]>(),
        alt_type in event_type_strategy(),
        alt_payload in value_strategy(),
    ) {
        prop_assume!(envelope.actor_id().as_uuid().as_bytes() != &alt_actor);
        prop_assume!(envelope.event_type() != &alt_type);
        prop_assume!(envelope.payload() != &alt_payload);

        let base = encode_event(&envelope).unwrap().hash();
        let alt_actor = crate::ActorId::from_uuid(uuid::Uuid::from_bytes(alt_actor));
        let schema = SchemaVersion::new(envelope.schema_version().get() + 1).unwrap();
        let seq = envelope.seq().next().unwrap();
        let lamport = LamportCounter::new(envelope.lamport().get() + 1);
        let variants = [
            EventEnvelope::new(
                schema, envelope.event_type().clone(), envelope.actor_id(),
                envelope.seq(), envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), alt_type, envelope.actor_id(),
                envelope.seq(), envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), alt_actor,
                envelope.seq(), envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), envelope.actor_id(),
                seq, envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), envelope.actor_id(),
                envelope.seq(), lamport, envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), envelope.actor_id(),
                envelope.seq(), envelope.lamport(), alt_payload,
            ).unwrap(),
        ];
        for variant in variants {
            prop_assert_ne!(encode_event(&variant).unwrap().hash(), base);
        }
    }

    #[test]
    fn truncated_and_mutated_bodies_never_verify(envelope in envelope_strategy()) {
        let encoded = encode_event(&envelope).unwrap();
        for length in 0..encoded.body().len() {
            prop_assert!(decode_event(&encoded.body()[..length]).is_err());
        }
        for index in 0..encoded.body().len() {
            let mut mutated = encoded.body().to_vec();
            mutated[index] ^= 1;
            prop_assert!(verify_event_body(&mutated, encoded.hash()).is_err());
            if let Ok(decoded) = decode_event(&mutated) {
                prop_assert_ne!(decoded.hash(), encoded.hash());
            }
        }
    }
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

#[test]
fn memory_metadata_initializes_once_and_replaces_with_expected_value() {
    let mut storage = MemoryEventStorage::new();
    assert_eq!(storage.metadata().unwrap(), None);

    let actor = crate::ActorId::generate();
    let initial = StoreMetadata::new(actor);
    assert_eq!(storage.initialize_metadata(initial).unwrap(), initial);

    let other = StoreMetadata::new(crate::ActorId::generate());
    assert_eq!(storage.initialize_metadata(other).unwrap(), initial);
    assert_eq!(
        storage.replace_metadata(other, other),
        Err(MemoryStorageError::MetadataMismatch)
    );

    let seq = ActorSeq::first();
    let lamport = LamportCounter::new(4);
    let updated = initial.after_local_event(seq, lamport);
    storage.replace_metadata(initial, updated).unwrap();
    assert_eq!(storage.metadata().unwrap(), Some(updated));
}

#[test]
fn memory_local_append_is_atomic_on_metadata_and_key_checks() {
    let mut storage = MemoryEventStorage::new();
    let actor = crate::ActorId::generate();
    let metadata = StoreMetadata::new(actor);
    storage.initialize_metadata(metadata).unwrap();
    let event = stored_event_for(actor, 1, 1, "first");
    let seq = ActorSeq::new(1).unwrap();
    let updated = metadata.after_local_event(seq, LamportCounter::new(1));

    assert_eq!(
        storage.append_local(
            metadata.after_local_event(seq, LamportCounter::new(0)),
            event.clone(),
            updated
        ),
        Err(MemoryStorageError::MetadataMismatch)
    );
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
    assert_eq!(
        storage.append_local(updated, conflicting, updated),
        Err(MemoryStorageError::DuplicateKey)
    );
    assert_eq!(storage.metadata().unwrap(), Some(updated));
    assert_eq!(storage.event(event.key()).unwrap(), Some(event));
}

#[test]
fn memory_remote_insert_handles_duplicate_conflict_and_duplicate_hash() {
    let mut storage = MemoryEventStorage::new();
    let local_actor = crate::ActorId::generate();
    let metadata = StoreMetadata::new(local_actor);
    storage.initialize_metadata(metadata).unwrap();

    let remote_actor = crate::ActorId::generate();
    let remote = stored_event_for(remote_actor, 2, 5, "remote");
    let updated = metadata.with_lamport(LamportCounter::new(5));
    assert_eq!(
        storage.insert_remote(remote.clone(), updated).unwrap(),
        RemoteInsert::Inserted
    );
    assert_eq!(storage.metadata().unwrap(), Some(updated));

    let duplicate_update = metadata.with_lamport(LamportCounter::new(99));
    assert_eq!(
        storage
            .insert_remote(remote.clone(), duplicate_update)
            .unwrap(),
        RemoteInsert::AlreadyPresent
    );
    assert_eq!(storage.metadata().unwrap(), Some(updated));

    let conflict = stored_event_for(remote_actor, 2, 6, "conflict");
    assert_eq!(
        storage.insert_remote(conflict, duplicate_update).unwrap(),
        RemoteInsert::Conflict
    );
    assert_eq!(storage.metadata().unwrap(), Some(updated));
    assert_eq!(storage.event(remote.key()).unwrap(), Some(remote.clone()));

    let same_hash_other_key = StoredEvent::new(
        stored_event_for(crate::ActorId::generate(), 1, 1, "other")
            .envelope()
            .clone(),
        remote.body().to_vec(),
        remote.hash(),
    );
    assert_eq!(
        storage.insert_remote(same_hash_other_key, updated),
        Err(MemoryStorageError::DuplicateHash)
    );
}

#[test]
fn memory_actor_streams_are_ordered_filtered_and_limited() {
    let mut storage = MemoryEventStorage::new();
    let local_actor = crate::ActorId::generate();
    let metadata = StoreMetadata::new(local_actor);
    storage.initialize_metadata(metadata).unwrap();

    let remote_actor = crate::ActorId::generate();
    for seq in [3, 1, 2] {
        let event = stored_event_for(remote_actor, seq, 1, &format!("event-{seq}"));
        assert_eq!(
            storage.insert_remote(event, metadata).unwrap(),
            RemoteInsert::Inserted
        );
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
