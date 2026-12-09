use std::{
    collections::{BTreeMap, BTreeSet},
    marker::PhantomData,
    range::Range,
};

mod epub;
mod txt;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextOffset(u64);

type TextSpan = Range<TextOffset>;

pub trait Document: Sized {
    type SourceLocation: Clone + Eq + Ord;
    type Error;

    fn extract(&self) -> Result<&str, Self::Error>;
}

pub struct ExtractedDocument<D: Document> {
    metadata: DocumentMetadata,
    plaintext: String,
    source_map: SourceMap<D>,
}

pub struct DocumentMetadata {
    title: Option<String>,
    author: Option<String>,
    language: Option<LanguageTag>,
}

pub enum LanguageTag {}

pub struct SourceMap<D: Document> {
    text_to_source: BTreeMap<TextOffset, BTreeSet<D::SourceLocation>>,
    source_to_text: BTreeMap<D::SourceLocation, TextOffset>,
}
impl<D: Document> SourceMap<D> {
    pub fn empty() -> Self {
        Self {
            text_to_source: BTreeMap::new(),
            source_to_text: BTreeMap::new(),
        }
    }

    pub fn map_pair(&mut self, text_offset: TextOffset, source_loc: D::SourceLocation) {
        // The two given locations should be added to both maps. When adding to
        // text_to_source, the source location should be added to the set, not
        // replace what's there
        todo!()
    }

    /// Returns the closest source locations before and after the given text offset.
    pub fn get_source_locations(
        &self,
        text_offset: TextOffset,
    ) -> (Option<D::SourceLocation>, Option<D::SourceLocation>) {
        todo!()
    }

    /// Returns the closest text offsets before and after the given source location.
    pub fn get_text_offsets(
        &self,
        source_loc: D::SourceLocation,
    ) -> (Option<TextOffset>, Option<TextOffset>) {
        todo!()
    }
}
