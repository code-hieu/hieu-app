use proptest::prelude::*;

use crate::events::tests::value_strategy;
use crate::{
    ActorSeq, EventEnvelope, EventType, LamportCounter, SchemaVersion, decode_event, encode_event,
    verify_event_body,
};

fn event_type_strategy() -> impl Strategy<Value = EventType> {
    proptest::sample::select(vec![
        "document.created",
        "test.text",
        "future.event",
        "a.b_c.d2",
    ])
    .prop_map(|value| EventType::new(value).unwrap())
}

fn envelope_strategy() -> impl Strategy<Value = EventEnvelope> {
    (
        1u16..u16::MAX,
        event_type_strategy(),
        any::<[u8; 16]>(),
        1u64..=(i64::MAX as u64),
        1u64..=(i64::MAX as u64),
        value_strategy(),
    )
        .prop_map(|(schema, event_type, actor, seq, lamport, payload)| {
            EventEnvelope::new(
                SchemaVersion::new(schema).unwrap(),
                event_type,
                crate::ActorId::from_uuid(uuid::Uuid::from_bytes(actor)),
                ActorSeq::new(seq).unwrap(),
                LamportCounter::new(lamport).unwrap(),
                payload,
            )
            .unwrap()
        })
}

proptest! {
    #[test]
    fn generated_envelopes_round_trip_stably(envelope in envelope_strategy()) {
        let encoded = encode_event(&envelope).unwrap();
        let decoded = decode_event(encoded.body()).unwrap();
        prop_assert_eq!(decoded.envelope(), &envelope);
        prop_assert_eq!(decoded.hash(), encoded.hash());

        let reencoded = encode_event(decoded.envelope()).unwrap();
        prop_assert_eq!(reencoded.body(), encoded.body());
        prop_assert_eq!(reencoded.hash(), encoded.hash());
        verify_event_body(encoded.body(), encoded.hash()).unwrap();
    }

    #[test]
    fn changing_any_envelope_field_changes_the_hash(
        envelope in envelope_strategy(),
        alt_actor in any::<[u8; 16]>(),
        alt_type in event_type_strategy(),
        alt_payload in value_strategy(),
    ) {
        prop_assume!(envelope.actor_id().as_uuid().as_bytes() != &alt_actor);
        prop_assume!(envelope.event_type() != &alt_type);
        prop_assume!(envelope.payload() != &alt_payload);

        let base = encode_event(&envelope).unwrap().hash();
        let alt_actor = crate::ActorId::from_uuid(uuid::Uuid::from_bytes(alt_actor));
        let schema = SchemaVersion::new(envelope.schema_version().get() + 1).unwrap();
        let seq = envelope.seq().next().unwrap();
        let lamport = LamportCounter::new(envelope.lamport().get() + 1).unwrap();
        let variants = [
            EventEnvelope::new(
                schema, envelope.event_type().clone(), envelope.actor_id(),
                envelope.seq(), envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), alt_type, envelope.actor_id(),
                envelope.seq(), envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), alt_actor,
                envelope.seq(), envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), envelope.actor_id(),
                seq, envelope.lamport(), envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), envelope.actor_id(),
                envelope.seq(), lamport, envelope.payload().clone(),
            ).unwrap(),
            EventEnvelope::new(
                envelope.schema_version(), envelope.event_type().clone(), envelope.actor_id(),
                envelope.seq(), envelope.lamport(), alt_payload,
            ).unwrap(),
        ];
        for variant in variants {
            prop_assert_ne!(encode_event(&variant).unwrap().hash(), base);
        }
    }

    #[test]
    fn truncated_and_mutated_bodies_never_verify(envelope in envelope_strategy()) {
        let encoded = encode_event(&envelope).unwrap();
        for length in 0..encoded.body().len() {
            prop_assert!(decode_event(&encoded.body()[..length]).is_err());
        }
        for index in 0..encoded.body().len() {
            let mut mutated = encoded.body().to_vec();
            mutated[index] ^= 1;
            prop_assert!(verify_event_body(&mutated, encoded.hash()).is_err());
            if let Ok(decoded) = decode_event(&mutated) {
                prop_assert_ne!(decoded.hash(), encoded.hash());
            }
        }
    }
}
