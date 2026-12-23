//! Turns source gestures into word or sentence selections with nearby context.

use std::range::Range;

use crate::{
    Document, PieceId, SourceMap, SourceSpan, TextOffset, TextSpan, segmentation::SegmentedDocument,
};

#[cfg(test)]
mod tests;

/// Direction from the gesture's anchor to its focus, independent of range order.
#[derive(Clone, Copy)]
pub enum SelectionDirection {
    /// The focus is at or after the anchor, including a caret.
    Forwards,
    /// The focus is before the anchor.
    Backwards,
}

/// A normalized selection range in one piece's source coordinates and plaintext
/// byte offsets.
pub struct SelectionRange<D: Document> {
    source: SourceSpan<D>,
    text: TextSpan,
}

impl<D: Document> SelectionRange<D> {
    /// Keeps the original source range and snaps its plaintext edges inward.
    /// A drag must cover mapped text; a caret must be at a mapped source anchor.
    fn from_source(source: SourceSpan<D>, map: &SourceMap<D>) -> Option<Self> {
        let is_caret = source.start == source.end;
        let (before_start, after_start) = map.get_text_offsets(source.start.clone());
        let start = after_start?;
        let end = if is_caret {
            before_start?
        } else {
            map.get_text_offsets(source.end.clone()).0?
        };

        // Snap inwards. A drag that covers no mapped text is not a click.
        if start > end || (start == end && !is_caret) {
            return None;
        }
        if is_caret {
            // The two lookups can also agree across skipped markup. Only keep
            // the caret if it is one of the actual source anchors.
            let (before, after) = map.get_source_locations(start);
            if before.as_ref() != Some(&source.start) && after.as_ref() != Some(&source.start) {
                return None;
            }
        }

        Some(Self {
            source,
            text: Range::from(start..end),
        })
    }

    /// Keeps the normalized plaintext span and snaps its source edges inward.
    /// Requires distinct, ordered source endpoints.
    fn from_text(text: TextSpan, map: &SourceMap<D>) -> Option<Self> {
        // At a shared boundary, start in the following run and end in the
        // preceding run. This also snaps endpoints inside generated text inward.
        let (_, start) = map.get_source_locations(text.start);
        let (end, _) = map.get_source_locations(text.end);
        let (start, end) = (start?, end?);
        if start >= end {
            return None;
        }

        Some(Self {
            source: Range::from(start..end),
            text,
        })
    }
}

/// A translation selection within one piece, with the user's request, the
/// adjusted selection, and the adjusted selection plus context.
///
/// Source and text spans use coordinates local to the selected piece.
pub struct Selection<D: Document> {
    piece: PieceId,
    direction: SelectionDirection,
    requested: SelectionRange<D>,
    actual: SelectionRange<D>,
    contextual: SelectionRange<D>,
    text: String,
    before: String,
    after: String,
}

impl<D: Document> Selection<D> {
    /// The piece containing the selection.
    pub fn piece(&self) -> PieceId {
        self.piece
    }

    /// The text to translate.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The plaintext immediately before the selection.
    pub fn before(&self) -> &str {
        &self.before
    }

    /// The plaintext immediately after the selection.
    pub fn after(&self) -> &str {
        &self.after
    }
}

