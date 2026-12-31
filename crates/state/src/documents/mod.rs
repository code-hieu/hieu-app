//! Document state, identity, and change events.

use std::fmt;

use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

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
}

impl fmt::Display for DocumentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.0, self.1)
    }
}
