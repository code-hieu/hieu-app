use state::{
    ActorId, ActorSeq, EventDescriptor, EventEnvelope, EventInteger, EventPayload, EventType,
    EventValue, LamportCounter, PayloadError, SchemaVersion, decode_event, encode_event,
    verify_event_body,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct ContractPayloadV1 {
    name: String,
    revision: u64,
    active: bool,
    data: Vec<u8>,
}

impl EventPayload for ContractPayloadV1 {
    fn descriptor() -> EventDescriptor {
        EventDescriptor::new(
            EventType::new("test.golden").unwrap(),
            SchemaVersion::new(1).unwrap(),
        )
    }

    fn to_value(&self) -> EventValue {
        EventValue::Array(vec![
            EventValue::Text(self.name.clone()),
            EventValue::Integer(EventInteger::from_u64(self.revision)),
            EventValue::Bool(self.active),
            EventValue::Bytes(self.data.clone()),
        ])
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        let EventValue::Array(mut fields) = value else {
            return Err(PayloadError::new("expected a four-element array"));
        };
        if fields.len() != 4 {
            return Err(PayloadError::new("expected a four-element array"));
        }
        let data = match fields.pop().unwrap() {
            EventValue::Bytes(data) => data,
            _ => return Err(PayloadError::new("data must be bytes")),
        };
        let active = match fields.pop().unwrap() {
            EventValue::Bool(active) => active,
            _ => return Err(PayloadError::new("active must be a boolean")),
        };
        let revision = match fields.pop().unwrap() {
            EventValue::Integer(value) => value
                .as_u64()
                .ok_or_else(|| PayloadError::new("revision must be unsigned"))?,
            _ => return Err(PayloadError::new("revision must be an integer")),
        };
        let name = match fields.pop().unwrap() {
            EventValue::Text(name) => name,
            _ => return Err(PayloadError::new("name must be text")),
        };
        Ok(Self {
            name,
            revision,
            active,
            data,
        })
    }
}

fn representative_payload() -> ContractPayloadV1 {
    ContractPayloadV1 {
        name: "café 😀".to_owned(),
        revision: 23,
        active: true,
        data: vec![0, 1, 255],
    }
}

fn fixed_envelope<P: EventPayload>(payload: &P) -> EventEnvelope {
    EventEnvelope::from_payload(
        payload,
        ActorId::from_uuid(uuid::Uuid::from_bytes([
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        ])),
        ActorSeq::new(2).unwrap(),
        LamportCounter::new(3),
    )
    .unwrap()
}

fn assert_fixture<P>(payload: &P, body: &[u8], hash_hex: &str)
where
    P: EventPayload + PartialEq + std::fmt::Debug,
{
    let envelope = fixed_envelope(payload);
    let descriptor = P::descriptor();
    let encoded = encode_event(&envelope).unwrap();
    assert_eq!(encoded.body(), body, "fixture bytes changed");
    assert_eq!(
        encoded.hash().to_hex(),
        hash_hex.trim(),
        "fixture hash changed"
    );
    verify_event_body(body, encoded.hash()).unwrap();

    let decoded = decode_event(body).unwrap();
    assert_eq!(decoded.hash(), encoded.hash());
    assert_eq!(decoded.envelope().event_type(), descriptor.event_type());
    assert_eq!(
        decoded.envelope().schema_version(),
        descriptor.schema_version()
    );
    assert_eq!(decoded.decode_payload::<P>().unwrap(), *payload);
}

#[test]
fn contract_payload_round_trips_through_the_harness() {
    let payload = representative_payload();
    let encoded = encode_event(&fixed_envelope(&payload)).unwrap();
    assert_fixture(&payload, encoded.body(), &encoded.hash().to_hex());
}

#[test]
fn test_golden_v1_fixture_matches_current_encoding_and_decodes() {
    assert_fixture(
        &representative_payload(),
        include_bytes!("fixtures/events/test.golden.v1.cbor"),
        include_str!("fixtures/events/test.golden.v1.sha256"),
    );
}
