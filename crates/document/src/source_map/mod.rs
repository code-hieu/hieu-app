//! Maps unchanged text runs between plaintext and document-specific coordinates.

use std::{
    cmp::Ordering,
    collections::BTreeMap,
    ops::Bound::{Excluded, Included, Unbounded},
    range::Range,
};

use super::{Document, TextOffset, TextSpan};

#[cfg(test)]
mod tests;

/// Why a text run could not be registered. Rejection leaves the map unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapRunError {
    /// The run contains no text.
    EmptyRun,
    /// The end of the run cannot be represented in one of the coordinate systems.
    OffsetOverflow,
    /// The run overlaps an existing run in plaintext or source coordinates.
    OverlappingRun,
}

/// Maps source locations to plaintext UTF-8 byte offsets and back for one
/// contiguous coordinate space, such as one extracted piece.
///
/// Runs have disjoint interiors. Their endpoints are mapped and may touch,
/// so a plaintext boundary can have multiple source locations.
/// Each coordinate has its own index; run order can differ between them.
pub struct SourceMap<D: Document> {
    runs: Vec<SourceRun<D::SourceLocation>>,
    by_text_start: BTreeMap<TextOffset, usize>,
    by_source_start: BTreeMap<D::SourceLocation, usize>,
}

impl<D: Document> SourceMap<D> {
    /// Creates a map with no runs or mapped endpoints.
    pub fn empty() -> Self {
        Self {
            runs: Vec::new(),
            by_text_start: BTreeMap::new(),
            by_source_start: BTreeMap::new(),
        }
    }

    /// Registers unchanged text from one contiguous source region.
    ///
    /// Leave generated text and skipped source regions between runs. Runs may
    /// be added in any order. Endpoints may touch, but interiors must be disjoint
    /// in both coordinate systems.
    pub fn map_run(
        &mut self,
        text_start: TextOffset,
        source_start: D::SourceLocation,
        text: &str,
    ) -> Result<(), MapRunError> {
        if text.is_empty() {
            return Err(MapRunError::EmptyRun);
        }

        let text_end = TextOffset(
            text_start
                .0
                .checked_add(text.len() as u64)
                .ok_or(MapRunError::OffsetOverflow)?,
        );
        let is_ascii = text.is_ascii();
        let source_length = if is_ascii {
            text.len()
        } else {
            text.chars().map(D::source_char_width).sum()
        };
        let source_end =
            D::advance_source(&source_start, source_length).ok_or(MapRunError::OffsetOverflow)?;

        let text_overlaps = self
            .by_text_start
            .range(..text_end)
            .next_back()
            .is_some_and(|(_, &index)| self.runs[index].text.end > text_start);
        let source_overlaps = self
            .by_source_start
            .range::<D::SourceLocation, _>((Unbounded, Excluded(&source_end)))
            .next_back()
            .is_some_and(|(_, &index)| self.runs[index].source.end > source_start);
        if text_overlaps || source_overlaps {
            return Err(MapRunError::OverlappingRun);
        }

        let index = self.runs.len();
        self.by_text_start.insert(text_start, index);
        self.by_source_start.insert(source_start.clone(), index);
        self.runs.push(SourceRun {
            text: (text_start..text_end).into(),
            source: (source_start..source_end).into(),
            non_ascii_text: (!is_ascii).then(|| text.into()),
        });
        Ok(())
    }

    /// Returns the lowest and highest source locations at an exact match.
    /// Otherwise returns the nearest mapped locations before and after the
    /// query in plaintext order, using `None` for a missing side.
    pub fn get_source_locations(
        &self,
        text_offset: TextOffset,
    ) -> (Option<D::SourceLocation>, Option<D::SourceLocation>) {
        let before = self
            .by_text_start
            .range(..text_offset)
            .next_back()
            .map(|(_, &index)| &self.runs[index]);
        if let Some(run) = before.filter(|run| text_offset < run.text.end) {
            let distance = (text_offset.0 - run.text.start.0) as usize;
            let (before, after) = run.bracket::<D>(distance, |offset| offset.text_bytes);
            return (
                D::advance_source(&run.source.start, before.source_units),
                D::advance_source(&run.source.start, after.source_units),
            );
        }

        let after = self
            .by_text_start
            .range(text_offset..)
            .next()
            .map(|(_, &index)| &self.runs[index]);
        bracket_endpoints(
            &text_offset,
            before.map(|run| (&run.text.end, &run.source.end)),
            after.map(|run| (&run.text.start, &run.source.start)),
        )
    }

