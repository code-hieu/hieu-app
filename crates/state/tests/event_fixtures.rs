use state::{
    ActorId, ActorSeq, BlobId, DocumentCreated, DocumentDeleted, DocumentFormat, DocumentId,
    EventDescriptor, EventEnvelope, EventHash, EventInteger, EventPayload, EventType, EventValue,
    LamportCounter, PayloadError, SchemaVersion, TypedDecodeError, decode_event, encode_event,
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
        LamportCounter::new(3).unwrap(),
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

#[derive(Debug, Clone, PartialEq, Eq)]
struct ContractPayloadV2 {
    name: String,
    revision: u64,
    active: bool,
    data: Vec<u8>,
    note: String,
}

impl EventPayload for ContractPayloadV2 {
    fn descriptor() -> EventDescriptor {
        EventDescriptor::new(
            EventType::new("test.golden").unwrap(),
            SchemaVersion::new(2).unwrap(),
        )
    }

    fn to_value(&self) -> EventValue {
        EventValue::Array(vec![
            EventValue::Text(self.name.clone()),
            EventValue::Integer(EventInteger::from_u64(self.revision)),
            EventValue::Bool(self.active),
            EventValue::Bytes(self.data.clone()),
            EventValue::Text(self.note.clone()),
        ])
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        let EventValue::Array(mut fields) = value else {
            return Err(PayloadError::new("expected a five-element array"));
        };
        if fields.len() != 5 {
            return Err(PayloadError::new("expected a five-element array"));
        }
        let note = match fields.pop().unwrap() {
            EventValue::Text(note) => note,
            _ => return Err(PayloadError::new("note must be text")),
        };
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
            note,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OtherPayload;

impl EventPayload for OtherPayload {
    fn descriptor() -> EventDescriptor {
        EventDescriptor::new(
            EventType::new("test.other").unwrap(),
            SchemaVersion::new(1).unwrap(),
        )
    }

    fn to_value(&self) -> EventValue {
        EventValue::Null
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        match value {
            EventValue::Null => Ok(Self),
            _ => Err(PayloadError::new("expected null")),
        }
    }
}

fn representative_payload_v2() -> ContractPayloadV2 {
    ContractPayloadV2 {
        name: "café 😀".to_owned(),
        revision: 23,
        active: true,
        data: vec![0, 1, 255],
        note: "v2".to_owned(),
    }
}

#[test]
fn test_golden_v2_fixture_matches_current_encoding_and_decodes() {
    assert_fixture(
        &representative_payload_v2(),
        include_bytes!("fixtures/events/test.golden.v2.cbor"),
        include_str!("fixtures/events/test.golden.v2.sha256"),
    );
}

fn fixture_document_id() -> DocumentId {
    DocumentId::new(BlobId::from([0xab; 32]), 2).unwrap()
}

#[test]
fn document_created_v1_fixture_matches_current_encoding_and_decodes() {
    let payload = DocumentCreated::new(fixture_document_id(), DocumentFormat::Epub);
    assert_fixture(
        &payload,
        include_bytes!("fixtures/events/document.created.v1.cbor"),
        include_str!("fixtures/events/document.created.v1.sha256"),
    );
}

#[test]
fn document_deleted_v1_fixture_matches_current_encoding_and_decodes() {
    let payload = DocumentDeleted::new(fixture_document_id());
    assert_fixture(
        &payload,
        include_bytes!("fixtures/events/document.deleted.v1.cbor"),
        include_str!("fixtures/events/document.deleted.v1.sha256"),
    );
}

#[test]
fn fixture_changes_fail_hash_verification() {
    let encoded = encode_event(&fixed_envelope(&representative_payload())).unwrap();
    let mut changed = include_bytes!("fixtures/events/test.golden.v1.cbor").to_vec();
    *changed.last_mut().unwrap() ^= 1;

    assert_ne!(encoded.body(), changed);
    assert!(verify_event_body(&changed, encoded.hash()).is_err());
    if let Ok(decoded) = decode_event(&changed) {
        assert_ne!(decoded.hash(), encoded.hash());
    }
    assert!(verify_event_body(encoded.body(), EventHash::from_bytes([0; 32])).is_err());
}

#[test]
fn fixture_fails_typed_decoding_for_wrong_descriptor_or_payload() {
    let decoded = decode_event(include_bytes!("fixtures/events/test.golden.v1.cbor")).unwrap();
    assert!(matches!(
        decoded.decode_payload::<ContractPayloadV2>(),
        Err(TypedDecodeError::UnsupportedSchemaVersion { .. })
    ));
    assert!(matches!(
        decoded.decode_payload::<OtherPayload>(),
        Err(TypedDecodeError::WrongEventType { .. })
    ));

    let invalid_payload = EventEnvelope::new(
        SchemaVersion::new(1).unwrap(),
        EventType::new("test.golden").unwrap(),
        ActorId::from_uuid(uuid::Uuid::from_bytes([
            0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
        ])),
        ActorSeq::new(2).unwrap(),
        LamportCounter::new(3).unwrap(),
        EventValue::Null,
    )
    .unwrap();
    let encoded = encode_event(&invalid_payload).unwrap();
    let decoded = decode_event(encoded.body()).unwrap();
    assert!(matches!(
        decoded.decode_payload::<ContractPayloadV1>(),
        Err(TypedDecodeError::InvalidPayload(_))
    ));
}

#[test]
fn fixture_directory_contains_only_registered_pairs() {
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/events");
    let mut actual: Vec<String> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != "README.md")
        .collect();
    actual.sort();

    let expected = [
        "document.created.v1.cbor",
        "document.created.v1.sha256",
        "document.deleted.v1.cbor",
        "document.deleted.v1.sha256",
        "test.golden.v1.cbor",
        "test.golden.v1.sha256",
        "test.golden.v2.cbor",
        "test.golden.v2.sha256",
    ];
    assert_eq!(actual, expected);
}
