use super::{BlobId, DocumentId, DocumentIdError};
use crate::{EventInteger, EventValue};

#[test]
fn blob_id_matches_sha256_test_vector() {
    let hash = BlobId::sha256(b"abc");
    assert_eq!(
        hash.to_hex(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(hash.to_string(), hash.to_hex());
}

#[test]
fn document_id_combines_content_blob_and_generation() {
    let blob_id = BlobId::sha256(b"document bytes");
    let document_id = DocumentId::new(blob_id, 1).unwrap();

    assert_eq!(document_id.blob_id(), blob_id);
    assert_eq!(document_id.generation(), 1);
    assert_eq!(document_id.to_string(), format!("{blob_id}-1"));
    assert_eq!(document_id, DocumentId::new(blob_id, 1).unwrap());
    assert_ne!(document_id, DocumentId::new(blob_id, 2).unwrap());
    assert_ne!(
        document_id,
        DocumentId::new(BlobId::sha256(b"other document bytes"), 1).unwrap()
    );
    assert_eq!(DocumentId::new(blob_id, 0), None);
    assert_eq!(DocumentId::new(blob_id, i64::MAX as u64 + 1), None);
    assert_eq!(
        DocumentId::new(blob_id, i64::MAX as u64)
            .unwrap()
            .generation(),
        i64::MAX as u64
    );
}

#[test]
fn blob_id_round_trips_through_bytes() {
    let hash = BlobId::sha256(b"content");
    let restored = BlobId::from(*hash.as_bytes());
    assert_eq!(restored, hash);
}

const EXAMPLE_BLOB: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const EXAMPLE_ID: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f-1";

#[test]
fn document_id_parses_canonical_string_and_round_trips() {
    let document_id: DocumentId = EXAMPLE_ID.parse().unwrap();

    assert_eq!(
        document_id.blob_id().as_bytes(),
        &[
            0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
            0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b,
            0x1c, 0x1d, 0x1e, 0x1f,
        ]
    );
    assert_eq!(document_id.generation(), 1);
    assert_eq!(document_id.to_string(), EXAMPLE_ID);

    let max_generation = format!("{}-{}", document_id.blob_id(), i64::MAX);
    let parsed: DocumentId = max_generation.parse().unwrap();
    assert_eq!(parsed.generation(), i64::MAX as u64);
    assert_eq!(parsed.to_string(), max_generation);
}

#[test]
fn document_id_rejects_malformed_strings() {
    let blob = EXAMPLE_BLOB;

    assert_eq!(
        format!("{}-1", &blob[..63]).parse::<DocumentId>(),
        Err(DocumentIdError::InvalidBlobLength { actual: 63 })
    );
    assert_eq!(
        format!("{blob}0-1").parse::<DocumentId>(),
        Err(DocumentIdError::InvalidBlobLength { actual: 65 })
    );
    assert_eq!(
        format!("{}g-1", &blob[..63]).parse::<DocumentId>(),
        Err(DocumentIdError::InvalidBlobHex { offset: 63 })
    );
    assert_eq!(
        format!("{}-1", "A".repeat(64)).parse::<DocumentId>(),
        Err(DocumentIdError::InvalidBlobHex { offset: 0 })
    );
    assert_eq!(
        blob.parse::<DocumentId>(),
        Err(DocumentIdError::MissingSeparator)
    );
    assert_eq!(
        format!("{blob}-1-2").parse::<DocumentId>(),
        Err(DocumentIdError::UnexpectedSeparator)
    );
    assert_eq!(
        format!("{blob}-").parse::<DocumentId>(),
        Err(DocumentIdError::InvalidGeneration)
    );
    for generation in ["abc", "+1", "01", "1a"] {
        assert_eq!(
            format!("{blob}-{generation}").parse::<DocumentId>(),
            Err(DocumentIdError::InvalidGeneration),
            "generation: {generation}"
        );
    }
    for generation in [
        "0",
        "9223372036854775808",
        "18446744073709551615",
        "18446744073709551616",
    ] {
        assert_eq!(
            format!("{blob}-{generation}").parse::<DocumentId>(),
            Err(DocumentIdError::GenerationOutOfRange),
            "generation: {generation}"
        );
    }
}

#[test]
fn document_id_round_trips_its_canonical_event_value() {
    let id = DocumentId::new(BlobId::sha256(b"content"), 4).unwrap();
    let value = id.to_value();

    assert_eq!(
        value,
        EventValue::Array(vec![
            EventValue::Bytes(BlobId::sha256(b"content").as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_u64(4)),
        ])
    );
    assert_eq!(DocumentId::from_value(value).unwrap(), id);

    for generation in [1, i64::MAX as u64] {
        let id = DocumentId::new(BlobId::sha256(b"content"), generation).unwrap();
        assert_eq!(DocumentId::from_value(id.to_value()).unwrap(), id);
    }
}

#[test]
fn document_id_rejects_malformed_event_values() {
    let blob = BlobId::sha256(b"content");
    for value in [
        EventValue::Null,
        EventValue::Array(vec![]),
        EventValue::Array(vec![EventValue::Bytes(blob.as_bytes().to_vec())]),
        EventValue::Array(vec![
            EventValue::Bytes(blob.as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_u64(1)),
            EventValue::Null,
        ]),
        EventValue::Array(vec![
            EventValue::Text("blob".to_owned()),
            EventValue::Integer(EventInteger::from_u64(1)),
        ]),
        EventValue::Array(vec![
            EventValue::Bytes(vec![0; 31]),
            EventValue::Integer(EventInteger::from_u64(1)),
        ]),
        EventValue::Array(vec![
            EventValue::Bytes(blob.as_bytes().to_vec()),
            EventValue::Text("1".to_owned()),
        ]),
        EventValue::Array(vec![
            EventValue::Bytes(blob.as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_u64(0)),
        ]),
        EventValue::Array(vec![
            EventValue::Bytes(blob.as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_u64(i64::MAX as u64 + 1)),
        ]),
        EventValue::Array(vec![
            EventValue::Bytes(blob.as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_i64(-1)),
        ]),
    ] {
        assert!(DocumentId::from_value(value).is_err());
    }
}
