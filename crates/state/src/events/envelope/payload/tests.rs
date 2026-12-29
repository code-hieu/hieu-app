use crate::events::tests::TestTextPayload;
use crate::{ActorSeq, EventEnvelope, EventKey, EventPayload, EventValue, LamportCounter};

#[test]
fn typed_payloads_round_trip_and_construct_envelopes() {
    let payload = TestTextPayload("hello".to_owned());
    let actor = crate::ActorId::generate();
    let seq = ActorSeq::first();
    let lamport = LamportCounter::new(4).unwrap();
    let envelope = EventEnvelope::from_payload(&payload, actor, seq, lamport).unwrap();

    assert_eq!(
        envelope.event_type().as_str(),
        TestTextPayload::descriptor().event_type().as_str()
    );
    assert_eq!(
        envelope.schema_version(),
        TestTextPayload::descriptor().schema_version()
    );
    assert_eq!(envelope.payload(), &EventValue::Text("hello".to_owned()));
    assert_eq!(envelope.event_key(), EventKey::new(actor, seq));

    let value = payload.to_value();
    assert_eq!(TestTextPayload::from_value(value).unwrap(), payload);
    assert_eq!(
        TestTextPayload::from_value(EventValue::Null)
            .unwrap_err()
            .reason(),
        "expected text"
    );
}
