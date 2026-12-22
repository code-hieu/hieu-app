//! Document state, identity, and change events.

use std::fmt;

use sha2::{Digest, Sha256};

#[cfg(test)]
mod tests;

/// SHA-256 hash of a document's original content bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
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

impl From<[u8; 32]> for ContentHash {
    fn from(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

/// Stable identity for a document, derived from its original content hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocumentId(ContentHash);

impl DocumentId {
    /// Derives a document ID by hashing the original document bytes.
    pub fn from_content(content: &[u8]) -> Self {
        Self(ContentHash::sha256(content))
    }

    pub fn content_hash(self) -> ContentHash {
        self.0
    }
}

impl From<ContentHash> for DocumentId {
    fn from(hash: ContentHash) -> Self {
        Self(hash)
    }
}

impl fmt::Display for DocumentId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
