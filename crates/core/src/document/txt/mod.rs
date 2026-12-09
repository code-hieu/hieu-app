use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, SourceMap, TextOffset};

#[cfg(test)]
mod tests;

pub struct TxtDocument {
    text: String,
}

impl TxtDocument {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

impl Document for TxtDocument {
    type SourceLocation = TextOffset;
    type Error = MapRunError;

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
            word_boundaries: Default::default(),
            sentence_boundaries: Default::default(),
        })
    }

    fn source_char_width(character: char) -> usize {
        character.len_utf8()
    }

    fn source_distance(start: &TextOffset, end: &TextOffset) -> Option<usize> {
        usize::try_from(end.0.checked_sub(start.0)?).ok()
    }

    fn advance_source(start: &TextOffset, distance: usize) -> Option<TextOffset> {
        start
            .0
            .checked_add(u64::try_from(distance).ok()?)
            .map(TextOffset)
    }
}
