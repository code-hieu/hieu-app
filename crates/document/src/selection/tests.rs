use proptest::prelude::*;

use crate::{
    Document, DocumentMetadata, ExtractedDocument, LanguageTag, PieceId, SourceMap, TextOffset,
    TextSpan,
    epub::{
        EpubDocument,
        tests::{
            book_with_inline_and_chapter_boundaries, cfi_location, location, test_step,
            unicode_fragment,
        },
    },
    tests::txt_pieces,
    txt::TxtDocument,
};

use super::{
    Selection,
    SelectionDirection::{Backwards, Forwards},
    SelectionRange, contains_span, expand_context, fitting_sentences, overlapping_indices,
};

const PIECE: PieceId = PieceId::new(0);

#[test]
fn selection_uses_only_the_requested_piece() {
    let document = txt_pieces(&[
        "First sentence. More first.",
        "Second sentence. More second.",
        "Third sentence.",
    ])
    .segment(Some(LanguageTag::und()));
    let second = PieceId::new(1);

    let first_selection = document
        .select(PIECE, TextOffset(0), TextOffset(5), 100, 1, 100)
        .unwrap();
    let second_selection = document
        .select(second, TextOffset(0), TextOffset(6), 100, 1, 100)
        .unwrap();

    assert_eq!(first_selection.text(), "First");
    assert_eq!(second_selection.text(), "Second");
    assert_eq!(second_selection.piece(), second);
    assert_eq!(second_selection.before(), "");
    assert_eq!(second_selection.after(), " sentence. More second.");
    assert!(
        document
            .select(PieceId::new(3), TextOffset(0), TextOffset(5), 100, 1, 100)
            .is_none()
    );
}

#[test]
fn extracted_epub_selection_stays_within_its_piece() {
    let book = book_with_inline_and_chapter_boundaries("first", "Second", "sentence", " ");
    let segmented = EpubDocument::new(book)
        .extract()
        .unwrap()
        .segment(Some("en".parse().unwrap()));
    let second = PieceId::new(1);
    let extracted_piece = segmented.extracted_document().piece(second).unwrap();
    assert_eq!(extracted_piece.text(), "Second sentence!");
    let map = extracted_piece.source_map();
    let (start, _) = map.get_source_locations(TextOffset(0));
    let (_, end) = map.get_source_locations(TextOffset(6));
    let (start, end) = (start.unwrap(), end.unwrap());

    assert!(
        segmented
            .select(PIECE, start.clone(), end.clone(), 100, 1, 100)
            .is_none()
    );
    assert!(
        segmented
            .select(PieceId::new(2), start.clone(), end.clone(), 100, 1, 100)
            .is_none()
    );
    let selection = segmented.select(second, start, end, 100, 1, 100).unwrap();
    assert_eq!(selection.piece(), second);
    assert_eq!(selection.text(), "Second");
    assert_eq!(selection.before(), "");
    assert_eq!(selection.after(), " sentence!");
}

#[test]
fn empty_piece_has_no_selection() {
    let document = txt_pieces(&["", "Text."]).segment(Some(LanguageTag::und()));

    assert!(
        document
            .select(PIECE, TextOffset(0), TextOffset(0), 100, 1, 100)
            .is_none()
    );
}

fn requested_text(
    plaintext: &str,
    request: std::ops::Range<usize>,
    direction: super::SelectionDirection,
    max_selection_chars: usize,
) -> Option<&str> {
    let document = TxtDocument::new(plaintext)
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    let request = (TextOffset(request.start as u64)..TextOffset(request.end as u64)).into();
    let actual = document.request_selection(PIECE, &request, direction, max_selection_chars)?;
    Some(&plaintext[actual.start.0 as usize..actual.end.0 as usize])
}

fn select_text(
    plaintext: &str,
    requested: &str,
    max_selection_chars: usize,
    context_sentences: usize,
    max_additional_context_chars: usize,
) -> Selection<TxtDocument> {
    let document = TxtDocument::new(plaintext)
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    let start = plaintext.find(requested).unwrap();
    document
        .select(
            PIECE,
            TextOffset(start as u64),
            TextOffset((start + requested.len()) as u64),
            max_selection_chars,
            context_sentences,
            max_additional_context_chars,
        )
        .unwrap()
}

#[test]
fn sentence_trimming_does_not_split_a_word() {
    let text = "שלום.World is big. Another!";
    let document = TxtDocument::new(text)
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    assert!(
        document.word_boundaries(PIECE).unwrap()[0].end
            > document.sentence_boundaries(PIECE).unwrap()[0].end
    );

    let request = 0..text.len();
    let first_two_sentences = "שלום.World is big.";
    assert_eq!(
        requested_text(
            text,
            request.clone(),
            Forwards,
            first_two_sentences.chars().count(),
        ),
        Some(first_two_sentences)
    );
    let word_chars = "שלום.World".chars().count();
    assert_eq!(requested_text(text, request, Forwards, word_chars), None);
    assert_eq!(
        requested_text(
            text,
            text.find("is").unwrap()..text.len(),
            Forwards,
            usize::MAX,
        ),
        Some(text)
    );

    let text = "Earlier! שלום.World is big.";
    assert_eq!(
        requested_text(text, 0..text.len(), Backwards, "World is big.".len()),
        Some("is big")
    );
}

