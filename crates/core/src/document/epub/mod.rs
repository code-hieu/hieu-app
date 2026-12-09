use std::{cmp::Ordering, io};

use thiserror::Error;
use zip::result::ZipError;

use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, SourceMap, TextOffset};
use archive::Archive;
use extract::ExtractedText;

mod archive;
mod extract;

#[cfg(test)]
pub(super) mod tests;

const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// The zero-based text-node ordinal under the parsed XHTML body, including
/// nodes skipped by extraction. A renderer must preserve these identities.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TextNodeId(usize);

#[derive(Clone, PartialEq, Eq)]
pub struct EpubLocation {
    spine_index: usize,
    text_node_id: TextNodeId,
    utf16_offset: usize,
}

impl Ord for EpubLocation {
    fn cmp(&self, other: &Self) -> Ordering {
        self.spine_index
            .cmp(&other.spine_index)
            .then_with(|| self.text_node_id.cmp(&other.text_node_id))
            .then_with(|| self.utf16_offset.cmp(&other.utf16_offset))
    }
}

impl PartialOrd for EpubLocation {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Error)]
pub enum EpubError {
    #[error("could not open EPUB archive: {0}")]
    Archive(#[source] ZipError),
    #[error("could not open EPUB entry {path}: {source}")]
    Entry { path: String, source: ZipError },
    #[error("could not read EPUB entry {path}: {source}")]
    Read { path: String, source: io::Error },
    #[error("invalid XML in EPUB entry {path}: {source}")]
    Xml {
        path: String,
        source: roxmltree::Error,
    },
    #[error("unsupported or invalid XML encoding in EPUB entry {0}")]
    Encoding(String),
    #[error("invalid EPUB resource path: {0}")]
    Path(String),
    #[error("invalid EPUB structure in {path}: {problem}")]
    Structure { path: String, problem: String },
    #[error("EPUB extraction limit exceeded in {0}")]
    Limit(String),
    #[error("could not map extracted EPUB text: {0:?}")]
    MapRun(MapRunError),
}

pub struct EpubDocument {
    bytes: Vec<u8>,
}

impl EpubDocument {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
        }
    }
}

impl Document for EpubDocument {
    type SourceLocation = EpubLocation;
    type Error = EpubError;

    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        let (mut archive, metadata) = Archive::open(&self.bytes)?;
        let mut extracted = ExtractedText::default();
        archive.for_each_xhtml_body(|spine_index, body| extracted.push_body(spine_index, body))?;
        let (plaintext, source_map) = extracted.finish();

        Ok(ExtractedDocument {
            metadata,
            plaintext,
            source_map,
            word_boundaries: Default::default(),
            sentence_boundaries: Default::default(),
        })
    }

    fn source_char_width(character: char) -> usize {
        character.len_utf16()
    }

    fn source_distance(start: &EpubLocation, end: &EpubLocation) -> Option<usize> {
        if start.spine_index != end.spine_index || start.text_node_id != end.text_node_id {
            return None;
        }

        end.utf16_offset.checked_sub(start.utf16_offset)
    }

    fn advance_source(start: &EpubLocation, distance: usize) -> Option<EpubLocation> {
        Some(EpubLocation {
            utf16_offset: start.utf16_offset.checked_add(distance)?,
            ..start.clone()
        })
    }
}
