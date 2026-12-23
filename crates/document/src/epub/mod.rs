//! Extracts EPUB metadata and plaintext while preserving XHTML source locations.

use std::io;

use thiserror::Error;
use zip::result::ZipError;

use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, SourceMap, TextOffset};
use archive::Archive;
use cfi::{CfiPath, EpubCfi, Offset};
use extract::ExtractedText;

mod archive;
mod cfi;
mod extract;

#[cfg(test)]
pub(super) mod tests;

const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// A point in an EPUB content document, identified by its CFI and a cached
/// whole-document UTF-16 offset for ordering and arithmetic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EpubLocation {
    document_utf16_offset: usize,
    cfi: EpubCfi,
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
    /// mapping plaintext back to their source locations.
    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        let (mut archive, metadata) = Archive::open(&self.bytes)?;
        let mut extracted = ExtractedText::default();
        archive.for_each_xhtml_body(|_, base_cfi, body| extracted.push_body(base_cfi, body))?;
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

    /// Measures a forward whole-document UTF-16 distance.
    fn source_distance(start: &EpubLocation, end: &EpubLocation) -> Option<usize> {
        end.document_utf16_offset
            .checked_sub(start.document_utf16_offset)
    }

    /// Adds a UTF-16 distance to a source location.
    fn advance_source(start: &EpubLocation, distance: usize) -> Option<EpubLocation> {
        let advance = u32::try_from(distance).ok()?;
        let cfi = match &start.cfi {
            EpubCfi::Point(path) => {
                let mut path: CfiPath = path.clone();
                match &mut path.offset {
                    Some(Offset::Character { utf16_offset, .. }) => {
                        *utf16_offset = utf16_offset.checked_add(advance)?;
                    }
                    None => {
                        path.offset = Some(Offset::Character {
                            utf16_offset: advance,
                            text_assertion: None,
                        });
                    }
                }
                EpubCfi::Point(path)
            }
            EpubCfi::Range(_) => return None,
        };
        Some(EpubLocation {
            document_utf16_offset: start.document_utf16_offset.checked_add(distance)?,
            cfi,
        })
    }
}