#[test]
fn normalizes_drag_ranges_and_preserves_direction() {
    let document = TxtDocument::new("One café here. Another café.")
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    let start = TextOffset(5);
    let end = TextOffset(7);
    let forward = document.select(PIECE, start, end, 4, 1, 100).unwrap();
    let backward = document.select(PIECE, end, start, 4, 1, 100).unwrap();

    assert!(matches!(forward.direction, Forwards));
    assert!(matches!(backward.direction, Backwards));
    for (forward, backward) in [
        (&forward.requested, &backward.requested),
        (&forward.actual, &backward.actual),
        (&forward.contextual, &backward.contextual),
    ] {
        assert_eq!(forward.text, backward.text);
        assert_eq!(forward.source, backward.source);
        assert!(forward.text.start < forward.text.end);
    }
    assert_eq!(forward.before, backward.before);
    assert_eq!(forward.text, backward.text);
    assert_eq!(forward.after, backward.after);
}

#[test]
fn expands_partial_words_at_both_ends() {
    assert_eq!(
        requested_text("One two three four.", 5..10, Forwards, 100),
        Some("two three")
    );
}

#[test]
fn clicking_inside_a_word_selects_the_whole_word() {
    let text = "One two three.";
    assert_eq!(requested_text(text, 5..5, Forwards, 100), Some("two"));
    assert_eq!(requested_text(text, 4..4, Forwards, 100), None);
    assert_eq!(requested_text(text, 7..7, Forwards, 100), None);
}

#[test]
fn whitespace_and_punctuation_alone_are_not_selectable() {
    for request in [3..4, 4..5, 3..5, 3..3, 4..4] {
        assert_eq!(requested_text("One, two.", request, Forwards, 100), None);
    }
}

#[test]
fn empty_document_has_no_selection() {
    let document = TxtDocument::new("")
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    assert!(
        document
            .select(PIECE, TextOffset(0), TextOffset(0), 20, 1, 20)
            .is_none()
    );
}

#[test]
fn ending_at_the_next_sentence_start_excludes_that_sentence() {
    assert_eq!(
        requested_text("One two. Three four.", 4.."One two. ".len(), Forwards, 100),
        Some("two")
    );
}

#[test]
fn crossing_sentence_boundaries_selects_whole_sentences() {
    let text = "One two! Three four! Five six!";
    for direction in [Forwards, Backwards] {
        assert_eq!(
            requested_text(text, 1..text.len() - 2, direction, text.len()),
            Some(text)
        );
    }
}

#[test]
fn single_sentence_selection_trims_words_from_the_focus_edge() {
    let text = "one two three four";
    assert_eq!(
        requested_text(text, 0..text.len(), Forwards, 10),
        Some("one two")
    );
    assert_eq!(
        requested_text(text, 0..text.len(), Backwards, 10),
        Some("three four")
    );
}

#[test]
fn multi_sentence_selection_trims_whole_sentences_from_the_focus_edge() {
    let text = "Red sun! Hot sky! Big sea!";
    assert_eq!(
        requested_text(text, 1..text.len() - 2, Forwards, 17),
        Some("Red sun! Hot sky!")
    );
    assert_eq!(
        requested_text(text, 1..text.len() - 2, Backwards, 17),
        Some("Hot sky! Big sea!")
    );
}

#[test]
fn trimming_the_last_sentence_keeps_the_first_word_touched() {
    let text = "Alpha beta gamma! Tiny words! Delta theta omega!";
    let inside_beta = text.find("beta").unwrap() + 1;
    let inside_theta = text.find("theta").unwrap() + 1;
    assert_eq!(
        requested_text(text, inside_beta..text.len(), Forwards, 10),
        Some("beta gamma")
    );
    assert_eq!(
        requested_text(text, 0..inside_theta, Backwards, 11),
        Some("Delta theta")
    );
}

#[test]
fn zero_selection_budget_returns_no_selection() {
    let document = TxtDocument::new("One two. Three four.")
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    assert!(
        document
            .select(PIECE, TextOffset(1), TextOffset(11), 0, 2, 100)
            .is_none()
    );
}

#[test]
fn oversized_anchor_word_returns_no_selection() {
    let text = "Small words. Extraordinary. More words.";
    let anchor = text.find("Extraordinary").unwrap() + 1;
    assert_eq!(requested_text(text, anchor..text.len(), Forwards, 10), None);
    assert_eq!(requested_text(text, 0..anchor, Backwards, 10), None);
}

