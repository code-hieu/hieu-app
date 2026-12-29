use crate::{
    ActorSeq, EventEnvelope, EventType, EventValue, LamportCounter, SchemaVersion,
    encode_event_body,
};

#[test]
fn event_bodies_use_the_fixed_six_element_array() {
    let actor = crate::ActorId::from_uuid(uuid::Uuid::from_bytes([
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ]));
    let envelope = EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("document.created").unwrap(),
        actor,
        ActorSeq::new(2).unwrap(),
        LamportCounter::new(3).unwrap(),
        EventValue::Text("hello".to_owned()),
    )
    .unwrap();

    let mut expected = vec![0x86, 0x01, 0x70];
    expected.extend_from_slice(b"document.created");
    expected.push(0x50);
    expected.extend(0..16);
    expected.extend_from_slice(&[0x02, 0x03, 0x65]);
    expected.extend_from_slice(b"hello");

    assert_eq!(encode_event_body(&envelope).unwrap(), expected);
}
