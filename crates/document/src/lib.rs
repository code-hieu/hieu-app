//! Document extraction, source mapping, and segmentation for Hieu.

use std::{range::Range, str::FromStr};

use source_map::SourceMap;

mod epub;
mod segmentation;
mod selection;
mod source_map;
mod txt;

pub use selection::Selection;
pub use txt::TxtDocument;

#[cfg(test)]
mod tests;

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

pub struct ExtractedDocument<D: Document> {
    metadata: DocumentMetadata,
    plaintext: String,
    source_map: SourceMap<D>,
}
impl<D: Document> ExtractedDocument<D> {
    pub fn source_map(&self) -> &SourceMap<D> {
        &self.source_map
    }
}

pub struct DocumentMetadata {
    title: Option<String>,
    author: Option<String>,
    language: Option<LanguageTag>,
}

/// A validated language tag, independent of the segmentation backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageTag(String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid language tag")]
pub struct InvalidLanguageTag;

impl LanguageTag {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for LanguageTag {
    type Err = InvalidLanguageTag;

    fn from_str(tag: &str) -> Result<Self, Self::Err> {
        let locale = tag
            .parse::<icu::locale::Locale>()
            .map_err(|_| InvalidLanguageTag)?;
        Ok(Self(locale.to_string()))
    }
}
