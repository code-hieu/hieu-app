use std::{collections::BTreeSet, range::Range};

use source_map::SourceMap;

mod epub;
mod source_map;
mod txt;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextOffset(u64);

type TextSpan = Range<TextOffset>;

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

pub struct ExtractedDocument<D: Document> {
    metadata: DocumentMetadata,
    plaintext: String,
    source_map: SourceMap<D>,
    word_boundaries: BTreeSet<TextSpan>,
    sentence_boundaries: BTreeSet<TextSpan>,
}

pub struct DocumentMetadata {
    title: Option<String>,
    author: Option<String>,
    language: Option<LanguageTag>,
}

pub enum LanguageTag {}