#[test]
fn selection_budget_counts_unicode_scalars_whitespace_and_punctuation() {
    let text = "Café! E\u{0301}lan!";
    for direction in [Forwards, Backwards] {
        assert_eq!(
            requested_text(text, 0..text.len(), direction, 12),
            Some(text)
        );
    }
    assert_eq!(
        requested_text(text, 0..text.len(), Forwards, 11),
        Some("Café!")
    );
    assert_eq!(
        requested_text(text, 0..text.len(), Backwards, 5),
        Some("E\u{0301}lan")
    );
}

#[test]
fn drag_endpoints_in_unmapped_source_gaps_snap_inward() {
    let mut map = SourceMap::<TxtDocument>::empty();
    map.map_run(TextOffset(0), TextOffset(10), "first").unwrap();
    map.map_run(TextOffset(8), TextOffset(25), "second")
        .unwrap();
    map.map_run(TextOffset(20), TextOffset(40), "third")
        .unwrap();

    let source = (TextOffset(20)..TextOffset(36)).into();
    let requested = SelectionRange::from_source(source, &map).unwrap();

    assert_eq!(requested.source, source);
    assert_eq!(requested.text, (TextOffset(8)..TextOffset(14)).into());
}

#[test]
fn drag_wholly_inside_an_unmapped_gap_returns_no_selection() {
    for second_start in [5, 8] {
        let mut map = SourceMap::<TxtDocument>::empty();
        map.map_run(TextOffset(0), TextOffset(0), "first").unwrap();
        map.map_run(TextOffset(second_start), TextOffset(10), "second")
            .unwrap();

        let drag = (TextOffset(6)..TextOffset(9)).into();
        let click = (TextOffset(6)..TextOffset(6)).into();
        assert!(SelectionRange::from_source(drag, &map).is_none());
        assert!(SelectionRange::from_source(click, &map).is_none());
    }
}

#[test]
fn mapped_caret_retains_an_empty_plaintext_range() {
    let mut map = SourceMap::<TxtDocument>::empty();
    map.map_run(TextOffset(0), TextOffset(0), "first").unwrap();
    map.map_run(TextOffset(5), TextOffset(10), "second")
        .unwrap();

    for source_offset in [TextOffset(5), TextOffset(10)] {
        let source = (source_offset..source_offset).into();
        let requested = SelectionRange::from_source(source, &map).unwrap();
        assert_eq!(requested.text, (TextOffset(5)..TextOffset(5)).into());
    }

    let drag_across_gap = (TextOffset(5)..TextOffset(10)).into();
    assert!(SelectionRange::from_source(drag_across_gap, &map).is_none());
}

#[test]
fn source_ranges_use_the_inward_anchors_at_shared_boundaries() {
    let start = TextOffset(4);
    let end = TextOffset("one 𐐀é".len() as u64);
    let mut map = SourceMap::<EpubDocument>::empty();
    map.map_run(TextOffset(0), location(0, 0, 0), "one ")
        .unwrap();
    map.map_run(start, location(0, 1, 0), "𐐀é").unwrap();
    map.map_run(end, location(0, 2, 0), " two").unwrap();

    let text = (start..end).into();
    let range = SelectionRange::from_text(text, &map).unwrap();
    assert!(range.source.start == location(0, 1, 0));
    assert!(range.source.end == location(0, 1, 3));
    let round_trip = SelectionRange::from_source(range.source, &map).unwrap();
    assert_eq!(round_trip.text, text);
}

#[test]
fn source_ranges_snap_inward_at_generated_text() {
    let mut map = SourceMap::<EpubDocument>::empty();
    map.map_run(TextOffset(0), location(0, 0, 0), "one")
        .unwrap();
    map.map_run(TextOffset(6), location(0, 1, 0), "two")
        .unwrap();

    let ending_in_gap = (TextOffset(0)..TextOffset(5)).into();
    let range = SelectionRange::from_text(ending_in_gap, &map).unwrap();
    assert!(range.source.end == location(0, 0, 3));

    let starting_in_gap = (TextOffset(4)..TextOffset(9)).into();
    let range = SelectionRange::from_text(starting_in_gap, &map).unwrap();
    assert!(range.source.start == location(0, 1, 0));

    let inside_gap = (TextOffset(4)..TextOffset(5)).into();
    assert!(SelectionRange::from_text(inside_gap, &map).is_none());
}

#[test]
fn zero_neighboring_sentences_still_allows_enclosing_sentence_context() {
    let plaintext = "This is a sentence. It's pretty short. And this is more text.";
    let selection = select_text(plaintext, "pretty", 6, 0, 100);
    assert_eq!(selection.before, "It's ");
    assert_eq!(selection.after, " short.");

    let document = TxtDocument::new(plaintext)
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    let middle_sentence = &document.sentence_boundaries(PIECE).unwrap()[1];
    assert_eq!(
        document.get_context(PIECE, middle_sentence, 0, 100),
        Some(*middle_sentence)
    );
}

