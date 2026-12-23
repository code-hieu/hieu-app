use std::cmp::Ordering;

use proptest::prelude::*;

use crate::{LanguageTag, txt::TxtDocument};

use super::archive::tests::{book, book_with_metadata, spine_order_book};
use super::cfi::{CfiPath, EpubCfi, IdAssertion, Offset, Step};
use super::{Document, EpubDocument, EpubLocation, TextOffset, XHTML_NS};

/// Builds a synthetic source location for tests that do not depend on the
/// extracted CFI structure.
pub(crate) fn location(spine_index: usize, node: usize, utf16_offset: usize) -> EpubLocation {
    const NODE_STRIDE: usize = 1_000_000;
    EpubLocation {
        document_utf16_offset: node * NODE_STRIDE + utf16_offset,
        cfi: EpubCfi::Point(CfiPath {
            package_steps: vec![Step {
                index: 2 * (spine_index + 1) as u32,
                id_assertion: None,
            }],
            content_steps: vec![Step {
                index: 2 * node as u32 + 1,
                id_assertion: None,
            }],
            offset: Some(Offset::Character {
                utf16_offset: utf16_offset as u32,
                text_assertion: None,
            }),
        }),
    }
}

#[test]
fn separates_chapters_and_maps_their_original_spine_indices() {
    let extracted = EpubDocument::new(spine_order_book()).extract().unwrap();

    assert_eq!(extracted.plaintext, "First\n\nNotes");
    let (before, after) = extracted.source_map.get_source_locations(TextOffset(6));
    assert!(before == Some(location(0, 0, 5)));
    assert!(after == Some(location(2, 0, 0)));
}

#[test]
fn uses_epub_language_metadata_unless_overridden() {
    let zip = book_with_metadata(
        "<dc:language>fr-CA</dc:language>",
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[(
            "OPS/package/main.xhtml",
            b"<html><body>Bonjour le monde.</body></html>",
        )],
    );
    let extracted = EpubDocument::new(zip.clone()).extract().unwrap();
    assert_eq!(extracted.metadata.language, Some("fr-CA".parse().unwrap()));

    let from_metadata = extracted.segment(None);
    let explicit_metadata = EpubDocument::new(zip.clone())
        .extract()
        .unwrap()
        .segment(Some("fr-CA".parse().unwrap()));
    assert_eq!(
        from_metadata.word_boundaries(),
        explicit_metadata.word_boundaries()
    );
    assert_eq!(
        from_metadata.sentence_boundaries(),
        explicit_metadata.sentence_boundaries()
    );

    let overridden = EpubDocument::new(zip)
        .extract()
        .unwrap()
        .segment(Some("en".parse().unwrap()));
    let explicit_override = TxtDocument::new("Bonjour le monde.")
        .extract()
        .unwrap()
        .segment(Some("en".parse().unwrap()));
    assert_eq!(
        overridden.word_boundaries(),
        explicit_override.word_boundaries()
    );
    assert_eq!(
        overridden.sentence_boundaries(),
        explicit_override.sentence_boundaries()
    );
}

/// Samples XHTML-safe text across scripts, including combining marks and
/// a joined emoji sequence.
pub(crate) fn unicode_fragment() -> impl Strategy<Value = &'static str> {
    proptest::sample::select(vec![
        "café",
        "e\u{0301}lan",
        "こんにちは",
        "ภาษาไทย",
        "世界",
        "مرحبا",
        "👩‍🔬",
    ])
}

/// Builds two chapters with inline joins and caller-supplied whitespace.
/// The ZIP entries are written in reverse spine order.
pub(crate) fn book_with_inline_and_chapter_boundaries(
    first: &str,
    second: &str,
    third: &str,
    whitespace: &str,
) -> Vec<u8> {
    let first_chapter = format!(
        r#"<html xmlns="{XHTML_NS}"><body><p><em>Read</em><span> </span><strong>this</strong>{whitespace}{first}.</p></body></html>"#,
    );
    let second_chapter = format!(
        r#"<html xmlns="{XHTML_NS}"><body><p><em>{second}</em>{whitespace}{third}!</p></body></html>"#,
    );
    book(
        r#"<item id="first" href="first.xhtml" media-type="application/xhtml+xml"/>
           <item id="second" href="second.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="first"/><itemref idref="second"/>"#,
        &[
            ("OPS/package/second.xhtml", second_chapter.as_bytes()),
            ("OPS/package/first.xhtml", first_chapter.as_bytes()),
        ],
    )
}

