#[cfg(test)]
mod tests;

use std::fmt;

/// Content-addressed SHA-256 hash of an immutable event body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventHash([u8; 32]);

impl EventHash {
    /// Wraps 32 hash bytes without recomputing them.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Returns the raw 32 hash bytes.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Formats the hash as lowercase hexadecimal.
    pub fn to_hex(&self) -> String {
        let mut output = String::with_capacity(64);
        for byte in self.0 {
            use std::fmt::Write as _;
            write!(output, "{byte:02x}").expect("writing to a String cannot fail");
        }
        output
    }
}

impl fmt::Display for EventHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

use sha2::{Digest, Sha256};
use thiserror::Error;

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
