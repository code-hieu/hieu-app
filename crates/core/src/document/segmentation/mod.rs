use icu::{
    locale::{LanguageIdentifier, Locale},
    segmenter::{
        SentenceSegmenter, WordSegmenter,
        options::{SentenceBreakOptions, WordBreakOptions},
    },
};

use super::{Document, ExtractedDocument, LanguageTag, TextOffset, TextSpan};

#[cfg(test)]
mod tests;

pub struct SegmentedDocument<D: Document> {
    extracted_document: ExtractedDocument<D>,
    word_boundaries: Vec<TextSpan>,
    sentence_boundaries: Vec<TextSpan>,
}

impl<D: Document> SegmentedDocument<D> {
    pub fn extracted_document(&self) -> &ExtractedDocument<D> {
        &self.extracted_document
    }

    pub fn word_boundaries(&self) -> &[TextSpan] {
        &self.word_boundaries
    }

    pub fn sentence_boundaries(&self) -> &[TextSpan] {
        &self.sentence_boundaries
    }
}

impl<D: Document> ExtractedDocument<D> {
    /// Segments the plaintext using the caller's explicit language choice.
    /// `None` uses ICU's `und` locale regardless of document metadata.
    pub fn segment(self, language: Option<LanguageTag>) -> SegmentedDocument<D> {
        let locale = language.map(|tag| {
            tag.0
                .parse::<Locale>()
                .expect("LanguageTag contains a validated locale")
                .id
        });
        let word_boundaries =
            segment_spans(&self.plaintext, locale.as_ref(), WORD_OVERRIDES, icu_words);
        let sentence_boundaries = segment_spans(
            &self.plaintext,
            locale.as_ref(),
            SENTENCE_OVERRIDES,
            icu_sentences,
        );
        SegmentedDocument {
            extracted_document: self,
            word_boundaries,
            sentence_boundaries,
        }
    }
}

/// Returns sorted, non-overlapping spans in UTF-8 byte offsets.
type Segmenter = fn(&str, &LanguageIdentifier) -> Vec<TextSpan>;

const WORD_OVERRIDES: &[(&str, Segmenter)] = &[];
const SENTENCE_OVERRIDES: &[(&str, Segmenter)] = &[];

fn segment_spans(
    text: &str,
    locale: Option<&LanguageIdentifier>,
    overrides: &[(&str, Segmenter)],
    default: Segmenter,
) -> Vec<TextSpan> {
    let Some(locale) = locale else {
        return default(text, &LanguageIdentifier::UNKNOWN);
    };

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

fn text_span(start: usize, end: usize) -> TextSpan {
    (TextOffset(start as u64)..TextOffset(end as u64)).into()
}