impl<D: Document> SegmentedDocument<D> {
    /// Expands a reader's drag to whole words or sentences and includes surrounding context.
    ///
    /// `piece` is the piece containing both source locations.
    /// `anchor` is where the drag started and `focus` is its current or final position.
    /// All ranges and returned context stay inside that piece.
    /// All returned ranges are normalized; drag direction determines which edge
    /// of the actual selection is trimmed.
    ///
    /// `max_selection_chars` limits the actual selection. `max_additional_context_chars`
    /// is a separate, shared limit for the text before and after it, including
    /// up to `context_sentences` neighboring sentences on each side. Both limits
    /// count Unicode scalar values, including whitespace and punctuation.
    ///
    /// Returns `None` when no selectable text fits within the selection budget.
    pub fn select(
        &self,
        piece: PieceId,
        anchor: D::SourceLocation,
        focus: D::SourceLocation,
        max_selection_chars: usize,
        context_sentences: usize,
        max_additional_context_chars: usize,
    ) -> Option<Selection<D>> {
        let direction = if anchor <= focus {
            SelectionDirection::Forwards
        } else {
            SelectionDirection::Backwards
        };

        let source = match direction {
            SelectionDirection::Forwards => Range::from(anchor..focus),
            SelectionDirection::Backwards => Range::from(focus..anchor),
        };
        let document = self.extracted_document();
        let extracted_piece = document.piece(piece)?;
        let map = extracted_piece.source_map();
        let requested = SelectionRange::from_source(source, map)?;

        let actual = SelectionRange::from_text(
            self.request_selection(piece, &requested.text, direction, max_selection_chars)?,
            map,
        )?;

        let contextual = SelectionRange::from_text(
            self.get_context(
                piece,
                &actual.text,
                context_sentences,
                max_additional_context_chars,
            )?,
            map,
        )?;

        let plaintext = extracted_piece.text();
        let start = actual.text.start.0 as usize;
        let end = actual.text.end.0 as usize;
        let text = plaintext.get(start..end)?.to_owned();
        let before = plaintext
            .get(contextual.text.start.0 as usize..start)?
            .to_owned();
        let after = plaintext
            .get(end..contextual.text.end.0 as usize)?
            .to_owned();

        Some(Selection {
            piece,
            direction,
            requested,
            actual,
            contextual,
            text,
            before,
            after,
        })
    }

    /// Snaps the normalized, half-open request outwards to intersecting whole words.
    ///
    /// A click inside a word selects that word; a request that hits only whitespace
    /// or punctuation selects nothing. A selection within one sentence may be
    /// partial. If it intersects multiple sentences, expand to include them all
    /// in full. Ending exactly at the next sentence's start does not include it.
    ///
    /// Trim from the focus edge until the selection fits `max_selection_chars`:
    /// remove later text for a forward drag and earlier text for a backward drag.
    /// Remove whole sentences while more than one remains. If the last sentence
    /// still exceeds the budget, trim whole words within its overlap with the
    /// original word-snapped request so the first word touched remains selected.
    /// A sentence boundary inside a word cannot be used as a selection edge.
    /// Return `None` when the budget is zero or no allowed span keeps the first
    /// word within budget.
    fn request_selection(
        &self,
        piece: PieceId,
        request: &TextSpan,
        direction: SelectionDirection,
        max_selection_chars: usize,
    ) -> Option<TextSpan> {
        let all_words = self.word_boundaries(piece)?;
        let mut words = &all_words[overlapping_indices(all_words, request)];
        let snapped = covering_span(words)?;
        let plaintext = self.extracted_document().piece(piece)?.text();

        let sentences = self.sentence_boundaries(piece)?;
        let touched = overlapping_indices(sentences, &snapped);
        if touched.len() > 1 {
            let anchor_word = match direction {
                SelectionDirection::Forwards => words.first()?,
                SelectionDirection::Backwards => words.last()?,
            };
            if let Some(whole) = fitting_sentences(
                plaintext,
                sentences,
                touched.clone(),
                all_words,
                direction,
                max_selection_chars,
            ) && contains_span(&whole, anchor_word)
            {
                return Some(whole);
            }

            // The anchor sentence did not fit in full. Restart at the
            // original anchor word, excluding words outside that sentence.
            let anchor_sentence = match direction {
                SelectionDirection::Forwards => &sentences[touched.start],
                SelectionDirection::Backwards => &sentences[touched.end - 1],
            };
            if !contains_span(anchor_sentence, anchor_word) {
                return None;
            }
            words = contained_spans(words, anchor_sentence);
        }

        covering_span(spans_within_budget(
            plaintext,
            words,
            direction,
            max_selection_chars,
        ))
    }

