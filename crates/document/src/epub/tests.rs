use std::cmp::Ordering;

use proptest::prelude::*;

use crate::{ExtractedDocument, ExtractedPiece, LanguageTag, PieceId, txt::TxtDocument};

use super::archive::tests::{book, book_with_metadata, spine_order_book};
use super::cfi::{CfiPath, EpubCfi, IdAssertion, Offset, Step};
use super::{Document, EpubDocument, EpubLocation, TextOffset, XHTML_NS};

const PIECE: PieceId = PieceId::new(0);

fn piece(extracted: &ExtractedDocument<EpubDocument>) -> &ExtractedPiece<EpubDocument> {
    extracted.piece(PieceId::new(0)).unwrap()
}

/// Builds a synthetic source location for tests that do not depend on the
/// extracted CFI structure.
pub(crate) fn location(spine_index: usize, node: usize, utf16_offset: usize) -> EpubLocation {
    const NODE_STRIDE: usize = 1_000_000;
    EpubLocation {
        source_utf16_offset: node * NODE_STRIDE + utf16_offset,
        cfi: EpubCfi::Point(
            CfiPath::new(
                vec![Step::new(2 * (spine_index + 1) as u32, None).unwrap()],
                vec![Step::new(2 * node as u32 + 1, None).unwrap()],
                Some(Offset::Character {
                    utf16_offset: utf16_offset as u32,
                    text_assertion: None,
                }),
            )
            .unwrap(),
        ),
    }
}

#[test]
fn spine_items_become_pieces_and_non_spine_resources_are_excluded() {
    let extracted = EpubDocument::new(spine_order_book()).extract().unwrap();
    let pieces: Vec<_> = extracted.pieces().collect();
    assert_eq!(pieces.len(), 2);
    assert_eq!(pieces[0].1.text(), "First");
    assert_eq!(pieces[1].1.text(), "Notes");

    let first = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(1)],
        Some(0),
        0,
    );
    let notes = cfi_location(
        vec![test_step(6), test_step(6)],
        vec![test_step(2), test_step(1)],
        Some(0),
        0,
    );
    assert_eq!(
        pieces[0].1.source_map().get_source_locations(TextOffset(0)),
        (Some(first.clone()), Some(first))
    );
    assert_eq!(
        pieces[1].1.source_map().get_source_locations(TextOffset(0)),
        (Some(notes.clone()), Some(notes))
    );
}

#[test]
fn repeated_spine_references_produce_distinct_pieces() {
    let bytes = book(
        r#"<item id="text" href="text.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="text"/><itemref idref="text"/><itemref idref="text"/>"#,
        &[("OPS/package/text.xhtml", b"<html><body>A</body></html>")],
    );
    let extracted = EpubDocument::new(bytes).extract().unwrap();
    let pieces: Vec<_> = extracted.pieces().collect();

    assert_eq!(pieces.len(), 3);
    assert_eq!(pieces[0].1.text(), "A");
    assert_eq!(pieces[1].1.text(), "A");
    assert_eq!(pieces[2].1.text(), "A");
    let first = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(1)],
        Some(0),
        0,
    );
    let third = cfi_location(
        vec![test_step(6), test_step(6)],
        vec![test_step(2), test_step(1)],
        Some(0),
        0,
    );
    assert_eq!(
        pieces[0].1.source_map().get_source_locations(TextOffset(0)),
        (Some(first.clone()), Some(first))
    );
    assert_eq!(
        pieces[2].1.source_map().get_source_locations(TextOffset(0)),
        (Some(third.clone()), Some(third))
    );
}

