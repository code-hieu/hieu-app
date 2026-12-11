use std::range::Range;

use crate::{Document, SourceSpan, TextSpan, segmentation::SegmentedDocument};

#[cfg(test)]
mod tests;

#[derive()]
pub enum SelectionDirection {
    Forwards,
    Backwards,
}

pub struct SelectionRange<D: Document> {
    source: SourceSpan<D>,
    text: TextSpan,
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
    // Takes a requested text selection and expands it to contain whole words
    // and sentences according to the rules on SegmentedDocument::request_selection.
    // This is meant to take UI click-and-drag text selection input pretty directly,
    // so while `start` and `end` refer to the endpoints of the user-requested selection,
    // they don't necessarily refer to the earliest and latest endpoints in the document,
    // respectively--`start` refersto the first point the user initiated the click-and-drag,
    // and `end` refers to the current cursor position or last point. So a user can select
    // text backwards just as easily as forwards. `start` may be a position later in the
    // document than `end` in that case.
    //
    // NOTE: I've just realized that since the spans are based on std::range::Range, they can't
    // actually go backwards, I think. So I think we'll need to create our own Range type (probably
    // should call it something else) that relaxes that restriction.
    pub fn select(
        &self,
        start: D::SourceLocation,
        end: D::SourceLocation,
        max_words: usize,
        context_sentences: usize,
    ) -> Selection<D> {
        // `requested` should retain the "raw" ordering of start and end, so
        // that we can tell which direction the user is dragging when expanding
        // the selection.
        let direction = if start <= end {
            SelectionDirection::Forwards
        } else {
            SelectionDirection::Backwards
        };

        let requested = SelectionRange {
            source: match direction {
                SelectionDirection::Forwards => Range::from(start..end),
                SelectionDirection::Backwards => Range::from(end..start)
            },
            // Convert start and end to TextOffsets
            text: todo!(),
        };


        let actual = {
            let text = self.request_selection(&requested.text, direction, max_words);
            let source = todo!(); // Convert `text` TextSpan back into a SourceSpan
            SelectionRange { text, source }
        };

        let contextual = {
            let text = self.get_context(&actual.text, context_sentences);
            let source = todo!(); // Convert `text` TextSpan back into a SourceSpan
        };

        let text = todo!(); // All the plaintext inside actual.text
        let before = todo!(); // All the plaintext between the start of contextual.text and the
        // start of actual.text
        let after = todo!(); // All the plaintext between the end of actual.text and end of
        // contextual.text

        Selection {
            direction,
            requested,
            actual,
            contextual,
            text,
            before,
            after,
        }
    }

    // Expand `request` that the returned TextSpan has the following invariants:
    //  - Only whole words may be selected, no partials
    //  - Multiple partial sentences may not be selected. Selecting part of one
    //    sentence is allowed, but if a selection crosses a sentence boundary, the
    //    selection must be expanded so that the entire sentence BEFORE and the entire
    //    sentence AFTER the boundary are selected. If more sentence boundaries are
    //    crossed, the selection must be expanded further to include that whole sentence
    //    as well.
    //  - If the expanded selection exceeds max_words:
    //    - We will cut off words and sentences to keep the selected words at or under max_words.
    //      Text should be cut off at the *end* of the selection in the direction the user is selecting.
    //      So if the user is selecting backwards (text.start is after text.end in the document), we
    //      will cut off/deselect text earlier in the selection. If going forwards, deselect at the
    //      end.
    //    - If the requested selection is within a single sentence, walk backwardsd along word
    //    boundaries from `request.end`, cutting off words until max_words is respected.
    //    - If the requested selection crosses a sentence boundary, then walk sentence boundaries
    //    backwards from the end of the selection, cutting whole sentences off until max_words
    //    is respected. Never cut off partial sentences, as that would violate the "multiple partial
    //    sentences may not be selected" constraint.
    // This should return a normalized TextSpan--meaning that the start should be earlier in the
    // document and the end should be later, regardless of the direction of `request`.
    fn request_selection(
        &self,
        request: &TextSpan,
        direction: SelectionDirection,
        max_words: usize,
    ) -> TextSpan {
        todo!()
    }

    // Expands a selection outwards by the requested number of sentences in either direction. If a selection
    // is within a sentence, the rest of that sentence before and after the selection does not count
    // against sentences_before and sentences_after. So:
    // "This is a sentence. It's pretty short. And this is more text."
    // If the word "pretty" is selected, and sentences_around is 1, the selection should expand
    // to the ends of the whole string. If it's 0, it should just select the whole "It's pretty short"
    // sentence. If a whole sentence like "It's pretty short" is already selected and the expansion
    // is set to 0, then that should remain the whole selection. If expansion is 1, then the whole
    // thing should be selected again.
    // This should only operate on normalized TextSpan, which `selected` should already be.
    fn get_context(&self, selected: &TextSpan, sentences_around: usize) -> TextSpan {
        todo!()
    }
}