    /// Returns the lowest and highest text offsets at an exact match.
    /// Otherwise returns the nearest mapped offsets before and after the
    /// query in source order, using `None` for a missing side.
    pub fn get_text_offsets(
        &self,
        source_loc: D::SourceLocation,
    ) -> (Option<TextOffset>, Option<TextOffset>) {
        let before = self
            .by_source_start
            .range::<D::SourceLocation, _>((Unbounded, Excluded(&source_loc)))
            .next_back()
            .map(|(_, &index)| &self.runs[index]);
        if let Some(run) = before.filter(|run| source_loc < run.source.end) {
            let Some(distance) = D::source_distance(&run.source.start, &source_loc) else {
                return (Some(run.text.start), Some(run.text.end));
            };
            let (before, after) = run.bracket::<D>(distance, |offset| offset.source_units);
            return (
                Some(TextOffset(run.text.start.0 + before.text_bytes as u64)),
                Some(TextOffset(run.text.start.0 + after.text_bytes as u64)),
            );
        }

        let after = self
            .by_source_start
            .range::<D::SourceLocation, _>((Included(&source_loc), Unbounded))
            .next()
            .map(|(_, &index)| &self.runs[index]);
        bracket_endpoints(
            &source_loc,
            before.map(|run| (&run.source.end, &run.text.end)),
            after.map(|run| (&run.source.start, &run.text.start)),
        )
    }
}

/// A contiguous mapped span with both endpoints included on each side.
struct SourceRun<L> {
    text: TextSpan,
    source: Range<L>,
    /// Only non-ASCII runs need stored text to convert character widths.
    non_ascii_text: Option<Box<str>>,
}

/// The same character boundary measured from the run's start in both units.
#[derive(Clone, Copy, Default)]
struct RunOffset {
    text_bytes: usize,
    source_units: usize,
}

impl<L> SourceRun<L> {
    /// Finds the character boundaries around a distance within this run,
    /// measured in the chosen coordinate. An exact match returns it twice.
    fn bracket<D: Document<SourceLocation = L>>(
        &self,
        distance: usize,
        coordinate: impl Fn(RunOffset) -> usize,
    ) -> (RunOffset, RunOffset) {
        let Some(text) = &self.non_ascii_text else {
            let exact = RunOffset {
                text_bytes: distance,
                source_units: distance,
            };
            return (exact, exact);
        };

        let mut before = RunOffset::default();
        for character in text.chars() {
            let after = RunOffset {
                text_bytes: before.text_bytes + character.len_utf8(),
                source_units: before.source_units + D::source_char_width(character),
            };
            match distance.cmp(&coordinate(after)) {
                Ordering::Less => return (before, after),
                Ordering::Equal => return (after, after),
                Ordering::Greater => before = after,
            }
        }
        (before, before)
    }
}

/// Resolves a query between runs or at their endpoints. Exact matches take
/// priority and are sorted by target coordinate; otherwise keep the nearest
/// endpoint from each side in query order.
fn bracket_endpoints<P: Ord, Q: Clone + Ord>(
    point: &P,
    before: Option<(&P, &Q)>,
    after: Option<(&P, &Q)>,
) -> (Option<Q>, Option<Q>) {
    match (
        before.filter(|(position, _)| *position == point),
        after.filter(|(position, _)| *position == point),
    ) {
        (Some((_, left)), Some((_, right))) => {
            (Some(left.min(right).clone()), Some(left.max(right).clone()))
        }
        (Some((_, exact)), None) | (None, Some((_, exact))) => {
            (Some(exact.clone()), Some(exact.clone()))
        }
        (None, None) => (
            before.map(|(_, value)| value.clone()),
            after.map(|(_, value)| value.clone()),
        ),
    }
}
