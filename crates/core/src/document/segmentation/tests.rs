use crate::document::txt::TxtDocument;

use super::{Document, LanguageIdentifier, LanguageTag, TextOffset, segment_spans, text_span};

#[test]
fn segments_plaintext_into_utf8_word_and_sentence_spans() {
    let plaintext = "  Café!  Next…  ";
    let extracted = TxtDocument::new(plaintext).extract().unwrap();
    let segmented = extracted.segment(Some("fr-CA".parse().unwrap()));

    assert_eq!(
        segmented.word_boundaries(),
        &[text_span(2, 7), text_span(10, 14)]
    );
    assert_eq!(
        segmented.sentence_boundaries(),
        &[text_span(2, 8), text_span(10, 17)]
    );
    let extracted = segmented.extracted_document();
    assert_eq!(extracted.plaintext, plaintext);
    let offset = TextOffset(7);
    assert_eq!(
        extracted.source_map.get_text_offsets(offset),
        (Some(offset), Some(offset))
    );
}

#[test]
fn unknown_language_matches_explicit_und_and_ignores_metadata() {
    let text = "こんにちは世界。";
    let mut extracted = TxtDocument::new(text).extract().unwrap();
    extracted.metadata.language = Some("fr".parse().unwrap());
    let unknown = extracted.segment(None);
    let explicit = TxtDocument::new(text)
        .extract()
        .unwrap()
        .segment(Some("und".parse().unwrap()));

    assert_eq!(unknown.word_boundaries(), explicit.word_boundaries());
    assert_eq!(
        unknown.sentence_boundaries(),
        explicit.sentence_boundaries()
    );
}

#[test]
fn returns_no_spans_for_empty_or_whitespace_only_text() {
    for text in ["", " \n\t\u{a0}"] {
        let segmented = TxtDocument::new(text).extract().unwrap().segment(None);
        assert!(segmented.word_boundaries().is_empty());
        assert!(segmented.sentence_boundaries().is_empty());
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
    ] {
        let locale = tag.parse().unwrap();
        assert_eq!(
            segment_spans("ab", Some(&locale), overrides, fallback),
            expected
        );
    }
    let unknown = |_: &str, locale: &LanguageIdentifier| {
        assert_eq!(locale, &LanguageIdentifier::UNKNOWN);
        vec![]
    };
    assert!(segment_spans("ab", None, overrides, unknown).is_empty());
}

#[test]
fn language_tags_are_validated_and_normalized() {
    let tag: LanguageTag = "FR-ca".parse().unwrap();
    assert_eq!(tag, "fr-CA".parse().unwrap());
    assert!("not a tag".parse::<LanguageTag>().is_err());
}
