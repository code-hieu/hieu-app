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
