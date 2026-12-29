use super::{ActorSeq, LamportCounter};

#[test]
fn actor_sequences_start_at_one_and_increment_without_wrapping() {
    assert_eq!(ActorSeq::new(0), None);
    assert_eq!(ActorSeq::first().get(), 1);
    assert_eq!(ActorSeq::new(2).unwrap().get(), 2);
    let mut seq = ActorSeq::first();
    for expected in 2..=4 {
        seq = seq.next().unwrap();
        assert_eq!(seq.get(), expected);
    }
    assert_eq!(ActorSeq::new(i64::MAX as u64 + 1), None);
    assert_eq!(ActorSeq::new(i64::MAX as u64).unwrap().next(), None);
}

#[test]
fn lamport_clock_ticks_and_observes_without_decreasing() {
    let mut clock = LamportCounter::zero();
    assert_eq!(clock.get(), 0);
    assert_eq!(clock.tick().unwrap().get(), 1);
    assert_eq!(clock.tick().unwrap().get(), 2);

    clock.observe(LamportCounter::new(7).unwrap());
    assert_eq!(clock.get(), 7);
    clock.observe(LamportCounter::new(3).unwrap());
    assert_eq!(clock.get(), 7);
    assert_eq!(clock.tick().unwrap().get(), 8);

    assert_eq!(LamportCounter::new(i64::MAX as u64 + 1), None);
    let mut maximum = LamportCounter::new(i64::MAX as u64).unwrap();
    assert_eq!(maximum.tick(), None);
    assert_eq!(maximum.get(), i64::MAX as u64);

    let mut penultimate = LamportCounter::new(i64::MAX as u64 - 1).unwrap();
    assert_eq!(penultimate.tick(), Some(maximum));
    assert_eq!(penultimate.tick(), None);
}
