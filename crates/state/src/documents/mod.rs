//! Document state, identity, and change events.

use std::{fmt, str::FromStr};

use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::{EventInteger, EventValue, PayloadError};

#[cfg(test)]
mod tests;

mod events;

pub use events::{DocumentCreated, DocumentDeleted, DocumentFormat, DocumentFormatError};

/// SHA-256 hash identifying a document's immutable content blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlobId([u8; 32]);

impl BlobId {
    /// Computes the SHA-256 hash of content bytes.
    pub fn sha256(content: &[u8]) -> Self {
        Self(Sha256::digest(content).into())
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    pub fn to_hex(&self) -> String {
        let mut output = String::with_capacity(64);
        for byte in self.0 {
            use std::fmt::Write as _;
            write!(output, "{byte:02x}").expect("writing to a String cannot fail");
        }
        output
    }
}

impl From<[u8; 32]> for BlobId {
    fn from(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl fmt::Display for BlobId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

/// Identity of one document instance, combining its content blob and generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocumentId(BlobId, u64);

/// Largest representable document generation.
const MAX_GENERATION: u64 = i64::MAX as u64;

impl DocumentId {
    /// Creates a document ID, rejecting zero and generations above `i64::MAX`.
    pub const fn new(blob_id: BlobId, generation: u64) -> Option<Self> {
        if generation == 0 || generation > MAX_GENERATION {
            None
        } else {
            Some(Self(blob_id, generation))
        }
    }

    /// Returns the content blob referenced by this document.
    pub const fn blob_id(self) -> BlobId {
        self.0
    }

    /// Returns this document's generation within its content blob.
    pub const fn generation(self) -> u64 {
        self.1
    }

    /// Encodes this document ID as its canonical event value.
    pub fn to_value(self) -> EventValue {
        EventValue::Array(vec![
            EventValue::Bytes(self.blob_id().as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_u64(self.generation())),
        ])
    }

    /// Decodes a document ID from its canonical event value.
    pub fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        let [blob_id, generation] = value.into_array::<2>("document ID")?;
        let blob_id = BlobId::from(blob_id.into_byte_array::<32>("blob ID")?);
        let generation = generation.into_u64("generation")?;
        Self::new(blob_id, generation)
            .ok_or_else(|| PayloadError::new("document generation is outside the supported range"))
    }
}

impl fmt::Display for DocumentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}-{}", self.0, self.1)
    }
}

impl FromStr for DocumentId {
    type Err = DocumentIdError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let Some((blob, generation)) = value.split_once('-') else {
            return Err(DocumentIdError::MissingSeparator);
        };
        if generation.contains('-') {
            return Err(DocumentIdError::UnexpectedSeparator);
        }
        let blob_id = parse_blob_id(blob)?;
        let generation = parse_generation(generation)?;
        Self::new(blob_id, generation).ok_or(DocumentIdError::GenerationOutOfRange)
    }
}

fn parse_blob_id(value: &str) -> Result<BlobId, DocumentIdError> {
    let bytes = value.as_bytes();
    if bytes.len() != 64 {
        return Err(DocumentIdError::InvalidBlobLength {
            actual: bytes.len(),
        });
    }
    let mut decoded = [0u8; 32];
    for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let high = decode_hex_digit(pair[0], index * 2)?;
        let low = decode_hex_digit(pair[1], index * 2 + 1)?;
        decoded[index] = (high << 4) | low;
    }
    Ok(BlobId::from(decoded))
}

fn decode_hex_digit(byte: u8, offset: usize) -> Result<u8, DocumentIdError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err(DocumentIdError::InvalidBlobHex { offset }),
    }
}

fn parse_generation(value: &str) -> Result<u64, DocumentIdError> {
    let bytes = value.as_bytes();
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return Err(DocumentIdError::InvalidGeneration);
    }
    if bytes.len() > 1 && bytes[0] == b'0' {
        return Err(DocumentIdError::InvalidGeneration);
    }
    let mut generation = 0u64;
    for &byte in bytes {
        generation = generation
            .checked_mul(10)
            .and_then(|value| value.checked_add(u64::from(byte - b'0')))
            .ok_or(DocumentIdError::GenerationOutOfRange)?;
    }
    Ok(generation)
}

/// Why a document ID string could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DocumentIdError {
    #[error("blob ID must contain exactly 64 hexadecimal characters, got {actual}")]
    InvalidBlobLength { actual: usize },
    #[error("blob ID contains a non-lowercase-hexadecimal character at offset {offset}")]
    InvalidBlobHex { offset: usize },
    #[error("document ID must contain a hyphen between the blob ID and generation")]
    MissingSeparator,
    #[error("document ID must contain exactly one hyphen")]
    UnexpectedSeparator,
    #[error("document generation must be a positive decimal integer without leading zeros")]
    InvalidGeneration,
    #[error("document generation is outside the supported range")]
    GenerationOutOfRange,
}
