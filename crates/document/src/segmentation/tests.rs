use proptest::prelude::*;

use crate::{PieceId, tests::txt_pieces};

const PIECE: PieceId = PieceId::new(0);
use crate::txt::TxtDocument;

use super::{Document, LanguageIdentifier, LanguageTag, TextOffset, segment_spans, text_span};

#[test]
fn segments_plaintext_into_utf8_word_and_sentence_spans() {
    let plaintext = "  Café!  Next…  ";
    let extracted = TxtDocument::new(plaintext).extract().unwrap();
    let segmented = extracted.segment(Some("fr-CA".parse().unwrap()));

    assert_eq!(
        segmented.word_boundaries(PIECE).unwrap(),
        &[text_span(2, 7), text_span(10, 14)]
    );
    assert_eq!(
        segmented.sentence_boundaries(PIECE).unwrap(),
        &[text_span(2, 8), text_span(10, 17)]
    );
    let extracted = segmented.extracted_document();
    let piece = extracted.piece(PieceId::new(0)).unwrap();
    assert_eq!(piece.text(), plaintext);
    let offset = TextOffset(7);
    assert_eq!(
        piece.source_map().get_text_offsets(offset),
        (Some(offset), Some(offset))
    );
}

#[test]
fn segments_each_piece_in_its_own_coordinates() {
    let document = txt_pieces(&["One two.", "Trois quatre."]).segment(None);
    let first = PieceId::new(0);
    let second = PieceId::new(1);

    assert_eq!(
        document.word_boundaries(first).unwrap(),
        &[text_span(0, 3), text_span(4, 7)]
    );
    assert_eq!(
        document.sentence_boundaries(first),
        Some([text_span(0, 8)].as_slice())
    );
    assert_eq!(
        document.word_boundaries(second).unwrap(),
        &[text_span(0, 5), text_span(6, 12)]
    );
    assert_eq!(
        document.sentence_boundaries(second),
        Some([text_span(0, 13)].as_slice())
    );
    assert!(document.word_boundaries(PieceId::new(2)).is_none());
    assert!(document.sentence_boundaries(PieceId::new(2)).is_none());
}

#[test]
fn empty_piece_has_empty_segmentation() {
    let document = txt_pieces(&["", "Text."]).segment(None);
    let empty = PieceId::new(0);

    assert_eq!(document.word_boundaries(empty), Some([].as_slice()));
    assert_eq!(document.sentence_boundaries(empty), Some([].as_slice()));
    assert!(
        !document
            .word_boundaries(PieceId::new(1))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn metadata_language_is_used_without_an_override() {
    let text = "こんにちは世界。";
    let mut extracted = TxtDocument::new(text).extract().unwrap();
    let metadata_language: LanguageTag = "fr".parse().unwrap();
    extracted.metadata.language = Some(metadata_language.clone());
    let from_metadata = extracted.segment(None);
    let explicit = TxtDocument::new(text)
        .extract()
        .unwrap()
        .segment(Some(metadata_language));

    assert_eq!(
        from_metadata.word_boundaries(PIECE).unwrap(),
        explicit.word_boundaries(PIECE).unwrap()
    );
    assert_eq!(
        from_metadata.sentence_boundaries(PIECE).unwrap(),
        explicit.sentence_boundaries(PIECE).unwrap()
    );
}

#[test]
fn explicit_unknown_language_overrides_metadata() {
    let text = "こんにちは世界。";
    let mut extracted = TxtDocument::new(text).extract().unwrap();
    extracted.metadata.language = Some("fr".parse().unwrap());
    let unknown = extracted.segment(Some(LanguageTag::und()));
    let explicit = TxtDocument::new(text)
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));

    assert_eq!(
        unknown.word_boundaries(PIECE).unwrap(),
        explicit.word_boundaries(PIECE).unwrap()
    );
    assert_eq!(
        unknown.sentence_boundaries(PIECE).unwrap(),
        explicit.sentence_boundaries(PIECE).unwrap()
    );
}

