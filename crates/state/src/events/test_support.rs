use proptest::prelude::*;

use super::{EventInteger, EventMap, EventValue};

pub(super) fn text_strategy() -> impl Strategy<Value = String> {
    let character = prop_oneof![
        3 => proptest::char::range('a', 'z'),
        1 => proptest::sample::select(vec!['é', '字', '😀', '\u{0301}', '\0', '\n']),
        1 => any::<char>(),
    ];
    proptest::collection::vec(character, 0..=6)
        .prop_map(|characters| characters.into_iter().collect())
}

pub(super) fn integer_strategy() -> impl Strategy<Value = EventInteger> {
    prop_oneof![
        Just(EventInteger::from_u64(0)),
        Just(EventInteger::from_u64(u64::MAX)),
        Just(EventInteger::from_i64(i64::MIN)),
        Just(EventInteger::from_i64(-1)),
        any::<u64>().prop_map(EventInteger::from_u64),
        any::<i64>().prop_map(EventInteger::from_i64),
    ]
}

pub(super) fn value_strategy() -> BoxedStrategy<EventValue> {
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