#[test]
fn empty_body_produces_an_empty_piece() {
    let bytes = book(
        r#"<item id="first" href="first.xhtml" media-type="application/xhtml+xml"/>
           <item id="empty" href="empty.xhtml" media-type="application/xhtml+xml"/>
           <item id="last" href="last.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="first"/><itemref idref="empty"/><itemref idref="last"/>"#,
        &[
            ("OPS/package/first.xhtml", b"<html><body>A</body></html>"),
            ("OPS/package/empty.xhtml", b"<html><body></body></html>"),
            ("OPS/package/last.xhtml", b"<html><body>B</body></html>"),
        ],
    );
    let extracted = EpubDocument::new(bytes).extract().unwrap();
    let pieces: Vec<_> = extracted.pieces().collect();

    assert_eq!(pieces.len(), 3);
    assert_eq!(pieces[0].1.text(), "A");
    assert_eq!(pieces[1].1.text(), "");
    assert_eq!(pieces[2].1.text(), "B");
    assert_eq!(
        pieces[1].1.source_map().get_source_locations(TextOffset(0)),
        (None, None)
    );
}

#[test]
fn fallback_xhtml_produces_one_piece_for_the_spine_occurrence() {
    let bytes = book(
        r#"<item id="foreign" href="image.svg" media-type="image/svg+xml" fallback="text"/>
           <item id="text" href="text.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="foreign"/>"#,
        &[(
            "OPS/package/text.xhtml",
            b"<html><body>fallback</body></html>",
        )],
    );
    let extracted = EpubDocument::new(bytes).extract().unwrap();
    let pieces: Vec<_> = extracted.pieces().collect();

    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].1.text(), "fallback");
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
        from_metadata.word_boundaries(PIECE).unwrap(),
        explicit_metadata.word_boundaries(PIECE).unwrap()
    );
    assert_eq!(
        from_metadata.sentence_boundaries(PIECE).unwrap(),
        explicit_metadata.sentence_boundaries(PIECE).unwrap()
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
        overridden.word_boundaries(PIECE).unwrap(),
        explicit_override.word_boundaries(PIECE).unwrap()
    );
    assert_eq!(
        overridden.sentence_boundaries(PIECE).unwrap(),
        explicit_override.sentence_boundaries(PIECE).unwrap()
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
        let language = language.parse::<LanguageTag>().unwrap();
        let segmented = EpubDocument::new(zip)
            .extract()
            .unwrap()
            .segment(Some(language.clone()));
        let expected = [format!("Read this {first}."), format!("{second} {third}!")];
        let extracted = segmented.extracted_document();
        let pieces: Vec<_> = extracted.pieces().collect();
        prop_assert_eq!(pieces.len(), expected.len());

        for (index, (piece_id, extracted_piece)) in pieces.iter().enumerate() {
            prop_assert_eq!(extracted_piece.text(), expected[index].as_str());
            let txt = TxtDocument::new(extracted_piece.text())
                .extract()
                .unwrap()
                .segment(Some(language.clone()));
            prop_assert_eq!(
                segmented.word_boundaries(*piece_id),
                txt.word_boundaries(PIECE)
            );
            prop_assert_eq!(
                segmented.sentence_boundaries(*piece_id),
                txt.sentence_boundaries(PIECE)
            );

            let map = extracted_piece.source_map();
            for span in segmented
                .word_boundaries(*piece_id)
                .unwrap()
                .iter()
                .chain(segmented.sentence_boundaries(*piece_id).unwrap())
            {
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

        let map = pieces[0].1.source_map();
        let read_end = TextOffset("Read".len() as u64);
        let this_start = TextOffset("Read ".len() as u64);
        prop_assert!(segmented.word_boundaries(PIECE).unwrap().iter().any(|span| span.end == read_end));
        prop_assert!(segmented.word_boundaries(PIECE).unwrap().iter().any(|span| span.start == this_start));
        let package = vec![test_step(6), test_step(2)];
        let (read_end_before, read_end_after) = map.get_source_locations(read_end);
        prop_assert!(
            read_end_before
                == Some(cfi_location(
                    package.clone(),
                    vec![test_step(2), test_step(2), test_step(2), test_step(1)],
                    Some(4),
                    4,
                ))
        );
        prop_assert!(
            read_end_after
                == Some(cfi_location(
                    package.clone(),
                    vec![test_step(2), test_step(2), test_step(4), test_step(1)],
                    Some(0),
                    4,
                ))
        );
        let (this_start_before, this_start_after) = map.get_source_locations(this_start);
        prop_assert!(
            this_start_before
                == Some(cfi_location(
                    package.clone(),
                    vec![test_step(2), test_step(2), test_step(4), test_step(1)],
                    Some(1),
                    5,
                ))
        );
        prop_assert!(
            this_start_after
                == Some(cfi_location(
                    package,
                    vec![test_step(2), test_step(2), test_step(6), test_step(1)],
                    Some(0),
                    5,
                ))
        );
    }
}

pub(crate) fn test_step(index: u32) -> Step {
    Step::new(index, None).unwrap()
}

fn test_step_with_id(index: u32, id: &str) -> Step {
    Step::new(index, Some(IdAssertion::new(id.to_owned()).unwrap())).unwrap()
}

pub(crate) fn cfi_location(
    mut package_steps: Vec<Step>,
    mut content_steps: Vec<Step>,
    utf16_offset: Option<u32>,
    source_utf16_offset: usize,
) -> EpubLocation {
    if package_steps.is_empty() {
        package_steps.push(test_step(2));
    }
    if utf16_offset.is_some()
        && !content_steps
            .last()
            .is_some_and(|step| step.index() % 2 == 1)
    {
        content_steps.push(test_step(1));
    }
    EpubLocation {
        source_utf16_offset,
        cfi: EpubCfi::Point(
            CfiPath::new(
                package_steps,
                content_steps,
                utf16_offset.map(|utf16_offset| Offset::Character {
                    utf16_offset,
                    text_assertion: None,
                }),
            )
            .unwrap(),
        ),
    }
}

#[test]
fn same_source_piece_compares_range_parent_package_steps() {
    let range = |source, offset| EpubLocation {
        source_utf16_offset: offset,
        cfi: EpubCfi::parse(source).unwrap(),
    };
    let first = range("epubcfi(/6/2!/2/2,/1:1,/3:4)", 1);
    let same_parent = range("epubcfi(/6/2!/2/4,/1:2,/3:5)", 2);
    let other_parent = range("epubcfi(/6/4!/2/2,/1:1,/3:4)", 3);
    let point = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2)],
        Some(0),
        4,
    );

    assert!(first.same_source_piece(&same_parent));
    assert!(same_parent.same_source_piece(&first));
    assert!(!first.same_source_piece(&other_parent));
    assert!(!first.same_source_piece(&point));
    assert!(!point.same_source_piece(&first));
}

