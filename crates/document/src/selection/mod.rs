use std::range::Range;

use crate::{Document, SourceMap, SourceSpan, TextSpan, segmentation::SegmentedDocument};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
pub enum SelectionDirection {
    Forwards,
    Backwards,
}

pub struct SelectionRange<D: Document> {
    source: SourceSpan<D>,
    text: TextSpan,
}

impl<D: Document> SelectionRange<D> {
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
}

pub struct Selection<D: Document> {
    direction: SelectionDirection,
    requested: SelectionRange<D>,
    actual: SelectionRange<D>,
    contextual: SelectionRange<D>,
    text: String,
    before: String,
    after: String,
}

impl<D: Document> SegmentedDocument<D> {
    /// Expands a reader's drag to whole words or sentences and includes surrounding context.
    ///
    /// `anchor` is where the drag started and `focus` is its current or final position.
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
        let requested =
            SelectionRange::from_source(source, self.extracted_document().source_map())?;

        let actual = {
            let text = self.request_selection(&requested.text, direction, max_selection_chars)?;
            // Map the normalized text range back to source: use the following
            // anchor for the start and the preceding anchor for the end.
            let source = todo!();
            SelectionRange { text, source }
        };

        let contextual = {
            let text = self.get_context(
                &actual.text,
                context_sentences,
                max_additional_context_chars,
            );
            let source = todo!(); // Use the same source endpoint bias as for `actual`.
            SelectionRange { text, source }
        };

        let text = todo!(); // Plaintext inside `actual.text`.
        let before = todo!(); // Plaintext from the start of `contextual.text` to the start of `actual.text`.
        let after = todo!(); // Plaintext from the end of `actual.text` to the end of `contextual.text`.

        Some(Selection {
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
    /// Return `None` if that word cannot fit or the budget is zero.
    fn request_selection(
        &self,
        request: &TextSpan,
        direction: SelectionDirection,
        max_selection_chars: usize,
    ) -> Option<TextSpan> {
        todo!()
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
    /// The actual selection stays intact, and a zero budget adds no context.
    /// Drag direction does not affect context.
    fn get_context(
        &self,
        selected: &TextSpan,
        context_sentences: usize,
        max_additional_context_chars: usize,
    ) -> TextSpan {
        todo!()
    }
}