proptest! {
    /// EPUB and plain text yield the same word and sentence spans for the
    /// same plaintext and language. EPUB endpoints map back across inline
    /// joins to the original plaintext byte offsets.
    #[test]
    fn epub_and_txt_agree_on_segmentation_and_epub_endpoints_round_trip(
        first in unicode_fragment(),
        second in unicode_fragment(),
        third in unicode_fragment(),
        whitespace in proptest::sample::select(vec!["  ", "\t ", "\n\t", " \r\n "]),
        language in proptest::sample::select(vec!["en", "fr-CA", "ja", "th", "zh-Hant", "ar"]),
    ) {
        let zip = book_with_inline_and_chapter_boundaries(first, second, third, whitespace);
        let epub = EpubDocument::new(zip).extract().unwrap();
        let expected = format!("Read this {first}.\n\n{second} {third}!");
        prop_assert_eq!(epub.plaintext.as_str(), expected.as_str());
        let txt = TxtDocument::new(epub.plaintext.as_str()).extract().unwrap();
        let language = language.parse::<LanguageTag>().unwrap();
        let epub = epub.segment(Some(language.clone()));
        let txt = txt.segment(Some(language));

        prop_assert_eq!(epub.word_boundaries(), txt.word_boundaries());
        prop_assert_eq!(epub.sentence_boundaries(), txt.sentence_boundaries());

        let map = &epub.extracted_document().source_map;
        let read_end = TextOffset("Read".len() as u64);
        let this_start = TextOffset("Read ".len() as u64);
        prop_assert!(epub.word_boundaries().iter().any(|span| span.end == read_end));
        prop_assert!(epub.word_boundaries().iter().any(|span| span.start == this_start));
        let (read_end_before, read_end_after) = map.get_source_locations(read_end);
        prop_assert!(read_end_before == Some(location(0, 0, 4)));
        prop_assert!(read_end_after == Some(location(0, 1, 0)));
        let (this_start_before, this_start_after) = map.get_source_locations(this_start);
        prop_assert!(this_start_before == Some(location(0, 1, 1)));
        prop_assert!(this_start_after == Some(location(0, 2, 0)));

        for span in epub.word_boundaries().iter().chain(epub.sentence_boundaries()) {
            let (_, start) = map.get_source_locations(span.start);
            let (end, _) = map.get_source_locations(span.end);
            prop_assert!(
                start.is_some() && end.is_some(),
                "missing source endpoint for {:?}", span,
            );
            let (start, end) = (start.unwrap(), end.unwrap());
            prop_assert!(start < end, "source endpoints out of order for {:?}", span);
            prop_assert_eq!(map.get_text_offsets(start), (Some(span.start), Some(span.start)));
            prop_assert_eq!(map.get_text_offsets(end), (Some(span.end), Some(span.end)));
        }
    }
}

fn test_step(index: u32) -> Step {
    Step {
        index,
        id_assertion: None,
    }
}

fn test_step_with_id(index: u32, id: &str) -> Step {
    Step {
        index,
        id_assertion: Some(IdAssertion { id: id.to_owned() }),
    }
}

fn cfi_location(
    package_steps: Vec<Step>,
    content_steps: Vec<Step>,
    utf16_offset: Option<u32>,
    document_utf16_offset: usize,
) -> EpubLocation {
    EpubLocation {
        document_utf16_offset,
        cfi: EpubCfi::Point(CfiPath {
            package_steps,
            content_steps,
            offset: utf16_offset.map(|utf16_offset| Offset::Character {
                utf16_offset,
                text_assertion: None,
            }),
        }),
    }
}

#[test]
fn location_ordering_uses_whole_document_offset_primarily() {
    let earlier = cfi_location(vec![test_step(6)], vec![test_step(4)], Some(99), 10);
    let later = cfi_location(vec![test_step(2)], vec![test_step(2)], Some(0), 11);

    assert!(earlier < later);
    assert!(later > earlier);
}

#[test]
fn location_ordering_breaks_offset_ties_by_cfi_path() {
    let package = vec![test_step(6), test_step(2)];

    let text_before_inline = cfi_location(
        package.clone(),
        vec![test_step(2), test_step(1)],
        Some(5),
        42,
    );
    let text_inside_inline = cfi_location(
        package.clone(),
        vec![test_step(2), test_step(2), test_step(1)],
        Some(0),
        42,
    );
    let text_after_inline = cfi_location(
        package.clone(),
        vec![test_step(2), test_step(3)],
        Some(0),
        42,
    );
    let text_inside_end = cfi_location(
        package.clone(),
        vec![test_step(2), test_step(2), test_step(1)],
        Some(1),
        42,
    );

    assert!(text_before_inline < text_inside_inline);
    assert!(text_inside_end < text_after_inline);
    assert!(text_before_inline < text_after_inline);
}