#[test]
fn location_ordering_uses_piece_offset_primarily() {
    let package = vec![test_step(6), test_step(2)];
    let earlier = cfi_location(package.clone(), vec![test_step(4)], Some(99), 10);
    let later = cfi_location(package, vec![test_step(2)], Some(0), 11);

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
fn source_distance_rejects_different_spine_occurrences() {
    let first = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(4)],
        Some(0),
        7,
    );
    let second = cfi_location(
        vec![test_step(6), test_step(4)],
        vec![test_step(2)],
        Some(0),
        7,
    );

    assert_eq!(EpubDocument::source_distance(&first, &second), None);
    assert_eq!(EpubDocument::source_distance(&second, &first), None);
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
        cfi_location(vec![], vec![test_step_with_id(2, "z")], Some(0), 5);
    let higher_step_with_lower_assertion =
        cfi_location(vec![], vec![test_step_with_id(4, "a")], Some(0), 5);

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
        1u32..=8,
        proptest::option::of(proptest::sample::select(vec!["a", "z", "id-1", "chapter"])),
    )
        .prop_map(|(index, id)| {
            Step::new(
                2 * index,
                id.map(|id| IdAssertion::new(id.to_owned()).unwrap()),
            )
            .unwrap()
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
        .prop_map(|(package, content, offset, source_offset)| {
            cfi_location(package, content, offset, source_offset)
        })
}

fn extract_body(body: &str) -> ExtractedDocument<EpubDocument> {
    let xhtml = format!(r#"<html xmlns="{XHTML_NS}"><body>{body}</body></html>"#);
    let bytes = book(
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[("OPS/package/main.xhtml", xhtml.as_bytes())],
    );
    EpubDocument::new(bytes).extract().unwrap()
}

#[test]
fn spec_case_inline_boundaries_generate_ordered_cfis() {
    let extracted = extract_body("<p><em>Read</em><span> </span><strong>this</strong> next</p>");
    let piece = piece(&extracted);
    let map = piece.source_map();
    assert_eq!(piece.text(), "Read this next");

    let end_read = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(2), test_step(2), test_step(1)],
        Some(4),
        4,
    );
    let start_span_space = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(2), test_step(4), test_step(1)],
        Some(0),
        4,
    );
    let end_span_space = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(2), test_step(4), test_step(1)],
        Some(1),
        5,
    );
    let start_this = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(2), test_step(6), test_step(1)],
        Some(0),
        5,
    );

    assert_eq!(end_read.cfi.to_string(), "epubcfi(/6/2!/2/2/2/1:4)");
    assert_eq!(start_span_space.cfi.to_string(), "epubcfi(/6/2!/2/2/4/1:0)");
    assert_eq!(start_this.cfi.to_string(), "epubcfi(/6/2!/2/2/6/1:0)");
    assert_eq!(
        map.get_text_offsets(end_read.clone()),
        (Some(TextOffset(4)), Some(TextOffset(4)))
    );
    assert_eq!(
        map.get_text_offsets(start_span_space.clone()),
        (Some(TextOffset(4)), Some(TextOffset(4)))
    );
    assert_eq!(
        map.get_text_offsets(end_span_space.clone()),
        (Some(TextOffset(5)), Some(TextOffset(5)))
    );
    assert_eq!(
        map.get_text_offsets(start_this.clone()),
        (Some(TextOffset(5)), Some(TextOffset(5)))
    );
    assert!(end_read < start_span_space);
    assert!(end_span_space < start_this);
}

