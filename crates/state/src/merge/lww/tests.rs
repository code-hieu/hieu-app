use proptest::prelude::*;

use crate::{EventHash, EventVersion, LamportCounter, merge::Lww};

fn version(lamport: u64, hash: [u8; 32]) -> EventVersion {
    EventVersion::new(
        LamportCounter::new(lamport).unwrap(),
        EventHash::from_bytes(hash),
    )
}

#[derive(Debug, Clone)]
struct Entry {
    version: EventVersion,
    value: u8,
}

fn table_strategy() -> impl Strategy<Value = Vec<Entry>> {
    prop::collection::vec((1u64..=3, 0u8..=2, any::<u8>()), 1..=6).prop_map(|raw| {
        let mut table = Vec::new();
        for (lamport, hash_byte, value) in raw {
            let version = version(lamport, [hash_byte; 32]);
            if !table.iter().any(|entry: &Entry| entry.version == version) {
                table.push(Entry { version, value });
            }
        }
        table
    })
}

fn table_and_registers(
    count: std::ops::RangeInclusive<usize>,
) -> impl Strategy<Value = (Vec<Entry>, Vec<Lww<u8>>)> {
    table_strategy().prop_flat_map(move |table| {
        let len = table.len();
        let table_for_registers = table.clone();
        let count = count.clone();
        let registers = prop::collection::vec(0..len, count).prop_map(move |indices| {
            indices
                .into_iter()
                .map(|index| {
                    let entry = &table_for_registers[index];
                    Lww::new(entry.value, entry.version)
                })
                .collect::<Vec<_>>()
        });
        (Just(table), registers)
    })
}

fn version_key(version: EventVersion) -> (u64, [u8; 32]) {
    (version.lamport().get(), *version.hash().as_bytes())
}

fn expected_register(table: &[Entry], versions: impl IntoIterator<Item = EventVersion>) -> Lww<u8> {
    let max_version = versions
        .into_iter()
        .max_by_key(|version| version_key(*version))
        .unwrap();
    let entry = table
        .iter()
        .find(|entry| entry.version == max_version)
        .unwrap();
    Lww::new(entry.value, entry.version)
}

#[test]
fn lww_exposes_value_and_version() {
    let lww = Lww::new("value".to_owned(), version(3, [1; 32]));

    assert_eq!(lww.value(), "value");
    assert_eq!(lww.version(), version(3, [1; 32]));
    assert_eq!(lww.into_value(), "value");
}

#[test]
fn lww_keeps_the_greater_lamport_value() {
    let lower = Lww::new("lower", version(2, [9; 32]));
    let higher = Lww::new("higher", version(3, [0; 32]));

    assert_eq!(lower.clone().merge(higher.clone()).value(), &"higher");
    assert_eq!(higher.merge(lower).value(), &"higher");
}

#[test]
fn lww_breaks_equal_lamport_ties_by_event_hash() {
    let lower = Lww::new("lower", version(2, [0; 32]));
    let higher = Lww::new("higher", version(2, [1; 32]));

    assert_eq!(lower.clone().merge(higher.clone()).value(), &"higher");
    assert_eq!(higher.merge(lower).value(), &"higher");
}

#[test]
fn lww_merge_assign_ignores_older_and_duplicate_versions() {
    let current = Lww::new("current", version(5, [2; 32]));
    let mut register = current.clone();

    register.merge_assign(Lww::new("older", version(4, [9; 32])));
    assert_eq!(register, current);

    register.merge_assign(Lww::new("duplicate", version(5, [2; 32])));
    assert_eq!(register.value(), &"current");
}

proptest! {
    #[test]
    fn lww_merge_is_associative(
        (_table, registers) in table_and_registers(3..=3),
    ) {
        let a = registers[0].clone();
        let b = registers[1].clone();
        let c = registers[2].clone();
        prop_assert_eq!(a.clone().merge(b.clone()).merge(c.clone()), a.merge(b.merge(c)));
    }

    #[test]
    fn lww_merge_is_commutative(
        (_table, registers) in table_and_registers(2..=2),
    ) {
        let a = registers[0].clone();
        let b = registers[1].clone();
        prop_assert_eq!(a.clone().merge(b.clone()), b.merge(a));
    }

    #[test]
    fn lww_merge_is_idempotent(
        (_table, registers) in table_and_registers(1..=1),
    ) {
        let a = &registers[0];
        prop_assert_eq!(a.clone().merge(a.clone()), a.clone());
    }

    #[test]
    fn lww_merge_selects_the_maximum_version_value(
        (table, registers) in table_and_registers(2..=2),
    ) {
        let a = registers[0].clone();
        let b = registers[1].clone();
        let expected = expected_register(&table, [a.version(), b.version()]);
        prop_assert_eq!(a.merge(b), expected);
    }

    #[test]
    fn lww_fold_is_independent_of_order_and_duplicates(
        (table, registers) in table_and_registers(1..=12),
    ) {
        let expected = expected_register(
            &table,
            registers.iter().map(|register| register.version()),
        );
        let forward = registers
            .iter()
            .cloned()
            .reduce(Lww::merge)
            .unwrap();
        let reverse = registers
            .iter()
            .rev()
            .cloned()
            .reduce(Lww::merge)
            .unwrap();
        let duplicated = registers
            .iter()
            .chain(registers.iter())
            .cloned()
            .reduce(Lww::merge)
            .unwrap();
        prop_assert_eq!(&forward, &expected);
        prop_assert_eq!(&reverse, &expected);
        prop_assert_eq!(&duplicated, &expected);
    }

    #[test]
    fn lww_merge_assign_matches_merge(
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
