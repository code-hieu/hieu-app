use crate::{EventHash, EventVersion, LamportCounter};

fn version(lamport: u64, hash: [u8; 32]) -> EventVersion {
    EventVersion::new(
        LamportCounter::new(lamport).unwrap(),
        EventHash::from_bytes(hash),
    )
}

#[test]
fn event_version_exposes_its_components() {
    let lamport = LamportCounter::new(7).unwrap();
    let hash = EventHash::from_bytes([3; 32]);
    let version = EventVersion::new(lamport, hash);

    assert_eq!(version.lamport(), lamport);
    assert_eq!(version.hash(), hash);
}

#[test]
fn event_versions_order_by_lamport_then_unsigned_hash_bytes() {
    let low_hash = version(2, [0; 32]);
    let high_hash = version(2, [1; 32]);
    let higher_lamport = version(3, [0; 32]);

    assert!(low_hash < high_hash);
    assert!(high_hash < higher_lamport);
    assert!(low_hash < higher_lamport);
    assert_eq!(low_hash, version(2, [0; 32]));
}
