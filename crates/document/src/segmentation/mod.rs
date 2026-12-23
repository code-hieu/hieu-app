//! Finds word and sentence spans in extracted plaintext using ICU.

use icu::{
    locale::{LanguageIdentifier, Locale},
    segmenter::{
        SentenceSegmenter, WordSegmenter,
        options::{SentenceBreakOptions, WordBreakOptions},
    },
};

use super::{Document, ExtractedDocument, LanguageTag, PieceId, TextOffset, TextSpan};

#[cfg(test)]
mod tests;

/// One piece's sorted, non-overlapping UTF-8 byte spans for words and sentences.
struct PieceSegmentation {
    word_boundaries: Vec<TextSpan>,
    sentence_boundaries: Vec<TextSpan>,
}

/// An extracted document with word and sentence spans stored separately for
/// each piece.
pub struct SegmentedDocument<D: Document> {
    extracted_document: ExtractedDocument<D>,
    piece_segmentations: Vec<PieceSegmentation>,
}

impl<D: Document> SegmentedDocument<D> {
    /// Borrows the original extraction, including metadata and source maps.
    pub fn extracted_document(&self) -> &ExtractedDocument<D> {
        &self.extracted_document
    }

    /// Returns word-like spans in a piece's plaintext order, omitting
    /// standalone punctuation and whitespace.
    pub fn word_boundaries(&self, piece: PieceId) -> Option<&[TextSpan]> {
        self.piece_segmentation(piece)
            .map(|segmentation| segmentation.word_boundaries.as_slice())
    }

    /// Returns nonempty sentence spans in a piece's plaintext order, excluding
    /// leading and trailing whitespace.
    pub fn sentence_boundaries(&self, piece: PieceId) -> Option<&[TextSpan]> {
        self.piece_segmentation(piece)
            .map(|segmentation| segmentation.sentence_boundaries.as_slice())
    }

    fn piece_segmentation(&self, piece: PieceId) -> Option<&PieceSegmentation> {
        self.piece_segmentations.get(piece.index())
    }
}

impl<D: Document> ExtractedDocument<D> {
    /// Segments each piece's plaintext using the caller's language override,
    /// or the document metadata language when no override is provided.
    ///
    /// Passing `Some` overrides metadata, including an explicit
    /// [`LanguageTag::und`]. `None` uses the metadata language when present
    /// and otherwise falls back to [`LanguageTag::und`].
    pub fn segment(self, language: Option<LanguageTag>) -> SegmentedDocument<D> {
        let language = language
            .or_else(|| self.metadata.language.clone())
            .unwrap_or_else(LanguageTag::und);
        let locale = language
            .0
            .parse::<Locale>()
            .expect("LanguageTag contains a validated locale")
            .id;
        let piece_segmentations = self
            .pieces()
            .map(|(_, piece)| PieceSegmentation {
                word_boundaries: segment_spans(piece.text(), &locale, WORD_OVERRIDES, icu_words),
                sentence_boundaries: segment_spans(
                    piece.text(),
                    &locale,
                    SENTENCE_OVERRIDES,
                    icu_sentences,
                ),
            })
            .collect();
        SegmentedDocument {
            extracted_document: self,
            piece_segmentations,
        }
    }
}

/// Segments text for a language into sorted, non-overlapping UTF-8 byte spans.
type Segmenter = fn(&str, &LanguageIdentifier) -> Vec<TextSpan>;

const WORD_OVERRIDES: &[(&str, Segmenter)] = &[];
const SENTENCE_OVERRIDES: &[(&str, Segmenter)] = &[];

/// Uses the full language identifier override first, then a base-language
/// override, then the default.
fn segment_spans(
    text: &str,
    locale: &LanguageIdentifier,
    overrides: &[(&str, Segmenter)],
    default: Segmenter,
) -> Vec<TextSpan> {
    let identifier = locale.to_string();
    let segmenter = overrides
        .iter()
        .find(|(tag, _)| *tag == identifier)
        .or_else(|| {
            overrides
                .iter()
                .find(|(tag, _)| *tag == locale.language.as_str())
        })
        .map_or(default, |&(_, segmenter)| segmenter);
    segmenter(text, locale)
}

/// Keeps ICU breaks classified as word-like, including numbers. Falls back
/// to ICU's default options if the requested options cannot be loaded.
fn icu_words(text: &str, locale: &LanguageIdentifier) -> Vec<TextSpan> {
    let mut options = WordBreakOptions::default();
    options.content_locale = Some(locale);
    let segmenter = WordSegmenter::try_new_auto(options)
        .unwrap_or_else(|_| WordSegmenter::new_auto(Default::default()).static_to_owned());
    let mut breaks = segmenter
        .as_borrowed()
        .segment_str(text)
        .iter_with_word_type();
    let mut start = breaks.next().map_or(0, |(offset, _)| offset);
    let mut spans = Vec::new();
    for (end, word_type) in breaks {
        if word_type.is_word_like() {
            spans.push(text_span(start, end));
        }
        start = end;
    }
    spans
}

/// Trims whitespace from each ICU sentence and discards empty spans. Falls
/// back to ICU's default options if the requested options cannot be loaded.
fn icu_sentences(text: &str, locale: &LanguageIdentifier) -> Vec<TextSpan> {
    let mut options = SentenceBreakOptions::default();
    options.content_locale = Some(locale);
    let segmenter = SentenceSegmenter::try_new(options)
        .unwrap_or_else(|_| SentenceSegmenter::new(Default::default()).static_to_owned());
    let mut breaks = segmenter.as_borrowed().segment_str(text);
    let mut start = breaks.next().unwrap_or(0);
    let mut spans = Vec::new();
    for end in breaks {
        let sentence = &text[start..end];
        let trimmed = sentence.trim_start();
        let trimmed_start = end - trimmed.len();
        let trimmed = trimmed.trim_end();
        if !trimmed.is_empty() {
            spans.push(text_span(trimmed_start, trimmed_start + trimmed.len()));
        }
        start = end;
    }
    spans
}

/// Wraps a pair of byte offsets as a half-open plaintext span.
fn text_span(start: usize, end: usize) -> TextSpan {
    (TextOffset(start as u64)..TextOffset(end as u64)).into()
}
