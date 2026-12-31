use crate::{
    BlobId, DocumentCreated, DocumentFormat, DocumentId, EventInteger, EventPayload, EventType,
    EventValue, SchemaVersion,
};

fn blob_id(byte: u8) -> BlobId {
    BlobId::from([byte; 32])
}

fn valid_payload() -> DocumentCreated {
    DocumentCreated::new(blob_id(0xab), 3, DocumentFormat::Epub).unwrap()
}

fn encoded(blob_id: [u8; 32], generation: EventInteger, format: &str) -> EventValue {
    encoded_bytes(blob_id.to_vec(), generation, format)
}

fn encoded_bytes(blob_id: Vec<u8>, generation: EventInteger, format: &str) -> EventValue {
    EventValue::Array(vec![
        EventValue::Bytes(blob_id),
        EventValue::Integer(generation),
        EventValue::Text(format.to_owned()),
    ])
}

#[test]
fn document_created_reports_its_descriptor() {
    let descriptor = DocumentCreated::descriptor();

    assert_eq!(
        descriptor.event_type(),
        &EventType::new("document.created").unwrap()
    );
    assert_eq!(descriptor.schema_version(), SchemaVersion::new(1).unwrap());
}

#[test]
fn document_created_exposes_fields_and_derives_document_id() {
    let payload = valid_payload();

    assert_eq!(payload.blob_id(), blob_id(0xab));
    assert_eq!(payload.generation(), 3);
    assert_eq!(payload.format(), DocumentFormat::Epub);
    assert_eq!(
        payload.document_id(),
        DocumentId::new(blob_id(0xab), 3).unwrap()
    );
}

#[test]
fn document_created_accepts_boundary_generations() {
    assert!(DocumentCreated::new(blob_id(1), 1, DocumentFormat::Txt).is_some());
    let max = DocumentCreated::new(blob_id(1), i64::MAX as u64, DocumentFormat::Txt).unwrap();
    assert_eq!(max.generation(), i64::MAX as u64);
    assert_eq!(
        max.document_id(),
        DocumentId::new(blob_id(1), i64::MAX as u64).unwrap()
    );
    assert_eq!(
        DocumentCreated::new(blob_id(1), 0, DocumentFormat::Txt),
        None
    );
    assert_eq!(
        DocumentCreated::new(blob_id(1), i64::MAX as u64 + 1, DocumentFormat::Txt),
        None
    );
}

#[test]
fn document_created_round_trips_its_payload_value() {
    for format in [DocumentFormat::Epub, DocumentFormat::Txt] {
        let payload = DocumentCreated::new(blob_id(7), 2, format).unwrap();
        assert_eq!(
            DocumentCreated::from_value(payload.to_value()).unwrap(),
            payload
        );
    }
}

#[test]
fn document_created_rejects_wrong_shapes_and_field_types() {
    for value in [
        EventValue::Null,
        EventValue::Array(vec![]),
        EventValue::Array(vec![
            EventValue::Bytes(vec![0; 32]),
            EventValue::Integer(EventInteger::from_u64(1)),
        ]),
        EventValue::Map(crate::EventMap::new([]).unwrap()),
    ] {
        assert!(DocumentCreated::from_value(value).is_err());
    }

    for value in [
        encoded([0; 32], EventInteger::from_u64(1), "epub")
            .with_array_field(0, EventValue::Text("blob".to_owned())),
        encoded([0; 32], EventInteger::from_u64(1), "epub")
            .with_array_field(1, EventValue::Text("1".to_owned())),
        encoded([0; 32], EventInteger::from_u64(1), "epub")
            .with_array_field(2, EventValue::Bool(true)),
    ] {
        assert!(DocumentCreated::from_value(value).is_err());
    }
}

#[test]
fn document_created_rejects_invalid_blob_generation_and_format_values() {
    assert!(
        DocumentCreated::from_value(encoded_bytes(
            vec![0; 31],
            EventInteger::from_u64(1),
            "epub"
        ))
        .is_err()
    );
    assert!(
        DocumentCreated::from_value(encoded_bytes(
            vec![0; 33],
            EventInteger::from_u64(1),
            "epub"
        ))
        .is_err()
    );
    assert!(
        DocumentCreated::from_value(encoded([0; 32], EventInteger::from_u64(0), "epub")).is_err()
    );
    assert!(
        DocumentCreated::from_value(encoded(
            [0; 32],
            EventInteger::from_u64(i64::MAX as u64 + 1),
            "epub"
        ))
        .is_err()
    );
    assert!(
        DocumentCreated::from_value(encoded([0; 32], EventInteger::from_i64(-1), "epub")).is_err()
    );
    for format in ["", "PDF", "txt ", "EPUB"] {
        assert!(
            DocumentCreated::from_value(encoded([0; 32], EventInteger::from_u64(1), format))
                .is_err()
        );
    }
    assert_eq!(
        DocumentCreated::from_value(encoded([0; 32], EventInteger::from_u64(1), "txt")).unwrap(),
        DocumentCreated::new(blob_id(0), 1, DocumentFormat::Txt).unwrap()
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
