use super::{EventInteger, EventMap, EventMapError, EventValue};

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

use super::{
    EventCodecError, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, decode_event_value,
    encode_event_value,
};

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
