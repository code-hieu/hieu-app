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
    assert_eq!(ActorSeq::new(u64::MAX).unwrap().next(), None);
}

#[test]
fn lamport_clock_ticks_and_observes_without_decreasing() {
    let mut clock = LamportCounter::zero();
    assert_eq!(clock.get(), 0);
    assert_eq!(clock.tick().unwrap().get(), 1);
    assert_eq!(clock.tick().unwrap().get(), 2);

    clock.observe(LamportCounter::new(7));
    assert_eq!(clock.get(), 7);
    clock.observe(LamportCounter::new(3));
    assert_eq!(clock.get(), 7);
    assert_eq!(clock.tick().unwrap().get(), 8);

    let mut maximum = LamportCounter::new(u64::MAX);
    assert_eq!(maximum.tick(), None);
    assert_eq!(maximum.get(), u64::MAX);
}
