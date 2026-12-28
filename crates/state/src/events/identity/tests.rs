use crate::{ActorSeq, EventKey};

#[test]
fn event_keys_combine_actor_and_sequence() {
    let actor = crate::ActorId::generate();
    let seq = ActorSeq::new(7).unwrap();
    let key = EventKey::new(actor, seq);

    assert_eq!(key.actor(), actor);
    assert_eq!(key.seq(), seq);
    assert_eq!(key.to_string(), format!("{actor}:7"));
    assert_eq!(key, EventKey::new(actor, seq));
}