#[test]
fn neighboring_context_is_limited_on_each_side_and_at_document_edges() {
    let plaintext = "First! Second! A middle choice. Fourth! Fifth!";
    let middle = select_text(plaintext, "middle", 6, 1, 100);
    assert_eq!(middle.before, "Second! A ");
    assert_eq!(middle.before(), "Second! A ");
    assert_eq!(middle.after, " choice. Fourth!");

    let first = select_text(plaintext, "First", 5, 1, 100);
    assert!(first.before.is_empty());
    assert_eq!(first.after, "! Second!");

    let last = select_text(plaintext, "Fifth", 5, 1, 100);
    assert_eq!(last.before, "Fourth! ");
    assert_eq!(last.after, "!");
}

#[test]
fn context_trims_distant_sentences_before_trimming_enclosing_words() {
    let plaintext = "Far! Old! Red green here blue teal. Next! Farther!";
    let before = "Old! Red green ";
    let after = " blue teal. Next!";
    let neighbors = select_text(plaintext, "here", 4, 2, before.len() + after.len());
    assert_eq!(neighbors.before, before);
    assert_eq!(neighbors.after, after);

    let enclosing = select_text(plaintext, "here", 4, 2, 21);
    assert_eq!(enclosing.before, "Red green ");
    assert_eq!(enclosing.after, " blue teal.");

    let words = select_text(plaintext, "here", 4, 2, 11);
    assert_eq!(words.before, "green ");
    assert_eq!(words.text, "here");
    assert_eq!(words.after, " blue");
}

#[test]
fn before_and_after_share_one_context_budget_independent_of_selection() {
    let plaintext = "Café choisit e\u{0301}lan!";
    let exact = select_text(plaintext, "choisit", 7, 0, 12);
    assert_eq!(exact.before, "Café ");
    assert_eq!(exact.after, " e\u{0301}lan!");

    for selection_budget in [7, 100] {
        let limited = select_text(plaintext, "choisit", selection_budget, 0, 11);
        assert_eq!(limited.before, "Café ");
        assert_eq!(limited.after, " e\u{0301}lan");
    }
}

#[test]
fn zero_context_budget_leaves_only_the_actual_selection() {
    let selection = select_text("One! A middle choice. Three!", "middle", 6, usize::MAX, 0);
    assert!(selection.before.is_empty());
    assert!(selection.after.is_empty());
    assert_eq!(selection.contextual.text, selection.actual.text);
    assert_eq!(selection.contextual.source, selection.actual.source);
}

#[test]
fn context_expands_the_longer_side_after_the_shorter_side_is_exhausted() {
    let plaintext = "First! Target word. Third! Fourth! Fifth! Sixth!";
    let selection = select_text(plaintext, "Target", 6, 3, 100);
    assert_eq!(selection.before, "First! ");
    assert_eq!(selection.after, " word. Third! Fourth! Fifth!");
}

#[test]
fn contains_span_requires_both_endpoints() {
    let outer = (TextOffset(2)..TextOffset(6)).into();
    assert!(contains_span(
        &outer,
        &(TextOffset(2)..TextOffset(6)).into()
    ));
    assert!(!contains_span(
        &outer,
        &(TextOffset(3)..TextOffset(8)).into()
    ));
    assert!(!contains_span(
        &outer,
        &(TextOffset(0)..TextOffset(5)).into()
    ));
}

#[test]
fn fitting_sentences_extends_past_a_word_splitting_sentence_edge() {
    let plaintext = "Earlier! שלום.World is big.";
    let document = TxtDocument::new(plaintext)
        .extract()
        .unwrap()
        .segment(Some(LanguageTag::und()));
    let sentences = document.sentence_boundaries(PIECE).unwrap();
    let words = document.word_boundaries(PIECE).unwrap();
    let request = (TextOffset(0)..TextOffset(plaintext.find("World").unwrap() as u64)).into();
    let touched = overlapping_indices(sentences, &request);
    assert!(touched.len() > 1);
    let whole =
        fitting_sentences(plaintext, sentences, touched, words, Forwards, usize::MAX).unwrap();
    assert_eq!(
        &plaintext[whole.start.0 as usize..whole.end.0 as usize],
        plaintext
    );
}

#[test]
fn expand_context_stops_when_budget_is_zero() {
    let plaintext = "ab";
    let context: TextSpan = (TextOffset(0)..TextOffset(2)).into();
    let expanded = expand_context(
        plaintext,
        context.clone(),
        std::iter::once(TextOffset(0)),
        std::iter::once(TextOffset(2)),
        0,
    );
    assert_eq!(expanded, context);
}

#[test]
fn contextual_sentence_edges_do_not_split_words() {
    let plaintext = "שלום.World is big.";
    let enclosing = select_text(plaintext, "big", 3, 0, 100);
    assert_eq!(enclosing.before, " is ");
    assert_eq!(enclosing.after, ".");

    let neighboring = select_text(plaintext, "big", 3, 1, 100);
    assert_eq!(neighboring.before, "שלום.World is ");
    assert_eq!(neighboring.after, ".");
}

