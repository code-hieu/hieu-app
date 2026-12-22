use super::{BookId, ContentHash};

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
fn book_id_is_derived_from_content_hash() {
    let hash = ContentHash::sha256(b"book bytes");
    let book_id = BookId::from_content(b"book bytes");

    assert_eq!(book_id, BookId::from(hash));
    assert_eq!(book_id.content_hash(), hash);
    assert_eq!(book_id.to_string(), hash.to_string());
    assert_eq!(book_id, BookId::from_content(b"book bytes"));
    assert_ne!(book_id, BookId::from_content(b"other book bytes"));
}

#[test]
fn content_hash_round_trips_through_bytes() {
    let hash = ContentHash::sha256(b"content");
    let restored = ContentHash::from(*hash.as_bytes());
    assert_eq!(restored, hash);
}
