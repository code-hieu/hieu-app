use super::{ContentHash, DocumentId};

#[test]
fn content_hash_matches_sha256_test_vector() {
    let hash = ContentHash::sha256(b"abc");
    assert_eq!(
        hash.to_hex(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(hash.to_string(), hash.to_hex());
}

#[test]
fn document_id_is_derived_from_content_hash() {
    let hash = ContentHash::sha256(b"document bytes");
    let document_id = DocumentId::from_content(b"document bytes");

    assert_eq!(document_id, DocumentId::from(hash));
    assert_eq!(document_id.content_hash(), hash);
    assert_eq!(document_id.to_string(), hash.to_string());
    assert_eq!(document_id, DocumentId::from_content(b"document bytes"));
    assert_ne!(
        document_id,
        DocumentId::from_content(b"other document bytes")
    );
}

#[test]
fn content_hash_round_trips_through_bytes() {
    let hash = ContentHash::sha256(b"content");
    let restored = ContentHash::from(*hash.as_bytes());
    assert_eq!(restored, hash);
}