#[test]
fn location_ordering_compares_package_before_content_steps() {
    let first_spine_later_content = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(4)],
        Some(0),
        7,
    );
    let second_spine_earlier_content = cfi_location(
        vec![test_step(6), test_step(4)],
        vec![test_step(2)],
        Some(0),
        7,
    );

    assert!(first_spine_later_content < second_spine_earlier_content);
}

#[test]
fn location_ordering_handles_prefixes_and_character_offsets() {
    let prefix = cfi_location(vec![test_step(6)], vec![test_step(2)], None, 3);
    let descendant = cfi_location(
        vec![test_step(6)],
        vec![test_step(2), test_step(1)],
        None,
        3,
    );
    let earlier_offset = cfi_location(
        vec![test_step(6)],
        vec![test_step(2), test_step(1)],
        Some(2),
        3,
    );
    let later_offset = cfi_location(
        vec![test_step(6)],
        vec![test_step(2), test_step(1)],
        Some(3),
        3,
    );

    assert!(prefix < descendant);
    assert!(earlier_offset < later_offset);
}

#[test]
fn location_ordering_step_indices_dominate_assertions() {
    let lower_step_with_higher_assertion =
        cfi_location(vec![], vec![test_step_with_id(1, "z")], Some(0), 5);
    let higher_step_with_lower_assertion =
        cfi_location(vec![], vec![test_step_with_id(2, "a")], Some(0), 5);

    assert!(lower_step_with_higher_assertion < higher_step_with_lower_assertion);
}

#[test]
fn location_ordering_is_consistent_with_equality_and_partial_ord() {
    let locations = [
        cfi_location(vec![test_step(6)], vec![test_step(2)], Some(3), 5),
        cfi_location(vec![test_step(6)], vec![test_step(1)], Some(3), 5),
        cfi_location(vec![test_step(6)], vec![test_step(2)], Some(3), 4),
        cfi_location(vec![test_step(6)], vec![test_step(2)], Some(2), 5),
    ];

    for left in &locations {
        assert_eq!(left.cmp(left), Ordering::Equal);
        assert_eq!(left.partial_cmp(left), Some(Ordering::Equal));
        assert_eq!(left == left, left.cmp(left) == Ordering::Equal);
        for right in &locations {
            assert_eq!(left.cmp(right), right.cmp(left).reverse());
            assert_eq!(left.partial_cmp(right), Some(left.cmp(right)));
            assert_eq!(left == right, left.cmp(right) == Ordering::Equal);
        }
    }
    for a in &locations {
        for b in &locations {
            for c in &locations {
                if a <= b && b <= c {
                    assert!(a <= c);
                }
            }
        }
    }
}

fn generated_step() -> impl Strategy<Value = Step> {
    (
        0u32..=16,
        proptest::option::of(proptest::sample::select(vec!["a", "z", "id-1", "chapter"])),
    )
        .prop_map(|(index, id)| Step {
            index,
            id_assertion: id.map(|id| IdAssertion { id: id.to_owned() }),
        })
}

fn generated_steps() -> impl Strategy<Value = Vec<Step>> {
    proptest::collection::vec(generated_step(), 0..=4)
}

fn generated_location() -> impl Strategy<Value = EpubLocation> {
    (
        generated_steps(),
        generated_steps(),
        proptest::option::of(0u32..=32),
        0usize..=64,
    )
        .prop_map(|(package, content, offset, document_offset)| {
            cfi_location(package, content, offset, document_offset)
        })
}

proptest! {
    #[test]
    fn location_ordering_satisfies_order_laws(
        locations in proptest::collection::vec(generated_location(), 0..=10),
    ) {
        for a in &locations {
            prop_assert_eq!(a.cmp(a), Ordering::Equal);
            prop_assert_eq!(a.partial_cmp(a), Some(Ordering::Equal));
        }
        for a in &locations {
            for b in &locations {
                let ordering = a.cmp(b);
                prop_assert_eq!(ordering, b.cmp(a).reverse());
                prop_assert_eq!(a.partial_cmp(b), Some(ordering));
                prop_assert_eq!(a == b, ordering == Ordering::Equal);
            }
        }
        for a in &locations {
            for b in &locations {
                if a <= b {
                    for c in &locations {
                        if b <= c {
                            prop_assert!(a <= c);
                        }
                    }
                }
            }
        }

        let mut sorted = locations.clone();
        sorted.sort();
        let mut reversed = locations;
        reversed.reverse();
        reversed.sort();
        prop_assert_eq!(sorted, reversed);
    }
}
