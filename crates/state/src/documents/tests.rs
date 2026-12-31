use super::{BlobId, DocumentId};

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
    assert_eq!(document_id.to_string(), format!("{blob_id}:1"));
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
