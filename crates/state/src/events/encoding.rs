use super::{
    EventCodecError, EventEnvelope, EventHash, EventInteger, EventValue, encode_event_value,
    hash_event_body,
};

/// Canonical body bytes and content-addressed hash of an encoded event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedEvent {
    body: Vec<u8>,
    hash: EventHash,
}

impl EncodedEvent {
    /// Returns the canonical CBOR body bytes.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// Returns the event's content hash.
    pub const fn hash(&self) -> EventHash {
        self.hash
    }
}

/// Encodes and hashes an event envelope.
pub fn encode_event(envelope: &EventEnvelope) -> Result<EncodedEvent, EventCodecError> {
    let body = encode_event_body(envelope)?;
    let hash = hash_event_body(&body);
    Ok(EncodedEvent { body, hash })
}

/// Encodes an event envelope as canonical CBOR body bytes.
///
/// The envelope is the fixed array:
/// `[schema_version, event_type, actor_id, seq, lamport, payload]`.
pub fn encode_event_body(envelope: &EventEnvelope) -> Result<Vec<u8>, EventCodecError> {
    encode_event_value(&envelope_to_value(envelope))
}

fn envelope_to_value(envelope: &EventEnvelope) -> EventValue {
    EventValue::Array(vec![
        EventValue::Integer(EventInteger::from_u64(u64::from(
            envelope.schema_version().get(),
        ))),
        EventValue::Text(envelope.event_type().as_str().to_owned()),
        EventValue::Bytes(envelope.actor_id().as_uuid().into_bytes().to_vec()),
        EventValue::Integer(EventInteger::from_u64(envelope.seq().get())),
        EventValue::Integer(EventInteger::from_u64(envelope.lamport().get())),
        envelope.payload().clone(),
    ])
}
