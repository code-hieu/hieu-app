//! Pending selection cases. Enable each test when its assertions are implemented.

#[test]
#[ignore]
fn normalizes_drag_ranges_and_preserves_direction() {
    // Drag over the same passage in both directions without trimming. The
    // requested, actual, and contextual ranges should match in document order,
    // while the recorded directions should differ.
}

#[test]
#[ignore]
fn expands_partial_words_at_both_ends() {
    // Start and end inside different words in one sentence. Include both whole
    // words and the text between them, without expanding to the whole sentence.
}

#[test]
#[ignore]
fn clicking_inside_a_word_selects_the_whole_word() {
    // Use the same source location for anchor and focus, strictly inside a word.
    // The actual selection should contain that whole word.
}

#[test]
#[ignore]
fn whitespace_and_punctuation_alone_are_not_selectable() {
    // Try a click and a drag confined to whitespace or standalone punctuation.
    // Neither should select a nearby word.
}

#[test]
#[ignore]
fn empty_document_has_no_selection() {
    // Request a selection in an empty document. Return None even with nonzero
    // selection and context budgets.
}

#[test]
#[ignore]
fn ending_at_the_next_sentence_start_excludes_that_sentence() {
    // End a drag exactly where the next sentence starts. The half-open request
    // should not intersect that sentence or expand to include any of its words.
}

#[test]
#[ignore]
fn crossing_sentence_boundaries_selects_whole_sentences() {
    // Begin inside the first sentence and end inside the third with enough
    // budget. The actual selection should contain all three complete sentences.
}

#[test]
#[ignore]
fn single_sentence_selection_trims_words_from_the_focus_edge() {
    // Limit a single-sentence drag to fewer characters than the snapped range.
    // A forward drag should keep the first whole words; a backward drag should
    // keep the last whole words. Neither should cut a word in half.
}

#[test]
#[ignore]
fn multi_sentence_selection_trims_whole_sentences_from_the_focus_edge() {
    // Give a forward and backward drag a budget that fits two of three
    // sentences. Drop the final sentence going forward and the first going
    // backward, without retaining a fragment of the dropped sentence.
}

#[test]
#[ignore]
fn trimming_the_last_sentence_keeps_the_first_word_touched() {
    // Start partway through a long sentence and drag into another. Once only
    // the anchor sentence remains and is still over budget, trim whole words
    // within the original word-snapped overlap. Test both drag directions so
    // words beyond the anchor cannot displace the first word touched.
}

#[test]
#[ignore]
fn zero_selection_budget_returns_no_selection() {
    // Drag over selectable words with max_selection_chars set to zero. Context
    // budget should not make the request selectable.
}

#[test]
#[ignore]
fn oversized_anchor_word_returns_no_selection() {
    // Start on a word that exceeds max_selection_chars by itself and drag
    // toward shorter words. Return None rather than cutting or skipping it.
}

#[test]
#[ignore]
fn character_budgets_count_unicode_scalars_whitespace_and_punctuation() {
    // Use multibyte letters, a base letter plus a combining mark, spaces, and
    // punctuation. Check exact-limit and one-character-short cases: count
    // Unicode scalar values in the returned slices, not bytes or graphemes.
}

#[test]
#[ignore]
fn drag_endpoints_in_unmapped_source_gaps_snap_inward() {
    // Drag from an unmapped region before visible text to an unmapped region
    // after it. Map the lower endpoint forward and the upper endpoint backward
    // before expanding the requested plaintext range.
}

#[test]
#[ignore]
fn drag_wholly_inside_an_unmapped_gap_returns_no_selection() {
    // Put both drag endpoints within the same unmapped source region between
    // visible words. The request should not pick either neighboring word.
}

#[test]
#[ignore]
fn source_ranges_use_the_inward_anchors_at_shared_boundaries() {
    // Map actual and contextual ranges whose endpoints have two source
    // positions at inline joins. Use the following node for each range start
    // and the preceding node for each range end.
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
    // together. Their combined character count must fit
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
