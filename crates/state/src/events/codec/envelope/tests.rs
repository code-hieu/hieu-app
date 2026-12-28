use crate::events::test_support::sample_event_envelope;
use crate::{decode_event, encode_event};

#[test]
fn encoded_and_decoded_events_expose_matching_bytes_and_hashes() {
    let envelope = sample_event_envelope();
    let encoded = encode_event(&envelope).unwrap();
    let decoded = decode_event(encoded.body()).unwrap();

    assert_eq!(decoded.envelope(), &envelope);
    assert_eq!(decoded.hash(), encoded.hash());
    assert_eq!(decoded.into_envelope(), envelope);
}

#[test]
fn encoded_event_accessors_return_body_and_hash() {
    let envelope = sample_event_envelope();
    let encoded = encode_event(&envelope).unwrap();

    assert_eq!(encoded.body(), encode_event(&envelope).unwrap().body());
    assert_eq!(encoded.hash(), decode_event(encoded.body()).unwrap().hash());
}