    /// Expands a normalized selection to its enclosing sentences plus up to
    /// `context_sentences` additional sentences on each side.
    ///
    /// Selecting “pretty” in “This is a sentence. It's pretty short. And this is
    /// more text.” includes the rest of its sentence even when `context_sentences`
    /// is zero. With one sentence of context and enough budget, it includes all
    /// three sentences. Selecting the entire middle sentence follows the same rule.
    ///
    /// Apply `max_additional_context_chars` to both sides together, trimming distant
    /// sentences first and then whole words in the enclosing context if needed.
    /// Keep the nearest context first, alternating sides with the preceding side
    /// first. The actual selection stays intact, and a zero budget adds no
    /// context. Drag direction does not affect context.
    fn get_context(
        &self,
        piece: PieceId,
        selected: &TextSpan,
        context_sentences: usize,
        max_additional_context_chars: usize,
    ) -> Option<TextSpan> {
        let sentences = self.sentence_boundaries(piece)?;
        let touched = overlapping_indices(sentences, selected);
        if max_additional_context_chars == 0 || touched.is_empty() {
            return Some(*selected);
        }

        let plaintext = self.extracted_document().piece(piece)?.text();
        let words = self.word_boundaries(piece)?;
        let mut enclosing = Range::from(
            sentences[touched.start].start.min(selected.start)
                ..sentences[touched.end - 1].end.max(selected.end),
        );
        // If ICU puts a sentence edge inside a word, leave that fragment out
        // unless the neighboring context can include the whole word.
        if let Some(word) = word_split_at(words, enclosing.start) {
            enclosing.start = word.end.min(selected.start);
        }
        if let Some(word) = word_split_at(words, enclosing.end) {
            enclosing.end = word.start.max(selected.end);
        }

        let enclosing_budget = remaining_char_budget(
            plaintext,
            enclosing.start,
            selected.start,
            max_additional_context_chars,
        )
        .and_then(|budget| remaining_char_budget(plaintext, selected.end, enclosing.end, budget));

        if let Some(budget) = enclosing_budget {
            let first = touched.start.saturating_sub(context_sentences);
            let last = touched
                .end
                .saturating_add(context_sentences)
                .min(sentences.len());
            let before = sentences[first..touched.start]
                .iter()
                .rev()
                .map(|sentence| sentence.start)
                .filter(|&start| word_split_at(words, start).is_none());
            let after = sentences[touched.end..last]
                .iter()
                .map(|sentence| sentence.end)
                .filter(|&end| word_split_at(words, end).is_none());
            return Some(expand_context(plaintext, enclosing, before, after, budget));
        }

        let before = contained_spans(words, &Range::from(enclosing.start..selected.start))
            .iter()
            .rev()
            .map(|word| word.start)
            .chain(std::iter::once(enclosing.start));
        let after = contained_spans(words, &Range::from(selected.end..enclosing.end))
            .iter()
            .map(|word| word.end)
            .chain(std::iter::once(enclosing.end));
        Some(expand_context(
            plaintext,
            *selected,
            before,
            after,
            max_additional_context_chars,
        ))
    }
}

/// Expands toward nearest-first candidates on each side, trying the preceding
/// side first in each round. Both sides draw from the same character budget.
fn expand_context(
    plaintext: &str,
    mut context: TextSpan,
    mut before: impl Iterator<Item = TextOffset>,
    mut after: impl Iterator<Item = TextOffset>,
    mut budget: usize,
) -> TextSpan {
    let mut can_expand_before = true;
    let mut can_expand_after = true;
    while budget > 0 && (can_expand_before || can_expand_after) {
        can_expand_before = can_expand_before
            && extend_context_edge(plaintext, &mut context.start, before.next(), &mut budget);
        can_expand_after = can_expand_after
            && extend_context_edge(plaintext, &mut context.end, after.next(), &mut budget);
    }
    context
}

/// Moves one edge and charges its added text to the budget. Returns `false`
/// if that side has no candidate or the next candidate does not fit.
fn extend_context_edge(
    plaintext: &str,
    edge: &mut TextOffset,
    candidate: Option<TextOffset>,
    budget: &mut usize,
) -> bool {
    let Some(candidate) = candidate else {
        return false;
    };
    let Some(remaining) = remaining_char_budget(plaintext, *edge, candidate, *budget) else {
        // Farther candidates on this side also include the text that didn't fit.
        return false;
    };
    *edge = candidate;
    *budget = remaining;
    true
}

/// Subtracts the Unicode scalar count between two UTF-8 boundaries in either
/// order. Returns `None` if the text exceeds the budget.
fn remaining_char_budget(
    plaintext: &str,
    a: TextOffset,
    b: TextOffset,
    budget: usize,
) -> Option<usize> {
    let text = &plaintext[a.min(b).0 as usize..a.max(b).0 as usize];
    let (bytes, chars) = chars_within_budget(text, SelectionDirection::Forwards, budget);
    (bytes == text.len()).then_some(budget - chars)
}