#[test]
fn missing_metadata_falls_back_to_und() {
    let text = "こんにちは世界。";
    let from_missing = TxtDocument::new(text).extract().unwrap().segment(None);
    let explicit = TxtDocument::new(text)
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));

    assert_eq!(
        from_missing.word_boundaries(PIECE).unwrap(),
        explicit.word_boundaries(PIECE).unwrap()
    );
    assert_eq!(
        from_missing.sentence_boundaries(PIECE).unwrap(),
        explicit.sentence_boundaries(PIECE).unwrap()
    );
}

#[test]
fn returns_no_spans_for_empty_or_whitespace_only_text() {
    for text in ["", " \n\t\u{a0}"] {
        let segmented = TxtDocument::new(text).extract().unwrap().segment(None);
        assert!(segmented.word_boundaries(PIECE).unwrap().is_empty());
        assert!(segmented.sentence_boundaries(PIECE).unwrap().is_empty());
    }
}

#[test]
fn language_dispatch_prefers_specific_then_base_overrides() {
    let fallback = |_: &str, _: &LanguageIdentifier| vec![];
    let base = |_: &str, _: &LanguageIdentifier| vec![text_span(0, 1)];
    let specific = |_: &str, _: &LanguageIdentifier| vec![text_span(0, 2)];
    let overrides: &[(&str, super::Segmenter)] =
        &[("zh", base), ("zh-Hant", specific), ("und", base)];

    for (tag, expected) in [
        ("zh-Hant", vec![text_span(0, 2)]),
        ("zh-Hans", vec![text_span(0, 1)]),
        ("fr", vec![]),
        ("und", vec![text_span(0, 1)]),
    ] {
        let locale = tag.parse().unwrap();
        assert_eq!(segment_spans("ab", &locale, overrides, fallback), expected);
    }
}

#[test]
fn language_tags_are_validated_and_normalized() {
    let tag: LanguageTag = "FR-ca".parse().unwrap();
    assert_eq!(tag, "fr-CA".parse().unwrap());
    assert_eq!(LanguageTag::und().as_str(), "und");

    assert!("not a tag".parse::<LanguageTag>().is_err());
    assert!("zz".parse::<LanguageTag>().is_err());
}

/// Builds text from arbitrary Unicode scalars and common segmentation cases,
/// including multiple scripts, emoji, combining marks, and whitespace.
fn unicode_text() -> impl Strategy<Value = String> {
    let chunk = prop_oneof![
        any::<char>().prop_map(|character| character.to_string()),
        proptest::sample::select(vec![
            "word",
            "café",
            "e\u{0301}",
            "👩‍🔬",
            "こんにちは世界",
            "ภาษาไทย",
            "你好",
            "مرحبا",
            "\r\n",
            "\u{a0}",
            " ",
            "。",
            "!",
        ])
        .prop_map(str::to_owned),
    ];
    proptest::collection::vec(chunk, 0..=20).prop_map(|chunks| chunks.concat())
}

/// Samples validated language tags across scripts, including region and script subtags.
fn language_tag() -> impl Strategy<Value = LanguageTag> {
    proptest::sample::select(vec!["en", "fr-CA", "ja", "th", "zh-Hant", "ar"])
        .prop_map(|tag| tag.parse().unwrap())
}

/// Builds punctuated Unicode text with optional whitespace before, between,
/// and after the generated chunks. Includes whitespace-only and empty inputs.
fn whitespace_padded_sentences() -> impl Strategy<Value = String> {
    let whitespace = proptest::collection::vec(
        proptest::sample::select(vec![
            ' ', '\t', '\n', '\r', '\u{85}', '\u{a0}', '\u{2003}', '\u{2029}',
        ]),
        0..=4,
    )
    .prop_map(|characters| characters.into_iter().collect::<String>());
    let sentence = (
        unicode_text(),
        proptest::sample::select(vec!['.', '!', '?', '。', '؟']),
        whitespace.clone(),
    );
    (
        whitespace.clone(),
        proptest::collection::vec(sentence, 0..=4),
        whitespace,
    )
        .prop_map(|(mut text, sentences, trailing)| {
            for (body, punctuation, separator) in sentences {
                text.push_str(&body);
                text.push(punctuation);
                text.push_str(&separator);
            }
            text.push_str(&trailing);
            text
        })
}

