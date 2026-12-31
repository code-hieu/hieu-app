use crate::{EventHash, LogPosition, LoggedEvent, StoredEvent};

#[test]
fn log_positions_start_at_zero_and_increment_without_wrapping() {
    let zero = LogPosition::zero();
    let first = zero.next().unwrap();

    assert_eq!(zero.get(), 0);
    assert_eq!(first, LogPosition::first());
    assert_eq!(first.get(), 1);
    assert_eq!(first.next().unwrap().get(), 2);
    assert!(zero < first);

    let max = LogPosition::new(i64::MAX as u64).unwrap();
    assert_eq!(max.get(), i64::MAX as u64);
    assert_eq!(max.next(), None);
    assert_eq!(LogPosition::new(i64::MAX as u64 + 1), None);
    assert_eq!(LogPosition::new(u64::MAX), None);
    assert_eq!(LogPosition::new(0), Some(zero));
}

#[test]
fn logged_event_exposes_position_and_wraps_stored_event() {
    let event = StoredEvent::new(
        crate::EventEnvelope::new(
            crate::SchemaVersion::new(1).unwrap(),
            crate::EventType::new("test.event").unwrap(),
            crate::ActorId::generate(),
            crate::ActorSeq::first(),
            crate::LamportCounter::new(1).unwrap(),
            crate::EventValue::Null,
        )
        .unwrap(),
        vec![1, 2, 3],
        EventHash::from_bytes([7; 32]),
    );
    let position = LogPosition::new(4).unwrap();
    let logged = LoggedEvent::new(position, event.clone());

    assert_eq!(logged.position(), position);
    assert_eq!(logged.event(), &event);
    assert_eq!(logged.into_event(), event);
}