#[test]
fn selection_and_context_strings_partition_the_contextual_range() {
    let plaintext = "Café!\n\nRead 𐐀é now.\n\nFin!";
    let mut source_map = SourceMap::<EpubDocument>::empty();
    for (node, part) in plaintext.split("\n\n").enumerate() {
        let offset = TextOffset(plaintext.find(part).unwrap() as u64);
        source_map
            .map_run(offset, location(0, node, 0), part)
            .unwrap();
    }
    let document = ExtractedDocument::from_single_piece(
        DocumentMetadata {
            title: None,
            author: None,
            language: None,
        },
        plaintext.to_owned(),
        source_map,
    )
    .segment(Some(LanguageTag::und()));

    let caret = location(0, 1, 7);
    let selection = document
        .select(PIECE, caret.clone(), caret, 2, usize::MAX, 100)
        .unwrap();
    assert_eq!(selection.before, "Café!\n\nRead ");
    assert_eq!(selection.text, "𐐀é");
    assert_eq!(selection.after, " now.\n\nFin!");
    assert_eq!(
        selection.contextual.text,
        (TextOffset(0)..TextOffset(plaintext.len() as u64)).into()
    );
    assert!(selection.actual.source.start == location(0, 1, 5));
    assert!(selection.actual.source.end == location(0, 1, 8));
    assert!(selection.contextual.source.start == location(0, 0, 0));
    assert!(selection.contextual.source.end == location(0, 2, 4));
}

/// Generates multilingual plaintext and two independent UTF-8 boundary
/// offsets, favoring document edges and both sides of whitespace and punctuation.
fn selection_input() -> impl Strategy<Value = (String, TextOffset, TextOffset)> {
    let word = proptest::sample::select(vec!["a", "café", "e\u{0301}lan", "𐐀é", "世界", "مرحبا"]);
    let sentence = prop_oneof![
        4 => prop::collection::vec(word, 1..5).prop_map(|words| format!("{}!", words.join(" "))),
        1 => Just("שלום.World is big.".to_owned()),
        1 => Just("… 👩‍🔬 ?".to_owned()),
    ];
    prop::collection::vec(sentence, 0..5)
        .prop_map(|sentences| sentences.join("\n\n"))
        .prop_flat_map(|plaintext| {
            let end = TextOffset(plaintext.len() as u64);
            let mut boundaries = vec![end];
            let mut edges = vec![TextOffset(0), end];
            for (offset, character) in plaintext.char_indices() {
                boundaries.push(TextOffset(offset as u64));
                if character.is_whitespace() || character.is_ascii_punctuation() {
                    edges.push(TextOffset(offset as u64));
                    edges.push(TextOffset((offset + character.len_utf8()) as u64));
                }
            }
            let position = prop_oneof![
                proptest::sample::select(boundaries),
                proptest::sample::select(edges),
            ]
            .boxed();
            (Just(plaintext), position.clone(), position)
        })
}

/// Slices plaintext by byte offsets, returning `None` for an invalid span.
fn slice_at(plaintext: &str, span: TextSpan) -> Option<&str> {
    plaintext.get(span.start.0 as usize..span.end.0 as usize)
}

/// Checks strict intersection at both edges; a caret inside a span counts,
/// while touching endpoints do not.
fn overlaps(left: TextSpan, right: TextSpan) -> bool {
    left.start < right.end && right.start < left.end
}

/// Checks whether both inner endpoints lie within the outer endpoints.
fn encloses(outer: TextSpan, inner: TextSpan) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// Independently enumerates legal spans that contain the anchor word, longest
/// first within each group. Whole-sentence candidates precede word fallbacks.
fn reference_candidates(
    words: &[TextSpan],
    sentences: &[TextSpan],
    touched_words: &[TextSpan],
    backwards: bool,
) -> Vec<TextSpan> {
    let (Some(first_word), Some(last_word)) = (touched_words.first(), touched_words.last()) else {
        return Vec::new();
    };
    let anchor = if backwards { *last_word } else { *first_word };
    let snapped = (first_word.start..last_word.end).into();
    let touched_sentences: Vec<_> = sentences
        .iter()
        .copied()
        .filter(|&sentence| overlaps(sentence, snapped))
        .collect();
    let byte_len = |span: &TextSpan| span.end.0 - span.start.0;
    let mut candidates = Vec::new();

    let anchor_sentence = if touched_sentences.len() > 1 {
        let complete_sentences = sentences
            .iter()
            .enumerate()
            .flat_map(|(index, first)| {
                sentences[index..]
                    .iter()
                    .map(move |last| (first.start..last.end).into())
            })
            .filter(|&span| {
                words
                    .iter()
                    .all(|&word| !overlaps(span, word) || encloses(span, word))
            });
        let expanded = complete_sentences
            .clone()
            .filter(|&span| encloses(span, snapped))
            .min_by_key(byte_len)
            .expect("the document's outer sentence boundaries cover all words");
        candidates.extend(complete_sentences.filter(|&span| {
            encloses(expanded, span)
                && encloses(span, anchor)
                && if backwards {
                    span.end == expanded.end
                } else {
                    span.start == expanded.start
                }
        }));
        candidates.sort_unstable_by_key(|span| std::cmp::Reverse(byte_len(span)));
        if backwards {
            touched_sentences.last()
        } else {
            touched_sentences.first()
        }
    } else {
        None
    };

    let word_candidates_start = candidates.len();
    candidates.extend(touched_words.iter().filter_map(|word| {
        let span = if backwards {
            (word.start..anchor.end).into()
        } else {
            (anchor.start..word.end).into()
        };
        anchor_sentence
            .is_none_or(|&sentence| encloses(sentence, span))
            .then_some(span)
    }));
    candidates[word_candidates_start..]
        .sort_unstable_by_key(|span| std::cmp::Reverse(byte_len(span)));
    candidates
}

