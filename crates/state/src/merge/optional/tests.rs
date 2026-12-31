use crate::{EventHash, EventVersion, LamportCounter, merge::OptionalLww};

fn version(lamport: u64, hash: [u8; 32]) -> EventVersion {
    EventVersion::new(
        LamportCounter::new(lamport).unwrap(),
        EventHash::from_bytes(hash),
    )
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
