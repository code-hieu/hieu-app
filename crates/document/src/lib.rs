//! Document extraction, source mapping, and segmentation for Hieu.

use std::{range::Range, str::FromStr};

use source_map::SourceMap;

pub mod anchor;

mod epub;
mod segmentation;
mod selection;
mod source_map;
mod txt;

pub use selection::Selection;
pub use txt::TxtDocument;

#[cfg(test)]
mod tests;

/// A UTF-8 byte offset within one extracted piece's plaintext.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextOffset(u64);

impl TextOffset {
    pub fn new(offset: u64) -> Self {
        Self(offset)
    }
}

type TextSpan = Range<TextOffset>;
type SourceSpan<D> = Range<<D as Document>::SourceLocation>;

pub trait Document: Sized {
    type SourceLocation: Clone + Eq + Ord;
    type Error;

    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error>;

    /// Returns the width of a character in the source's offset units.
    /// ASCII characters occupy one unit.
    fn source_char_width(character: char) -> usize;

    /// Returns the forward distance between locations in the same contiguous source region.
    fn source_distance(start: &Self::SourceLocation, end: &Self::SourceLocation) -> Option<usize>;

    /// Advances within the same source region, returning `None` on overflow.
    fn advance_source(
        start: &Self::SourceLocation,
        distance: usize,
    ) -> Option<Self::SourceLocation>;
}

/// Identifies one extracted piece by its position in document order.
///
/// A piece identifier is valid only for the extracted document that produced it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PieceId(usize);

impl PieceId {
    /// Creates an identifier for the piece at `index`.
    pub const fn new(index: usize) -> Self {
        Self(index)
    }

    /// Returns the zero-based position of the piece in document order.
    pub const fn index(self) -> usize {
        self.0
    }
}

/// One independently extracted and mapped piece of a document.
pub struct ExtractedPiece<D: Document> {
    text: String,
    source_map: SourceMap<D>,
}

impl<D: Document> ExtractedPiece<D> {
    /// Builds an extracted piece from its plaintext and source map.
    pub(crate) fn new(text: String, source_map: SourceMap<D>) -> Self {
        Self { text, source_map }
    }

    /// The piece's extracted plaintext.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The mapping between this piece's plaintext and source coordinates.
    pub fn source_map(&self) -> &SourceMap<D> {
        &self.source_map
    }
}

/// Extracted document metadata and its independently mapped pieces in order.
///
/// Text offsets, source locations, segmentation spans, and selections all use
/// coordinates local to one piece.
pub struct ExtractedDocument<D: Document> {
    metadata: DocumentMetadata,
    pieces: Vec<ExtractedPiece<D>>,
}

impl<D: Document> ExtractedDocument<D> {
    /// Builds a document from its metadata and ordered extracted pieces.
    pub(crate) fn from_pieces(metadata: DocumentMetadata, pieces: Vec<ExtractedPiece<D>>) -> Self {
        Self { metadata, pieces }
    }

    /// Builds a document whose extraction is represented by one piece.
    pub(crate) fn from_single_piece(
        metadata: DocumentMetadata,
        text: String,
        source_map: SourceMap<D>,
    ) -> Self {
        Self::from_pieces(metadata, vec![ExtractedPiece::new(text, source_map)])
    }

    /// The document's metadata.
    pub fn metadata(&self) -> &DocumentMetadata {
        &self.metadata
    }

    /// Returns the piece with the given identifier, if it belongs to this document.
    pub fn piece(&self, id: PieceId) -> Option<&ExtractedPiece<D>> {
        self.pieces.get(id.index())
    }

    /// Iterates over pieces in document order.
    pub fn pieces(&self) -> impl Iterator<Item = (PieceId, &ExtractedPiece<D>)> {
        self.pieces
            .iter()
            .enumerate()
            .map(|(index, piece)| (PieceId(index), piece))
    }
}

pub struct DocumentMetadata {
    title: Option<String>,
    author: Option<String>,
    language: Option<LanguageTag>,
}

/// A language tag validated against the IANA registry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageTag(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid language tag")]
pub struct InvalidLanguageTag;

impl LanguageTag {
    /// The tag for an undetermined or unknown language.
    pub fn und() -> Self {
        Self("und".to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for LanguageTag {
    type Err = InvalidLanguageTag;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        let parsed = language_tags::LanguageTag::parse(tag).map_err(|_| InvalidLanguageTag)?;
        parsed.validate().map_err(|_| InvalidLanguageTag)?;
        // ICU supplies the canonical stored form used by segmentation.
        let locale = parsed
            .as_str()
            .parse::<icu::locale::Locale>()
            .map_err(|_| InvalidLanguageTag)?;
        Ok(Self(locale.to_string()))
    }
}
