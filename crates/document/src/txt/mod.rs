//! Extracts plain text without changing its bytes or source coordinates.

use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, SourceMap, TextOffset};

#[cfg(test)]
mod tests;

/// Owned UTF-8 text whose source locations are byte offsets into that text.
pub struct TxtDocument {
    text: String,
}

impl TxtDocument {
    /// Stores the supplied text as-is, including line endings and any BOM.
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

impl Document for TxtDocument {
    type SourceLocation = TextOffset;
    type Error = MapRunError;

    /// Returns unchanged text, no metadata, and one mapped run from byte zero
    /// when the text is nonempty.
    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        let mut source_map = SourceMap::empty();
        if !self.text.is_empty() {
            source_map.map_run(TextOffset(0), TextOffset(0), &self.text)?;
        }

        Ok(ExtractedDocument {
            metadata: DocumentMetadata {
                title: None,
                author: None,
                language: None,
            },
            plaintext: self.text.clone(),
            source_map,
        })
    }

    /// Counts the UTF-8 bytes occupied by a character.
    fn source_char_width(character: char) -> usize {
        character.len_utf8()
    }

    /// Measures the forward byte distance, returning `None` if reversed or
    /// too large for `usize`.
    fn source_distance(start: &TextOffset, end: &TextOffset) -> Option<usize> {
        usize::try_from(end.0.checked_sub(start.0)?).ok()
    }

    /// Adds a byte distance, checking for overflow without inspecting the text.
    fn advance_source(start: &TextOffset, distance: usize) -> Option<TextOffset> {
        start
            .0
            .checked_add(u64::try_from(distance).ok()?)
            .map(TextOffset)
    }
}
