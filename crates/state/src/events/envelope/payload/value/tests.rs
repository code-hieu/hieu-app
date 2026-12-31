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
    assert_eq!(EventInteger::from_u64(42).as_i64(), Some(42));
    assert_eq!(
        EventInteger::from_u64(i64::MAX as u64).as_i64(),
        Some(i64::MAX)
    );
    assert_eq!(EventInteger::from_u64(i64::MAX as u64 + 1).as_i64(), None);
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

    let empty = EventMap::new([]).unwrap();
    assert_eq!(empty.len(), 0);
    assert!(empty.is_empty());
}

#[test]
fn event_value_into_array_checks_variant_and_length() {
    let array = EventValue::Array(vec![text("a"), EventValue::Bool(true)]);
    let [first, second] = array.into_array::<2>("field").unwrap();
    assert_eq!(first, text("a"));
    assert_eq!(second, EventValue::Bool(true));

    assert_eq!(
        text("not array")
            .into_array::<1>("field")
            .unwrap_err()
            .reason(),
        "field must be an array"
    );
    assert_eq!(
        EventValue::Array(vec![text("a")])
            .into_array::<2>("field")
            .unwrap_err()
            .reason(),
        "field must have 2 elements, got 1"
    );
}

#[test]
fn event_value_into_text_and_bytes_check_variants() {
    assert_eq!(text("hello").into_text("field").unwrap(), "hello");
    assert_eq!(
        EventValue::Null.into_text("field").unwrap_err().reason(),
        "field must be text"
    );
    assert_eq!(
        EventValue::Bytes(vec![1, 2]).into_bytes("field").unwrap(),
        vec![1, 2]
    );
    assert_eq!(
        text("bytes").into_bytes("field").unwrap_err().reason(),
        "field must be bytes"
    );
}

#[test]
fn event_value_into_byte_array_checks_bytes_and_length() {
    assert_eq!(
        EventValue::Bytes(vec![3; 4])
            .into_byte_array::<4>("field")
            .unwrap(),
        [3; 4]
    );
    assert_eq!(
        EventValue::Bytes(vec![3; 3])
            .into_byte_array::<4>("field")
            .unwrap_err()
            .reason(),
        "field must be 4 bytes, got 3"
    );
    assert_eq!(
        text("bytes")
            .into_byte_array::<4>("field")
            .unwrap_err()
            .reason(),
        "field must be bytes"
    );
}

#[test]
fn event_value_into_integers_checks_types_and_ranges() {
    assert_eq!(
        EventValue::Integer(EventInteger::from_u64(7))
            .into_integer("field")
            .unwrap(),
        EventInteger::from_u64(7)
    );
    assert_eq!(
        text("7").into_integer("field").unwrap_err().reason(),
        "field must be an integer"
    );
    assert_eq!(
        EventValue::Integer(EventInteger::from_u64(7))
            .into_u64("field")
            .unwrap(),
        7
    );
    assert_eq!(
        EventValue::Integer(EventInteger::from_i64(-1))
            .into_u64("field")
            .unwrap_err()
            .reason(),
        "field must be unsigned"
    );
    assert_eq!(
        EventValue::Integer(EventInteger::from_i64(-7))
            .into_i64("field")
            .unwrap(),
        -7
    );
    assert_eq!(
        EventValue::Integer(EventInteger::from_u64(i64::MAX as u64))
            .into_i64("field")
            .unwrap(),
        i64::MAX
    );
    assert_eq!(
        EventValue::Integer(EventInteger::from_u64(i64::MAX as u64 + 1))
            .into_i64("field")
            .unwrap_err()
            .reason(),
        "field must fit in a signed 64-bit integer"
    );
}

#[test]
fn event_value_into_bool_and_map_check_variants() {
    assert!(EventValue::Bool(true).into_bool("field").unwrap());
    assert_eq!(
        text("true").into_bool("field").unwrap_err().reason(),
        "field must be a boolean"
    );
    let map = EventMap::new([("key".to_owned(), EventValue::Null)]).unwrap();
    assert_eq!(EventValue::Map(map.clone()).into_map("field").unwrap(), map);
    assert_eq!(
        text("map").into_map("field").unwrap_err().reason(),
        "field must be a map"
    );
}