#[test]
fn spec_case_comments_and_processing_instructions_share_one_character_chunk() {
    let extracted = extract_body("<p>alpha<!--x-->beta<?pi data?>gamma</p>");
    let piece = piece(&extracted);
    let map = piece.source_map();
    assert_eq!(piece.text(), "alphabetagamma");

    let location_at = |utf16_offset: u32, source_offset: usize| {
        cfi_location(
            vec![test_step(6), test_step(2)],
            vec![test_step(2), test_step(2), test_step(1)],
            Some(utf16_offset),
            source_offset,
        )
    };

    let at_5 = location_at(5, 5);
    let at_9 = location_at(9, 9);
    assert_eq!(at_5.cfi.to_string(), "epubcfi(/6/2!/2/2/1:5)");
    assert_eq!(at_9.cfi.to_string(), "epubcfi(/6/2!/2/2/1:9)");
    assert_eq!(
        map.get_source_locations(TextOffset(5)),
        (Some(at_5.clone()), Some(at_5.clone()))
    );
    assert_eq!(
        map.get_source_locations(TextOffset(9)),
        (Some(at_9.clone()), Some(at_9.clone()))
    );
    assert_eq!(
        map.get_text_offsets(location_at(0, 0)),
        (Some(TextOffset(0)), Some(TextOffset(0)))
    );
    assert_eq!(
        map.get_text_offsets(location_at(14, 14)),
        (Some(TextOffset(14)), Some(TextOffset(14)))
    );
    assert_eq!(at_5, location_at(5, 5));
    assert_eq!(at_9, location_at(9, 9));
}