/// Finds the word whose interior contains the offset. An endpoint does not
/// split a word.
fn word_split_at(words: &[TextSpan], offset: TextOffset) -> Option<&TextSpan> {
    let next = words.partition_point(|word| word.end <= offset);
    words.get(next).filter(|word| word.start < offset)
}

/// Expands a nonempty range of touched sentences past edges that split words,
/// then trims whole sentences from the focus side to fit the budget.
/// Returns `None` if no span fits without splitting a word.
fn fitting_sentences(
    plaintext: &str,
    sentences: &[TextSpan],
    touched: std::ops::Range<usize>,
    words: &[TextSpan],
    direction: SelectionDirection,
    max_chars: usize,
) -> Option<TextSpan> {
    let splits_word = |offset| word_split_at(words, offset).is_some();
    // Extend across any sentence edges that land inside a word. Those
    // sentences have to be selected or dropped together.
    let first = sentences[..=touched.start]
        .iter()
        .rposition(|sentence| !splits_word(sentence.start))?;
    let last_touched = touched.end - 1;
    let last = last_touched
        + sentences[last_touched..]
            .iter()
            .position(|sentence| !splits_word(sentence.end))?;
    let fitting = spans_within_budget(plaintext, &sentences[first..=last], direction, max_chars);
    match direction {
        SelectionDirection::Forwards => {
            let end = fitting
                .iter()
                .rfind(|sentence| !splits_word(sentence.end))?
                .end;
            Some(Range::from(sentences[first].start..end))
        }
        SelectionDirection::Backwards => {
            let start = fitting
                .iter()
                .find(|sentence| !splits_word(sentence.start))?
                .start;
            Some(Range::from(start..sentences[last].end))
        }
    }
}

/// Finds intersecting spans in a sorted, non-overlapping list. A caret counts
/// only if it falls strictly inside a span.
fn overlapping_indices(spans: &[TextSpan], range: &TextSpan) -> std::ops::Range<usize> {
    let first = spans.partition_point(|span| span.end <= range.start);
    // Strict comparisons also handle clicks: only a span with the caret
    // strictly inside it can intersect an empty request.
    let count = spans[first..].partition_point(|span| span.start < range.end);
    first..first + count
}

/// Checks full containment, allowing either endpoint to coincide.
fn contains_span(outer: &TextSpan, inner: &TextSpan) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// Covers the ordered spans and the gaps between them, or returns `None`
/// for an empty slice.
fn covering_span(spans: &[TextSpan]) -> Option<TextSpan> {
    Some(Range::from(spans.first()?.start..spans.last()?.end))
}

/// Borrows the spans wholly inside the range from a sorted, non-overlapping list.
fn contained_spans<'a>(spans: &'a [TextSpan], range: &TextSpan) -> &'a [TextSpan] {
    let first = spans.partition_point(|span| span.start < range.start);
    let count = spans[first..].partition_point(|span| span.end <= range.end);
    &spans[first..first + count]
}

/// Keeps whole spans that fit from the anchor side, counting Unicode scalars
/// in both the spans and the gaps.
fn spans_within_budget<'a>(
    plaintext: &str,
    spans: &'a [TextSpan],
    direction: SelectionDirection,
    max_chars: usize,
) -> &'a [TextSpan] {
    let Some(mut window) = covering_span(spans) else {
        return &[];
    };
    let text = &plaintext[window.start.0 as usize..window.end.0 as usize];
    let (bytes, _) = chars_within_budget(text, direction, max_chars);
    match direction {
        SelectionDirection::Forwards => window.end.0 = window.start.0 + bytes as u64,
        SelectionDirection::Backwards => window.start.0 = window.end.0 - bytes as u64,
    }
    contained_spans(spans, &window)
}

/// Returns the byte length and Unicode scalar count of the prefix (forwards)
/// or suffix (backwards) that fits.
fn chars_within_budget(
    text: &str,
    direction: SelectionDirection,
    max_chars: usize,
) -> (usize, usize) {
    let mut chars = text.chars();
    let count = match direction {
        SelectionDirection::Forwards => chars.by_ref().take(max_chars).count(),
        SelectionDirection::Backwards => chars.by_ref().rev().take(max_chars).count(),
    };
    (text.len() - chars.as_str().len(), count)
}
