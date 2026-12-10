use std::collections::BTreeSet;

use crate::document::{Document, ExtractedDocument, LanguageTag, TextSpan};

#[cfg(test)]
mod tests;

pub struct SegmentedDocument<D: Document> {
    extracted_document: ExtractedDocument<D>,
    word_boundaries: BTreeSet<TextSpan>,
    sentence_boundaries: BTreeSet<TextSpan>,
}

impl<D: Document> ExtractedDocument<D> {
    pub fn segment(self, language: LanguageTag) -> Self {
        // Use the `icu` crate to derive boundaries. For now we will
        // do it the same way for all languages, but the `language` 
        // arg can be used to switch to other segementation algorithms
        // per-language if ICU doesn't work well for some languages.
        todo!()
    }
}
