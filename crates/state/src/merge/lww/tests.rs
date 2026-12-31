use crate::{EventHash, EventVersion, LamportCounter, merge::Lww};

fn version(lamport: u64, hash: [u8; 32]) -> EventVersion {
    EventVersion::new(
        LamportCounter::new(lamport).unwrap(),
        EventHash::from_bytes(hash),
    )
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
