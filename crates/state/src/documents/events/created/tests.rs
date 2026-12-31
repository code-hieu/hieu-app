use crate::{
    BlobId, DocumentCreated, DocumentFormat, DocumentId, EventInteger, EventPayload, EventType,
    EventValue, SchemaVersion,
};

fn blob_id(byte: u8) -> BlobId {
    BlobId::from([byte; 32])
}

fn document_id(blob_byte: u8, generation: u64) -> DocumentId {
    DocumentId::new(blob_id(blob_byte), generation).unwrap()
}

fn valid_payload() -> DocumentCreated {
    DocumentCreated::new(document_id(0xab, 3), DocumentFormat::Epub)
}

fn encoded(document_id: EventValue, format: EventValue) -> EventValue {
    EventValue::Array(vec![document_id, format])
}

fn encoded_bytes(blob_id: Vec<u8>, generation: EventInteger) -> EventValue {
    EventValue::Array(vec![
        EventValue::Bytes(blob_id),
        EventValue::Integer(generation),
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
fn document_created_exposes_fields_from_its_document_id() {
    let payload = valid_payload();

    assert_eq!(payload.document_id(), document_id(0xab, 3));
    assert_eq!(payload.blob_id(), blob_id(0xab));
    assert_eq!(payload.generation(), 3);
    assert_eq!(payload.format(), DocumentFormat::Epub);
}

#[test]
fn document_created_accepts_boundary_generations() {
    for generation in [1, i64::MAX as u64] {
        let payload = DocumentCreated::new(document_id(1, generation), DocumentFormat::Txt);
        assert_eq!(payload.document_id(), document_id(1, generation));
        assert_eq!(payload.generation(), generation);
    }
}

#[test]
fn document_created_round_trips_its_payload_value() {
    for format in [DocumentFormat::Epub, DocumentFormat::Txt] {
        let payload = DocumentCreated::new(document_id(7, 2), format);
        assert_eq!(
            payload.to_value(),
            EventValue::Array(vec![
                payload.document_id().to_value(),
                EventValue::Text(format.as_str().to_owned()),
            ])
        );
        assert_eq!(
            DocumentCreated::from_value(payload.to_value()).unwrap(),
            payload
        );
    }
}

#[test]
fn document_created_rejects_wrong_shapes_and_field_types() {
    let id = document_id(1, 1).to_value();
    for value in [
        EventValue::Null,
        EventValue::Array(vec![]),
        EventValue::Array(vec![id.clone()]),
        EventValue::Array(vec![
            id.clone(),
            EventValue::Text("epub".to_owned()),
            EventValue::Text("extra".to_owned()),
        ]),
        EventValue::Map(crate::EventMap::new([]).unwrap()),
        encoded(
            EventValue::Text("id".to_owned()),
            EventValue::Text("epub".to_owned()),
        ),
        encoded(id.clone(), EventValue::Bool(true)),
    ] {
        assert!(DocumentCreated::from_value(value).is_err());
    }
}

#[test]
fn document_created_rejects_invalid_document_id_and_format_values() {
    for bad_id in [
        encoded_bytes(vec![0; 31], EventInteger::from_u64(1)),
        encoded_bytes(vec![0; 33], EventInteger::from_u64(1)),
        encoded_bytes(vec![0; 32], EventInteger::from_u64(0)),
        encoded_bytes(vec![0; 32], EventInteger::from_u64(i64::MAX as u64 + 1)),
        encoded_bytes(vec![0; 32], EventInteger::from_i64(-1)),
    ] {
        assert!(
            DocumentCreated::from_value(encoded(bad_id, EventValue::Text("epub".to_owned())))
                .is_err()
        );
    }

    let id = document_id(0, 1).to_value();
    for format in ["", "PDF", "txt ", "EPUB"] {
        assert!(
            DocumentCreated::from_value(encoded(id.clone(), EventValue::Text(format.to_owned())))
                .is_err()
        );
    }
    assert_eq!(
        DocumentCreated::from_value(encoded(id, EventValue::Text("txt".to_owned()))).unwrap(),
        DocumentCreated::new(document_id(0, 1), DocumentFormat::Txt)
    );
}
