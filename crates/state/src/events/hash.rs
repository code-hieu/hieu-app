use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::EventHash;

/// Domain separator included in every event hash.
const EVENT_HASH_DOMAIN: &[u8] = b"hieu.event.v1\0";

/// Hashes canonical event body bytes.
pub fn hash_event_body(body: &[u8]) -> EventHash {
    let mut hasher = Sha256::new();
    hasher.update(EVENT_HASH_DOMAIN);
    hasher.update(body);
    EventHash::from_bytes(hasher.finalize().into())
}

/// Verifies that event body bytes match an expected hash.
pub fn verify_event_body(body: &[u8], expected: EventHash) -> Result<(), EventHashError> {
    let actual = hash_event_body(body);
    if actual == expected {
        Ok(())
    } else {
        Err(EventHashError::Mismatch { expected, actual })
    }
}

/// Why an event body failed verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum EventHashError {
    #[error("event hash mismatch: expected {expected}, got {actual}")]
    Mismatch {
        expected: EventHash,
        actual: EventHash,
    },
}
