use crate::{
    BlobId, DocumentDeleted, DocumentId, EventInteger, EventPayload, EventType, EventValue,
    SchemaVersion,
};

fn blob_id(byte: u8) -> BlobId {
    BlobId::from([byte; 32])
}

fn document_id(blob_byte: u8, generation: u64) -> DocumentId {
    DocumentId::new(blob_id(blob_byte), generation).unwrap()
}

fn encoded(blob_id: Vec<u8>, generation: EventInteger) -> EventValue {
    EventValue::Array(vec![
        EventValue::Bytes(blob_id),
        EventValue::Integer(generation),
    ])
}

#[test]
fn document_deleted_reports_its_descriptor() {
    let descriptor = DocumentDeleted::descriptor();

    assert_eq!(
        descriptor.event_type(),
        &EventType::new("document.deleted").unwrap()
    );
    assert_eq!(descriptor.schema_version(), SchemaVersion::new(1).unwrap());
}

#[test]
fn document_deleted_exposes_its_document_identity() {
    let payload = DocumentDeleted::new(document_id(0xab, 3));

    assert_eq!(payload.document_id(), document_id(0xab, 3));
    assert_eq!(payload.blob_id(), blob_id(0xab));
    assert_eq!(payload.generation(), 3);
}

#[test]
fn document_deleted_accepts_boundary_generations() {
    for generation in [1, i64::MAX as u64] {
        let id = document_id(1, generation);
        let payload = DocumentDeleted::new(id);
        assert_eq!(payload.document_id(), id);
        assert_eq!(payload.generation(), generation);
    }
}

#[test]
fn document_deleted_round_trips_its_payload_value() {
    let payload = DocumentDeleted::new(document_id(7, 2));
    assert_eq!(
        DocumentDeleted::from_value(payload.to_value()).unwrap(),
        payload
    );
}

#[test]
fn document_deleted_rejects_wrong_shapes_and_field_types() {
    for value in [
        EventValue::Null,
        EventValue::Array(vec![]),
        EventValue::Map(crate::EventMap::new([]).unwrap()),
        EventValue::Array(vec![EventValue::Bytes(vec![0; 32])]),
        EventValue::Array(vec![
            EventValue::Bytes(vec![0; 32]),
            EventValue::Integer(EventInteger::from_u64(1)),
            EventValue::Text("extra".to_owned()),
        ]),
        encoded(vec![0; 32], EventInteger::from_u64(1))
            .with_array_field(0, EventValue::Text("blob".to_owned())),
        encoded(vec![0; 32], EventInteger::from_u64(1))
            .with_array_field(1, EventValue::Text("1".to_owned())),
    ] {
        assert!(DocumentDeleted::from_value(value).is_err());
    }
}

#[test]
fn document_deleted_rejects_invalid_blob_and_generation_values() {
    assert!(DocumentDeleted::from_value(encoded(vec![0; 31], EventInteger::from_u64(1))).is_err());
    assert!(DocumentDeleted::from_value(encoded(vec![0; 33], EventInteger::from_u64(1))).is_err());
    assert!(DocumentDeleted::from_value(encoded(vec![0; 32], EventInteger::from_u64(0))).is_err());
    assert!(
        DocumentDeleted::from_value(encoded(
            vec![0; 32],
            EventInteger::from_u64(i64::MAX as u64 + 1)
        ))
        .is_err()
    );
    assert!(DocumentDeleted::from_value(encoded(vec![0; 32], EventInteger::from_i64(-1))).is_err());
    assert_eq!(
        DocumentDeleted::from_value(encoded(vec![0; 32], EventInteger::from_u64(1))).unwrap(),
        DocumentDeleted::new(document_id(0, 1))
    );
}

trait EventValueTestExt {
    fn with_array_field(self, index: usize, value: EventValue) -> EventValue;
}

impl EventValueTestExt for EventValue {
    fn with_array_field(self, index: usize, value: EventValue) -> EventValue {
        let EventValue::Array(mut fields) = self else {
            panic!("expected array");
        };
        fields[index] = value;
        EventValue::Array(fields)
    }
}
