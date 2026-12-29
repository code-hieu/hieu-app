use proptest::prelude::*;

use super::{
    EventCodecError, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, decode_event_value,
    encode_event_value,
};
use crate::events::tests::value_strategy;
use crate::{EventInteger, EventMap, EventValue};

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
fn accepts_encoded_values_at_the_size_limit_and_above_mutated_constants() {
    // 2 MiB is well within the 16 MiB limit but exceeds both `* -> +` mutants
    // of MAX_EVENT_VALUE_BYTES (~17 KiB and ~1 MiB).
    let payload = EventValue::Bytes(vec![0; 2 * 1024 * 1024]);
    let bytes = encode_event_value(&payload).unwrap();
    assert_eq!(decode_event_value(&bytes).unwrap(), payload);

    let exact = EventValue::Bytes(vec![0; MAX_EVENT_VALUE_BYTES - 5]);
    let exact_bytes = encode_event_value(&exact).unwrap();
    assert_eq!(exact_bytes.len(), MAX_EVENT_VALUE_BYTES);
    assert_eq!(decode_event_value(&exact_bytes).unwrap(), exact);
}

#[test]
fn validates_nested_map_depth_on_encode() {
    let mut allowed = EventValue::Null;
    for _ in 0..MAX_EVENT_VALUE_DEPTH {
        allowed = EventValue::Map(EventMap::new([("k".to_owned(), allowed)]).unwrap());
    }
    assert!(encode_event_value(&allowed).is_ok());

    let too_deep = EventValue::Map(EventMap::new([("k".to_owned(), allowed)]).unwrap());
    assert_eq!(
        encode_event_value(&too_deep),
        Err(EventCodecError::DepthLimit {
            limit: MAX_EVENT_VALUE_DEPTH
        })
    );
}

#[test]
fn decoder_accepts_depth_between_cbor_recursion_limit_and_value_limit() {
    for depth in [25, MAX_EVENT_VALUE_DEPTH] {
        let mut value = EventValue::Null;
        for _ in 0..depth {
            value = EventValue::Array(vec![value]);
        }
        let bytes = encode_event_value(&value).unwrap();
        assert_eq!(decode_event_value(&bytes).unwrap(), value, "depth {depth}");
    }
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