#[test]
fn spec_case_spine_boundaries_produce_independent_pieces() {
    let bytes = book(
        r#"<item id="first" href="first.xhtml" media-type="application/xhtml+xml"/>
           <item id="second" href="second.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="first"/><itemref idref="second"/>"#,
        &[
            ("OPS/package/first.xhtml", b"<html><body>A</body></html>"),
            ("OPS/package/second.xhtml", b"<html><body>B</body></html>"),
        ],
    );
    let extracted = EpubDocument::new(bytes).extract().unwrap();
    let first = extracted.piece(PieceId::new(0)).unwrap();
    let second = extracted.piece(PieceId::new(1)).unwrap();
    assert_eq!(first.text(), "A");
    assert_eq!(second.text(), "B");

    let first_end = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(1)],
        Some(1),
        1,
    );
    let second_start = cfi_location(
        vec![test_step(6), test_step(4)],
        vec![test_step(2), test_step(1)],
        Some(0),
        0,
    );
    assert_eq!(first_end.cfi.to_string(), "epubcfi(/6/2!/2/1:1)");
    assert_eq!(second_start.cfi.to_string(), "epubcfi(/6/4!/2/1:0)");
    assert_eq!(
        first.source_map().get_source_locations(TextOffset(1)),
        (Some(first_end.clone()), Some(first_end.clone()))
    );
    assert_eq!(
        second.source_map().get_source_locations(TextOffset(0)),
        (Some(second_start.clone()), Some(second_start.clone()))
    );
    assert_eq!(
        EpubDocument::source_distance(&first_end, &second_start),
        None
    );
}

#[test]
fn spec_case_hidden_content_advances_offsets_and_chunk_indices() {
    let extracted = extract_body(r#"<span hidden="hidden"><em>deep</em>text</span>visible"#);
    let piece = piece(&extracted);
    let map = piece.source_map();
    assert_eq!(piece.text(), "visible");

    let start = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(3)],
        Some(0),
        8,
    );
    let end = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step(3)],
        Some(7),
        15,
    );
    assert_eq!(start.cfi.to_string(), "epubcfi(/6/2!/2/3:0)");
    assert_eq!(end.cfi.to_string(), "epubcfi(/6/2!/2/3:7)");
    assert_eq!(
        map.get_source_locations(TextOffset(0)),
        (Some(start.clone()), Some(start.clone()))
    );
    assert_eq!(
        map.get_source_locations(TextOffset(7)),
        (Some(end.clone()), Some(end.clone()))
    );
}

#[test]
fn spec_case_element_ids_produce_assertions_in_cfis() {
    let extracted = extract_body(r#"<p id="para">alpha<em id="em">beta</em>gamma</p>"#);
    let piece = piece(&extracted);
    let map = piece.source_map();
    assert_eq!(piece.text(), "alphabetagamma");

    let alpha_start = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step_with_id(2, "para"), test_step(1)],
        Some(0),
        0,
    );
    let alpha_end = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step_with_id(2, "para"), test_step(1)],
        Some(5),
        5,
    );
    let beta_start = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![
            test_step(2),
            test_step_with_id(2, "para"),
            test_step_with_id(2, "em"),
            test_step(1),
        ],
        Some(0),
        5,
    );
    let gamma_start = cfi_location(
        vec![test_step(6), test_step(2)],
        vec![test_step(2), test_step_with_id(2, "para"), test_step(3)],
        Some(0),
        9,
    );
    assert_eq!(alpha_start.cfi.to_string(), "epubcfi(/6/2!/2/2[para]/1:0)");
    assert_eq!(alpha_end.cfi.to_string(), "epubcfi(/6/2!/2/2[para]/1:5)");
    assert_eq!(
        beta_start.cfi.to_string(),
        "epubcfi(/6/2!/2/2[para]/2[em]/1:0)"
    );
    assert_eq!(gamma_start.cfi.to_string(), "epubcfi(/6/2!/2/2[para]/3:0)");
    assert_eq!(
        map.get_text_offsets(alpha_start),
        (Some(TextOffset(0)), Some(TextOffset(0)))
    );
    assert_eq!(
        map.get_text_offsets(alpha_end.clone()),
        (Some(TextOffset(5)), Some(TextOffset(5)))
    );
    assert_eq!(
        map.get_text_offsets(beta_start.clone()),
        (Some(TextOffset(5)), Some(TextOffset(5)))
    );
    assert_eq!(
        map.get_text_offsets(gamma_start.clone()),
        (Some(TextOffset(9)), Some(TextOffset(9)))
    );
    assert!(alpha_end < beta_start);
    assert!(beta_start < gamma_start);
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
