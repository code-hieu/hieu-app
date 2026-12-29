use crate::events::tests::TestTextPayload;
use crate::{
    ActorSeq, EventDecodeError, EventEnvelope, EventInteger, EventType, EventTypeError, EventValue,
    LamportCounter, SchemaVersion, TypedDecodeError, decode_event, encode_event,
    encode_event_value,
};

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
    let registered = EventEnvelope::from_payload(
        &payload,
        actor,
        ActorSeq::first(),
        LamportCounter::new(1).unwrap(),
    )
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
        LamportCounter::new(1).unwrap(),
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
        LamportCounter::new(1).unwrap(),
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
        LamportCounter::new(1).unwrap(),
        EventValue::Null,
    )
    .unwrap();
    let decoded = decode_event(encode_event(&invalid_payload).unwrap().body()).unwrap();
    assert!(matches!(
        decoded.decode_payload::<TestTextPayload>(),
        Err(TypedDecodeError::InvalidPayload(_))
    ));
}
