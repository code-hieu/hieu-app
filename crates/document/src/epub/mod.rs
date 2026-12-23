//! Extracts EPUB metadata and plaintext while preserving XHTML source locations.

use std::{cmp::Ordering, io};

use thiserror::Error;
use zip::result::ZipError;

use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, SourceMap, TextOffset};
use archive::Archive;
use extract::ExtractedText;

mod archive;
mod cfi;
mod extract;

#[cfg(test)]
pub(super) mod tests;

const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// The zero-based text-node ordinal under the parsed XHTML body, including
/// nodes skipped by extraction. A renderer must preserve these identities.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TextNodeId(usize);

/// A UTF-16 offset within a parsed XHTML text node, identified by its
/// zero-based node ID and original zero-based spine index.
#[derive(Clone, PartialEq, Eq)]
pub struct EpubLocation {
    spine_index: usize,
    text_node_id: TextNodeId,
    utf16_offset: usize,
}

impl Ord for EpubLocation {
    /// Orders locations by spine item, then text node, then offset within it.
    fn cmp(&self, other: &Self) -> Ordering {
        self.spine_index
            .cmp(&other.spine_index)
            .then_with(|| self.text_node_id.cmp(&other.text_node_id))
            .then_with(|| self.utf16_offset.cmp(&other.utf16_offset))
    }
}

impl PartialOrd for EpubLocation {
    /// Uses the same total order as [`Ord::cmp`]; any two locations are comparable.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// An error opening an EPUB, reading its contents, or mapping extracted text.
#[derive(Debug, Error)]
pub enum EpubError {
    /// The input could not be opened as a ZIP archive.
    #[error("could not open EPUB archive: {0}")]
    Archive(#[source] ZipError),
    /// The named ZIP entry could not be opened.
    #[error("could not open EPUB entry {path}: {source}")]
    Entry { path: String, source: ZipError },
    /// An opened ZIP entry could not be read.
    #[error("could not read EPUB entry {path}: {source}")]
    Read { path: String, source: io::Error },
    /// A decoded entry could not be parsed as XML.
    #[error("invalid XML in EPUB entry {path}: {source}")]
    Xml {
        path: String,
        source: roxmltree::Error,
    },
    /// The entry's bytes could not be decoded as a supported XML encoding.
    #[error("unsupported or invalid XML encoding in EPUB entry {0}")]
    Encoding(String),
    /// A resource URL could not be resolved to a local ZIP entry path.
    #[error("invalid EPUB resource path: {0}")]
    Path(String),
    /// An EPUB entry is missing required structure or contains invalid references.
    #[error("invalid EPUB structure in {path}: {problem}")]
    Structure { path: String, problem: String },
    /// Reading an entry would exceed its size cap or the archive read budget.
    #[error("EPUB extraction limit exceeded in {0}")]
    Limit(String),
    /// An extracted text run could not be added to the source map.
    #[error("could not map extracted EPUB text: {0:?}")]
    MapRun(MapRunError),
}

/// Owned EPUB archive bytes, opened when extraction is requested.
pub struct EpubDocument {
    bytes: Vec<u8>,
}

impl EpubDocument {
    /// Stores archive bytes without opening or validating them.
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
        }
    }
}

impl Document for EpubDocument {
    type SourceLocation = EpubLocation;
    type Error = EpubError;

    /// Reads package metadata and extracts XHTML bodies in spine order,
    /// mapping plaintext back to their original spine indices.
    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        let (mut archive, metadata) = Archive::open(&self.bytes)?;
        let mut extracted = ExtractedText::default();
        archive.for_each_xhtml_body(|spine_index, package_prefix, body| {
            extracted.push_body(spine_index, package_prefix, body)
        })?;
        let (plaintext, source_map) = extracted.finish();

        Ok(ExtractedDocument {
            metadata,
            plaintext,
            source_map,
        })
    }

    /// Counts the UTF-16 code units occupied by a decoded character.
    fn source_char_width(character: char) -> usize {
        character.len_utf16()
    }

    /// Measures a forward UTF-16 distance within one text node of one spine item.
    /// Returns `None` if the locations cross nodes or `end` precedes `start`.
    fn source_distance(start: &EpubLocation, end: &EpubLocation) -> Option<usize> {
        if start.spine_index != end.spine_index || start.text_node_id != end.text_node_id {
            return None;
        }

        end.utf16_offset.checked_sub(start.utf16_offset)
    }

    /// Adds a UTF-16 distance without changing the spine item or node ID.
    /// Checks for overflow; the caller supplies a distance within the node.
    fn advance_source(start: &EpubLocation, distance: usize) -> Option<EpubLocation> {
        Some(EpubLocation {
            utf16_offset: start.utf16_offset.checked_add(distance)?,
            ..start.clone()
        })
    }
}