proptest! {
    /// Word and sentence spans are nonempty, ordered, non-overlapping UTF-8
    /// slices of the input for all generated text and language hints.
    #[test]
    fn spans_are_ordered_nonoverlapping_utf8_slices(
        text in unicode_text(),
        language in language_tag(),
    ) {
        let segmented = TxtDocument::new(text.as_str()).extract().unwrap().segment(Some(language));

        for (kind, spans) in [
            ("word", segmented.word_boundaries(PIECE).unwrap()),
            ("sentence", segmented.sentence_boundaries(PIECE).unwrap()),
        ] {
            let mut previous_end = 0;
            for span in spans {
                let start = span.start.0;
                let end = span.end.0;
                prop_assert!(start < end, "empty or reversed {} span {:?}", kind, span);
                prop_assert!(start >= previous_end, "out-of-order or overlapping {} span {:?}", kind, span);
                prop_assert!(
                    end <= text.len() as u64 && text.get(start as usize..end as usize).is_some(),
                    "invalid UTF-8 {} span {:?}", kind, span,
                );
                previous_end = end;
            }
        }
    }

    /// Sentence spans trim Unicode whitespace at both edges while covering
    /// every non-whitespace character.
    #[test]
    fn sentences_cover_non_whitespace_and_trim_their_edges(
        text in whitespace_padded_sentences(),
        language in language_tag(),
    ) {
        let segmented = TxtDocument::new(text.as_str()).extract().unwrap().segment(Some(language));
        let spans = segmented.sentence_boundaries(PIECE).unwrap();

        for span in spans {
            let sentence = &text[span.start.0 as usize..span.end.0 as usize];
            prop_assert!(!sentence.is_empty(), "empty sentence at {:?}", span);
            prop_assert!(!sentence.starts_with(char::is_whitespace), "leading whitespace at {:?}", span);
            prop_assert!(!sentence.ends_with(char::is_whitespace), "trailing whitespace at {:?}", span);
        }
        for (start, character) in text.char_indices().filter(|&(_, ch)| !ch.is_whitespace()) {
            let end = start + character.len_utf8();
            prop_assert!(
                spans.iter().any(|span| span.start.0 <= start as u64 && span.end.0 >= end as u64),
                "no sentence covers {:?} at byte {}", character, start,
            );
        }
    }

    /// An explicit language override ignores document metadata.
    #[test]
    fn segmentation_uses_the_caller_language_instead_of_metadata(
        text in unicode_text(),
        language in language_tag(),
        metadata_language in language_tag(),
    ) {
        let document = TxtDocument::new(text.as_str());
        let original = document.extract().unwrap().segment(Some(language.clone()));
        let mut with_metadata = document.extract().unwrap();
        with_metadata.metadata.language = Some(metadata_language);
        let with_metadata = with_metadata.segment(Some(language));

        prop_assert_eq!(original.word_boundaries(PIECE).unwrap(), with_metadata.word_boundaries(PIECE).unwrap());
        prop_assert_eq!(original.sentence_boundaries(PIECE).unwrap(), with_metadata.sentence_boundaries(PIECE).unwrap());
    }

    /// With no override, segmentation uses the metadata language.
    #[test]
    fn segmentation_uses_metadata_when_no_override_is_given(
        text in unicode_text(),
        metadata_language in language_tag(),
    ) {
        let document = TxtDocument::new(text.as_str());
        let explicit = document.extract().unwrap().segment(Some(metadata_language.clone()));
        let mut with_metadata = document.extract().unwrap();
        with_metadata.metadata.language = Some(metadata_language);
        let from_metadata = with_metadata.segment(None);

        prop_assert_eq!(explicit.word_boundaries(PIECE).unwrap(), from_metadata.word_boundaries(PIECE).unwrap());
        prop_assert_eq!(explicit.sentence_boundaries(PIECE).unwrap(), from_metadata.sentence_boundaries(PIECE).unwrap());
    }
}
