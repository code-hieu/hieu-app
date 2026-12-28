use crate::events::test_support::sample_event_envelope;
use crate::{EventHash, EventHashError, encode_event, hash_event_body, verify_event_body};

#[test]
fn event_hashes_compare_as_unsigned_bytes_and_format_as_hex() {
    let mut low = [0u8; 32];
    low[31] = 1;
    let mut high = [0u8; 32];
    high[0] = 1;
    let low = EventHash::from_bytes(low);
    let high = EventHash::from_bytes(high);

    assert!(low < high);
    assert_eq!(low.as_bytes()[31], 1);
    assert_eq!(low.to_hex().len(), 64);
    assert_eq!(low.to_string(), low.to_hex());
    assert_eq!(
        low.to_hex(),
        "0000000000000000000000000000000000000000000000000000000000000001"
    );
}

#[test]
fn event_hash_uses_the_domain_separator_and_known_vector() {
    let encoded = encode_event(&sample_event_envelope()).unwrap();

    assert_eq!(
        encoded.body().len(),
        44,
        "encoded body unexpectedly changed size"
    );
    assert_eq!(
        encoded.hash().to_hex(),
        "35e71991174ca5033f4fcf5278ac966a31f1c605e1c8943452b3157d2d69058e"
    );
    assert_ne!(
        encoded.hash().to_hex(),
        "74c3ba3874f2f5ce8c0c674758c65be6b2462797e734e59d91903aea38541303",
        "event hash must not equal an undomained hash of the body"
    );
    assert_eq!(hash_event_body(encoded.body()), encoded.hash());
    verify_event_body(encoded.body(), encoded.hash()).unwrap();
}

#[test]
fn verification_rejects_tampered_event_bodies() {
    let encoded = encode_event(&sample_event_envelope()).unwrap();
    let mut tampered = encoded.body().to_vec();
    tampered.push(0);

    let error = verify_event_body(&tampered, encoded.hash()).unwrap_err();
    let EventHashError::Mismatch { expected, actual } = error;
    assert_eq!(expected, encoded.hash());
    assert_eq!(actual, hash_event_body(&tampered));
    assert_ne!(actual, expected);
}