proptest! {
    /// Plain text uses the same offsets for source and plaintext. The returned
    /// strings partition the contextual span and fit their separate scalar budgets.
    #[test]
    fn selected_ranges_and_strings_agree_and_respect_separate_budgets(
        (plaintext, anchor, focus) in selection_input(),
        selection_budget in 0usize..70,
        context_budget in 0usize..70,
        context_sentences in 0usize..5,
    ) {
        let document = TxtDocument::new(plaintext.as_str()).extract().unwrap().segment(Some(LanguageTag::und()));
        let document_chars = plaintext.chars().count();

        for (selection_budget, context_budget) in [
            (selection_budget, context_budget),
            (document_chars, document_chars),
        ] {
            let Some(selection) = document.select(
PIECE,
                anchor, focus, selection_budget, context_sentences, context_budget,
            ) else { continue };

            prop_assert_eq!(selection.requested.text.start, anchor.min(focus));
            prop_assert_eq!(selection.requested.text.end, anchor.max(focus));
            for range in [&selection.requested, &selection.actual, &selection.contextual] {
                prop_assert!(slice_at(&plaintext, range.text).is_some(), "invalid range: {:?}", range.text);
                prop_assert_eq!(range.source, range.text);
            }

            let actual = selection.actual.text;
            let context = selection.contextual.text;
            prop_assert!(context.start <= actual.start && actual.start < actual.end && actual.end <= context.end);
            prop_assert_eq!(Some(selection.text.as_str()), slice_at(&plaintext, actual));
            prop_assert_eq!(
                Some(selection.before.as_str()),
                slice_at(&plaintext, (context.start..actual.start).into()),
            );
            prop_assert_eq!(
                Some(selection.after.as_str()),
                slice_at(&plaintext, (actual.end..context.end).into()),
            );
            let reconstructed = [selection.before.as_str(), &selection.text, &selection.after].concat();
            prop_assert_eq!(Some(reconstructed.as_str()), slice_at(&plaintext, context));
            prop_assert!(selection.text.chars().count() <= selection_budget);
            prop_assert!(selection.before.chars().chain(selection.after.chars()).count() <= context_budget);
        }
    }

    /// The first legal span that fits the budget agrees with the selection
    /// result in either direction, including at the anchor word's budget limit.
    #[test]
    fn selection_keeps_the_anchor_and_matches_legal_word_and_sentence_spans(
        (plaintext, anchor, focus) in selection_input(),
        random_budget in 0usize..70,
    ) {
        let document = TxtDocument::new(plaintext.as_str()).extract().unwrap().segment(Some(LanguageTag::und()));
        let request = (anchor.min(focus)..anchor.max(focus)).into();
        let words = document.word_boundaries(PIECE).unwrap();
        let sentences = document.sentence_boundaries(PIECE).unwrap();
        let touched_words: Vec<_> = words.iter().copied().filter(|&word| overlaps(request, word)).collect();
        let backwards = focus < anchor;
        let first_touched = if backwards { touched_words.last() } else { touched_words.first() };
        let candidates = reference_candidates(words, sentences, &touched_words, backwards);
        let chars = |span| slice_at(&plaintext, span).unwrap().chars().count();
        let mut budgets = vec![0, random_budget, plaintext.chars().count()];
        if let Some(&word) = first_touched {
            let word_chars = chars(word);
            budgets.extend([word_chars - 1, word_chars, word_chars + 1]);
        }
        if let Some(&span) = candidates.first() {
            let span_chars = chars(span);
            budgets.extend([span_chars - 1, span_chars, span_chars + 1]);
        }

        for budget in budgets {
            let actual = document.select(PIECE, anchor, focus, budget, 0, 0).map(|selection| selection.actual.text);
            let expected = candidates.iter().copied().find(|&span| chars(span) <= budget);
            prop_assert_eq!(actual, expected, "anchor {:?}, focus {:?}, budget {}", anchor, focus, budget);
            if first_touched.is_none_or(|&word| chars(word) > budget) {
                prop_assert!(actual.is_none(), "there is no selectable anchor at this budget");
            }

            if let Some(span) = actual {
                prop_assert!(first_touched.is_some_and(|&word| encloses(span, word)));
                prop_assert!(words.iter().all(|&word| !overlaps(span, word) || encloses(span, word)));
                let mut intersected = sentences.iter().copied().filter(|&sentence| overlaps(span, sentence));
                if let Some(first) = intersected.next() && let Some(second) = intersected.next() {
                    prop_assert!(encloses(span, first) && encloses(span, second));
                    prop_assert!(intersected.all(|sentence| encloses(span, sentence)));
                }
            }
        }
    }

    /// Context settings leave the actual selection unchanged. Without trimming,
    /// reversing the drag preserves the normalized ranges and strings.
    #[test]
    fn context_settings_preserve_selection_and_reversing_an_untrimmed_drag_preserves_context(
        (plaintext, anchor, focus) in selection_input(),
        selection_budget in 0usize..70,
        context_budget in 0usize..70,
        context_sentences in 0usize..5,
    ) {
        let document = TxtDocument::new(plaintext.as_str()).extract().unwrap().segment(Some(LanguageTag::und()));
        let document_chars = plaintext.chars().count();
        for budget in [selection_budget, document_chars] {
            let without_context = document.select(PIECE, anchor, focus, budget, context_sentences, 0);
            if let Some(selection) = &without_context {
                prop_assert_eq!(selection.contextual.text, selection.actual.text);
                prop_assert_eq!(selection.contextual.source, selection.actual.source);
                prop_assert!(selection.before.is_empty() && selection.after.is_empty());
            }
            for (sentences, extra_chars) in [
                (0, context_budget),
                (context_sentences, context_budget),
                (usize::MAX, document_chars),
            ] {
                let with_context = document.select(PIECE, anchor, focus, budget, sentences, extra_chars);
                let actual = |selection: &Selection<TxtDocument>| (selection.actual.source, selection.actual.text);
                prop_assert_eq!(without_context.as_ref().map(actual), with_context.as_ref().map(actual));
                prop_assert_eq!(
                    without_context.as_ref().map(|selection| selection.text.as_str()),
                    with_context.as_ref().map(|selection| selection.text.as_str()),
                );
            }
        }

        let select_untrimmed = |anchor, focus| {
            document.select(PIECE, anchor, focus, document_chars, context_sentences, context_budget)
        };
        let forward = select_untrimmed(anchor.min(focus), anchor.max(focus));
        let backward = select_untrimmed(anchor.max(focus), anchor.min(focus));
        prop_assert_eq!(forward.is_some(), backward.is_some());
        if let (Some(forward), Some(backward)) = (forward, backward) {
            prop_assert!(matches!(forward.direction, Forwards));
            prop_assert_eq!(matches!(backward.direction, Backwards), anchor != focus);
            for (forward_range, backward_range) in [
                (&forward.requested, &backward.requested),
                (&forward.actual, &backward.actual),
                (&forward.contextual, &backward.contextual),
            ] {
                prop_assert_eq!(forward_range.text, backward_range.text);
                prop_assert_eq!(forward_range.source, backward_range.source);
            }
            prop_assert_eq!(
                (forward.before, forward.text, forward.after),
                (backward.before, backward.text, backward.after),
            );
        }
    }

    /// Equivalent EPUB and plain-text gestures select the same text and context
    /// across inline joins, collapsed whitespace, and generated chapter breaks.
    /// EPUB ranges use the inward source anchors at their edges.
    #[test]
    fn epub_and_txt_agree_on_selection_across_inline_boundaries_and_gaps(
        first in unicode_fragment(),
        second in unicode_fragment(),
        third in unicode_fragment(),
        whitespace in proptest::sample::select(vec!["  ", "\t ", "\n\t", " \r\n "]),
        language in proptest::sample::select(vec!["en", "fr-CA", "ja", "th", "zh-Hant", "ar"]),
        positions in any::<[u8; 2]>(),
        backwards in any::<bool>(),
        selection_budget in 0usize..45,
        context_budget in 0usize..45,
        context_sentences in 0usize..4,
    ) {
        let book = book_with_inline_and_chapter_boundaries(first, second, third, whitespace);
        let extracted = EpubDocument::new(book).extract().unwrap();
        let plaintext = extracted.piece(PIECE).unwrap().text().to_owned();
        let txt = TxtDocument::new(plaintext.as_str()).extract().unwrap();
        let language = language.parse::<LanguageTag>().unwrap();
        let epub = extracted.segment(Some(language.clone()));
        let txt = txt.segment(Some(language));
        let extracted = epub.extracted_document();
        let piece = extracted.piece(PIECE).unwrap();
        let plaintext = piece.text();
        let map = piece.source_map();
        let document_end = TextOffset(plaintext.len() as u64);
        let document_chars = plaintext.chars().count();

        // Draw arbitrary equivalent positions only from exact anchors. Exercise
        // generated and collapsed whitespace separately, with explicit offsets.
        let exact: Vec<_> = plaintext
            .char_indices()
            .map(|(offset, _)| TextOffset(offset as u64))
            .chain(std::iter::once(document_end))
            .filter_map(|offset| {
                let (before, after) = map.get_source_locations(offset);
                let (before, after) = (before?, after?);
                let round_trip = (Some(offset), Some(offset));
                (map.get_text_offsets(before.clone()) == round_trip
                    && map.get_text_offsets(after.clone()) == round_trip)
                    .then_some((offset, before, after))
            })
            .collect();
        prop_assert!(!exact.is_empty(), "the fixture has no exactly mapped positions");
        let mut indices = positions.map(|position| usize::from(position) % exact.len());
        indices.sort_unstable();
        let (start, _, start_after) = &exact[indices[0]];
        let (end, end_before, _) = &exact[indices[1]];
        let end_source = if start == end { start_after } else { end_before };

        let package = || vec![test_step(6), test_step(2)];
        let read_caret = cfi_location(
            package(),
            vec![test_step(2), test_step(2), test_step(2), test_step(1)],
            Some(1),
            1,
        );
        let this_caret = cfi_location(
            package(),
            vec![test_step(2), test_step(2), test_step(6), test_step(1)],
            Some(1),
            6,
        );
        let collapsed_whitespace = cfi_location(
            package(),
            vec![test_step(2), test_step(2), test_step(7)],
            Some(1),
            10,
        );
        let this_end = TextOffset("Read this".len() as u64);
        let first_start = TextOffset("Read this ".len() as u64);
        prop_assert_eq!(
            map.get_text_offsets(collapsed_whitespace.clone()),
            (Some(this_end), Some(first_start)),
        );

        for (start_source, end_source, start, end) in [
            (start_after, end_source, *start, *end),
            (&read_caret, &read_caret, TextOffset(1), TextOffset(1)),
            (&this_caret, &this_caret, TextOffset(6), TextOffset(6)),
            (&this_caret, &collapsed_whitespace, TextOffset(6), this_end),
            (&this_caret, &exact.last().unwrap().1, TextOffset(6), document_end),
        ] {
            let (anchor_source, focus_source, anchor, focus) = if backwards {
                (end_source, start_source, end, start)
            } else {
                (start_source, end_source, start, end)
            };
            for (selection_budget, context_budget) in [
                (selection_budget, context_budget),
                (document_chars, document_chars),
            ] {
                let epub_result = epub.select(
                    PIECE,
                    anchor_source.clone(),
                    focus_source.clone(),
                    selection_budget,
                    context_sentences,
                    context_budget,
                );
                let txt_result =
                    txt.select(PIECE, anchor, focus, selection_budget, context_sentences, context_budget);
                prop_assert_eq!(
                    epub_result.is_some(),
                    txt_result.is_some(),
                    "request {:?}",
                    (anchor, focus)
                );
                let (Some(epub_result), Some(txt_result)) = (epub_result, txt_result) else {
                    continue;
                };

                prop_assert_eq!(epub_result.requested.text, txt_result.requested.text);
                for (epub_range, txt_range) in [
                    (&epub_result.actual, &txt_result.actual),
                    (&epub_result.contextual, &txt_result.contextual),
                ] {
                    prop_assert_eq!(epub_range.text, txt_range.text);
                    let (_, start_after) = map.get_source_locations(epub_range.text.start);
                    let (end_before, _) = map.get_source_locations(epub_range.text.end);
                    prop_assert!(start_after.as_ref() == Some(&epub_range.source.start));
                    prop_assert!(end_before.as_ref() == Some(&epub_range.source.end));
                }
                if epub_result.text == "Read" {
                    prop_assert!(
                        epub_result.actual.source.end
                            == cfi_location(
                                package(),
                                vec![
                                    test_step(2),
                                    test_step(2),
                                    test_step(2),
                                    test_step(1),
                                ],
                                Some(4),
                                4,
                            )
                    );
                }
                if epub_result.text == "this" {
                    prop_assert!(
                        epub_result.actual.source.start
                            == cfi_location(
                                package(),
                                vec![
                                    test_step(2),
                                    test_step(2),
                                    test_step(6),
                                    test_step(1),
                                ],
                                Some(0),
                                5,
                            )
                    );
                }
                prop_assert_eq!(
                    (epub_result.before, epub_result.text, epub_result.after),
                    (txt_result.before, txt_result.text, txt_result.after),
                );
            }
        }
    }
}
