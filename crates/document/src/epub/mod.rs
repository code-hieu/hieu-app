//! Extracts EPUB metadata and plaintext while preserving XHTML source locations.

use std::{cmp::Ordering, io};

use thiserror::Error;
use zip::result::ZipError;

use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, ExtractedPiece, SourceMap, TextOffset};
use archive::Archive;
use cfi::{CfiPath, EpubCfi, Offset};
use extract::ExtractedText;

mod archive;
mod cfi;
mod extract;
mod resolve;

#[cfg(test)]
pub(super) mod tests;

const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

/// A point in one extracted EPUB piece, identified by its CFI and a cached
/// UTF-16 offset from the beginning of that piece's source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubLocation {
    source_utf16_offset: usize,
    cfi: EpubCfi,
}

impl EpubLocation {
    pub(super) fn from_path(source_utf16_offset: usize, cfi: CfiPath) -> Self {
        Self {
            source_utf16_offset,
            cfi: EpubCfi::Point(cfi),
        }
    }

    /// Whether both locations belong to the same extracted spine occurrence.
    pub(super) fn same_source_piece(&self, other: &Self) -> bool {
        match (&self.cfi, &other.cfi) {
            (EpubCfi::Point(left), EpubCfi::Point(right)) => {
                left.package_steps == right.package_steps
            }
            (EpubCfi::Range(left), EpubCfi::Range(right)) => {
                left.parent.package_steps == right.parent.package_steps
            }
            _ => false,
        }
    }
}

impl Ord for EpubLocation {
    /// Orders locations within one extracted piece by their local UTF-16 offset,
    /// using the point CFI path as a deterministic tie-break for shared
    /// boundaries.
    ///
    /// This is only a valid document order under the invariants of our
    /// extraction:
    /// - Both locations belong to the same extracted piece.
    /// - `source_utf16_offset` is assigned monotonically in that piece.
    /// - CFI paths use the EPUB CFI child-element and character-chunk numbering
    ///   in document order for this extractor.
    /// - Point CFIs have package steps followed by content steps and, for text
    ///   locations, a UTF-16 character offset.
    /// - Equal offsets represent shared source boundaries or the same CFI point.
    ///
    /// The tie-break compares step indices before assertions; assertions only
    /// refine otherwise-equal paths so this ordering remains consistent with
    /// equality. It is not a general implementation of all EPUB CFI sorting
    /// rules: ranges, temporal/spatial offsets, virtual steps, side bias, and
    /// CFIs from different publications or extraction conventions are outside
    /// its contract.
    fn cmp(&self, other: &Self) -> Ordering {
        self.source_utf16_offset
            .cmp(&other.source_utf16_offset)
            .then_with(|| compare_cfi(&self.cfi, &other.cfi))
    }
}

impl PartialOrd for EpubLocation {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_cfi(left: &EpubCfi, right: &EpubCfi) -> Ordering {
    match (left, right) {
        (EpubCfi::Point(left), EpubCfi::Point(right)) => compare_path(left, right),
        (EpubCfi::Range(left), EpubCfi::Range(right)) => compare_path(&left.parent, &right.parent)
            .then_with(|| compare_local_path(&left.start, &right.start))
            .then_with(|| compare_local_path(&left.end, &right.end)),
        (EpubCfi::Point(_), EpubCfi::Range(_)) => Ordering::Less,
        (EpubCfi::Range(_), EpubCfi::Point(_)) => Ordering::Greater,
    }
}

fn compare_path(left: &CfiPath, right: &CfiPath) -> Ordering {
    compare_steps(&left.package_steps, &right.package_steps)
        .then_with(|| compare_steps(&left.content_steps, &right.content_steps))
        .then_with(|| compare_offset(&left.offset, &right.offset))
}

fn compare_local_path(left: &cfi::LocalPath, right: &cfi::LocalPath) -> Ordering {
    compare_steps(&left.steps, &right.steps)
        .then_with(|| compare_offset(&left.offset, &right.offset))
}

fn compare_steps(left: &[cfi::Step], right: &[cfi::Step]) -> Ordering {
    for (left, right) in left.iter().zip(right) {
        let ordering = left
            .index
            .cmp(&right.index)
            .then_with(|| compare_id_assertion(&left.id_assertion, &right.id_assertion));
        if ordering != Ordering::Equal {
            return ordering;
        }
    }
    left.len().cmp(&right.len())
}

fn compare_id_assertion(
    left: &Option<cfi::IdAssertion>,
    right: &Option<cfi::IdAssertion>,
) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(left), Some(right)) => left.id.cmp(&right.id),
    }
}

fn compare_offset(left: &Option<cfi::Offset>, right: &Option<cfi::Offset>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (
            Some(cfi::Offset::Character {
                utf16_offset: left_offset,
                text_assertion: left_assertion,
            }),
            Some(cfi::Offset::Character {
                utf16_offset: right_offset,
                text_assertion: right_assertion,
            }),
        ) => left_offset
            .cmp(right_offset)
            .then_with(|| compare_text_assertion(left_assertion, right_assertion)),
    }
}

fn compare_text_assertion(
    left: &Option<cfi::TextAssertion>,
    right: &Option<cfi::TextAssertion>,
) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(left), Some(right)) => compare_optional_string(&left.before, &right.before)
            .then_with(|| compare_optional_string(&left.after, &right.after)),
    }
}

fn compare_optional_string(left: &Option<String>, right: &Option<String>) -> Ordering {
    match (left, right) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(left), Some(right)) => left.cmp(right),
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

    /// Reads package metadata and extracts each XHTML body in spine order as
    /// its own piece, mapping its plaintext back to source locations local to
    /// that piece.
    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        let (mut archive, metadata) = Archive::open(&self.bytes)?;
        let mut pieces = Vec::new();
        archive.for_each_xhtml_body(|_, base_cfi, body| {
            let mut extracted = ExtractedText::default();
            extracted.push_body(base_cfi, body)?;
            let (plaintext, source_map) = extracted.finish();
            pieces.push(ExtractedPiece::new(plaintext, source_map));
            Ok(())
        })?;

        Ok(ExtractedDocument::from_pieces(metadata, pieces))
    }

    /// Counts the UTF-16 code units occupied by a decoded character.
    fn source_char_width(character: char) -> usize {
        character.len_utf16()
    }

    /// Measures a forward UTF-16 distance within one extracted piece.
    fn source_distance(start: &EpubLocation, end: &EpubLocation) -> Option<usize> {
        if !start.same_source_piece(end) {
            return None;
        }
        end.source_utf16_offset
            .checked_sub(start.source_utf16_offset)
    }

    /// Adds a UTF-16 distance to a source location within one extracted piece.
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
            source_utf16_offset: start.source_utf16_offset.checked_add(distance)?,
            cfi,
        })
    }
}
