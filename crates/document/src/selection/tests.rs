//! Pending selection cases. Enable each test when its assertions are implemented.

use crate::{
    Document, SourceMap, TextOffset,
    epub::{EpubDocument, tests::location},
    txt::TxtDocument,
};

use super::{
    SelectionDirection::{Backwards, Forwards},
    SelectionRange,
};

fn requested_text(
    plaintext: &str,
    request: std::ops::Range<usize>,
    direction: super::SelectionDirection,
    max_selection_chars: usize,
) -> Option<&str> {
    let document = TxtDocument::new(plaintext).extract().unwrap().segment(None);
    let request = (TextOffset(request.start as u64)..TextOffset(request.end as u64)).into();
    let actual = document.request_selection(&request, direction, max_selection_chars)?;
    Some(&plaintext[actual.start.0 as usize..actual.end.0 as usize])
}

#[test]
fn sentence_trimming_does_not_split_a_word() {
    let text = "שלום.World is big. Another!";
    let document = TxtDocument::new(text).extract().unwrap().segment(None);
    assert!(document.word_boundaries()[0].end > document.sentence_boundaries()[0].end);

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
#[ignore]
fn normalizes_drag_ranges_and_preserves_direction() {
    // Drag over the same passage in both directions without trimming. The
    // requested, actual, and contextual ranges should match in document order,
    // while the recorded directions should differ.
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
    let document = TxtDocument::new("").extract().unwrap().segment(None);
    assert!(
        document
            .select(TextOffset(0), TextOffset(0), 20, 1, 20)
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
        .segment(None);
    assert!(
        document
            .select(TextOffset(1), TextOffset(11), 0, 2, 100)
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
#[ignore]
fn zero_neighboring_sentences_still_allows_enclosing_sentence_context() {
    // Select one word with context_sentences set to zero and a generous
    // max_additional_context_chars. Include the rest of the enclosing sentence
    // but none of its neighbors. If the full sentence is already selected,
    // both before and after should be empty.
}

#[test]
#[ignore]
fn neighboring_context_is_limited_on_each_side_and_at_document_edges() {
    // Request one neighboring sentence on each side. In the middle of the
    // document, include both neighbors if they fit. At the beginning and end,
    // include only the available side without adding extra sentences elsewhere.
}

#[test]
#[ignore]
fn context_trims_distant_sentences_before_trimming_enclosing_words() {
    // With a tight max_additional_context_chars, drop outer context sentences
    // first. If the remainder of the enclosing sentence still exceeds the
    // budget, remove whole context words from the outside without trimming
    // the actual selection.
}

#[test]
#[ignore]
fn before_and_after_share_one_context_budget_independent_of_selection() {
    // Choose context on both sides that would fit individually but not
    // together. Their combined count of Unicode scalar values, including
    // punctuation and whitespace, must fit
    // max_additional_context_chars; unused selection budget must not enlarge it.
}

#[test]
#[ignore]
fn zero_context_budget_leaves_only_the_actual_selection() {
    // Set max_additional_context_chars to zero even though enclosing text and
    // neighboring sentences are available. Both context strings should be empty
    // and the contextual range should equal the actual range.
}

#[test]
#[ignore]
fn selection_and_context_strings_partition_the_contextual_range() {
    // Check that before, text, and after match contiguous plaintext slices
    // from their ranges and concatenate to the contextual text, including
    // punctuation and any generated separators.
}
