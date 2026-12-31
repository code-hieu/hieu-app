use proptest::prelude::*;

use crate::{EventHash, EventVersion, LamportCounter, merge::OptionalLww};

fn version(lamport: u64, hash: [u8; 32]) -> EventVersion {
    EventVersion::new(
        LamportCounter::new(lamport).unwrap(),
        EventHash::from_bytes(hash),
    )
}

#[derive(Debug, Clone)]
struct Entry {
    version: EventVersion,
    value: Option<u8>,
}

fn entry_register(entry: &Entry) -> OptionalLww<u8> {
    match entry.value {
        Some(value) => OptionalLww::set(value, entry.version),
        None => OptionalLww::clear(entry.version),
    }
}

fn table_strategy() -> impl Strategy<Value = Vec<Entry>> {
    prop::collection::vec((1u64..=3, 0u8..=2, prop::option::of(any::<u8>())), 1..=6).prop_map(
        |raw| {
            let mut table = Vec::new();
            for (lamport, hash_byte, value) in raw {
                let version = version(lamport, [hash_byte; 32]);
                if !table.iter().any(|entry: &Entry| entry.version == version) {
                    table.push(Entry { version, value });
                }
            }
            table
        },
    )
}

fn table_and_registers(
    count: std::ops::RangeInclusive<usize>,
) -> impl Strategy<Value = (Vec<Entry>, Vec<OptionalLww<u8>>)> {
    table_strategy().prop_flat_map(move |table| {
        let len = table.len();
        let table_for_registers = table.clone();
        let count = count.clone();
        let registers = prop::collection::vec(0..len, count).prop_map(move |indices| {
            indices
                .into_iter()
                .map(|index| entry_register(&table_for_registers[index]))
                .collect::<Vec<_>>()
        });
        (Just(table), registers)
    })
}

fn version_key(version: EventVersion) -> (u64, [u8; 32]) {
    (version.lamport().get(), *version.hash().as_bytes())
}

fn expected_register(
    table: &[Entry],
    versions: impl IntoIterator<Item = EventVersion>,
) -> OptionalLww<u8> {
    let max_version = versions
        .into_iter()
        .max_by_key(|version| version_key(*version))
        .unwrap();
    let entry = table
        .iter()
        .find(|entry| entry.version == max_version)
        .unwrap();
    entry_register(entry)
}

#[test]
fn optional_lww_exposes_set_and_clear_states() {
    let set = OptionalLww::set("value", version(3, [1; 32]));
    assert_eq!(set.value(), Some(&"value"));
    assert_eq!(set.version(), version(3, [1; 32]));
    assert_eq!(set.into_value(), Some("value"));

    let cleared = OptionalLww::<&str>::clear(version(4, [1; 32]));
    assert_eq!(cleared.value(), None);
    assert_eq!(cleared.version(), version(4, [1; 32]));
    assert_eq!(cleared.into_value(), None);
}

#[test]
fn newer_clear_beats_older_set_in_any_order() {
    let set = OptionalLww::set("value", version(2, [9; 32]));
    let cleared = OptionalLww::<&str>::clear(version(3, [0; 32]));

    let left = set.clone().merge(cleared.clone());
    let right = cleared.merge(set);
    assert_eq!(left, right);
    assert_eq!(left.value(), None);
    assert_eq!(left.version(), version(3, [0; 32]));
}

#[test]
fn newer_set_beats_older_clear_in_any_order() {
    let cleared = OptionalLww::<&str>::clear(version(2, [9; 32]));
    let set = OptionalLww::set("value", version(3, [0; 32]));

    let left = set.clone().merge(cleared.clone());
    let right = cleared.merge(set);
    assert_eq!(left, right);
    assert_eq!(left.value(), Some(&"value"));
    assert_eq!(left.version(), version(3, [0; 32]));
}

#[test]
fn optional_lww_breaks_equal_lamport_ties_by_event_hash() {
    let lower = OptionalLww::set("lower", version(2, [0; 32]));
    let higher = OptionalLww::set("higher", version(2, [1; 32]));

    assert_eq!(lower.merge(higher).value(), Some(&"higher"));
}

#[test]
fn optional_lww_merge_assign_ignores_older_and_duplicate_versions() {
    let current = OptionalLww::set("current", version(5, [2; 32]));
    let mut register = current.clone();

    register.merge_assign(OptionalLww::set("older", version(4, [9; 32])));
    assert_eq!(register, current);

    register.merge_assign(OptionalLww::set("current", version(5, [2; 32])));
    assert_eq!(register, current);
}

proptest! {
    #[test]
    fn optional_lww_merge_is_associative(
        (_table, registers) in table_and_registers(3..=3),
    ) {
        let a = registers[0].clone();
        let b = registers[1].clone();
        let c = registers[2].clone();
        prop_assert_eq!(a.clone().merge(b.clone()).merge(c.clone()), a.merge(b.merge(c)));
    }

    #[test]
    fn optional_lww_merge_is_commutative(
        (_table, registers) in table_and_registers(2..=2),
    ) {
        let a = registers[0].clone();
        let b = registers[1].clone();
        prop_assert_eq!(a.clone().merge(b.clone()), b.merge(a));
    }

    #[test]
    fn optional_lww_merge_is_idempotent(
        (_table, registers) in table_and_registers(1..=1),
    ) {
        let a = &registers[0];
        prop_assert_eq!(a.clone().merge(a.clone()), a.clone());
    }

    #[test]
    fn optional_lww_merge_selects_the_maximum_version_state(
        (table, registers) in table_and_registers(2..=2),
    ) {
        let a = registers[0].clone();
        let b = registers[1].clone();
        let expected = expected_register(&table, [a.version(), b.version()]);
        prop_assert_eq!(a.merge(b), expected);
    }

    #[test]
    fn optional_lww_fold_is_independent_of_order_and_duplicates(
        (table, registers) in table_and_registers(1..=12),
    ) {
        let expected = expected_register(
            &table,
            registers.iter().map(|register| register.version()),
        );
        let forward = registers
            .iter()
            .cloned()
            .reduce(OptionalLww::merge)
            .unwrap();
        let reverse = registers
            .iter()
            .rev()
            .cloned()
            .reduce(OptionalLww::merge)
            .unwrap();
        let duplicated = registers
            .iter()
            .chain(registers.iter())
            .cloned()
            .reduce(OptionalLww::merge)
            .unwrap();
        prop_assert_eq!(&forward, &expected);
        prop_assert_eq!(&reverse, &expected);
        prop_assert_eq!(&duplicated, &expected);
    }

    #[test]
    fn optional_lww_merge_assign_matches_merge(
        (_table, registers) in table_and_registers(2..=2),
    ) {
        let a = registers[0].clone();
        let b = registers[1].clone();
        let expected = a.clone().merge(b.clone());
        let mut assigned = a;
        assigned.merge_assign(b);
        prop_assert_eq!(assigned, expected);
    }
}
