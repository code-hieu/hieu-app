use super::ActorId;

#[test]
fn new_actor_ids_are_random_uuid_v4_values() {
    let first = ActorId::generate();
    let second = ActorId::generate();

    assert_ne!(first, second);
    assert_eq!(first.as_uuid().get_version_num(), 4);
    assert_eq!(first.as_uuid().get_variant(), uuid::Variant::RFC4122);
    assert_eq!(first.to_string().len(), 36);
}

#[test]
fn stored_uuid_round_trips() {
    let uuid = uuid::Uuid::new_v4();
    let actor = ActorId::from_uuid(uuid);

    assert_eq!(actor.as_uuid(), uuid);
}
