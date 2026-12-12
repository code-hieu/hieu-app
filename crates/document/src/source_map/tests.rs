use std::{convert::Infallible, ops::RangeInclusive};

use proptest::{prelude::*, sample::Index};

use super::{MapRunError, SourceMap};
use crate::{Document, DocumentMetadata, ExtractedDocument, TextOffset, epub};

/// A fixture document with a flat, 32-bit UTF-16 source coordinate space.
struct TestDocument;

impl Document for TestDocument {
    type SourceLocation = u32;
    type Error = Infallible;

    /// Returns an empty extraction; tests register runs directly.
    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        Ok(ExtractedDocument {
            metadata: DocumentMetadata {
                title: None,
                author: None,
                language: None,
            },
            plaintext: String::new(),
            source_map: SourceMap::empty(),
        })
    }

    /// Counts UTF-16 code units.
    fn source_char_width(character: char) -> usize {
        character.len_utf16()
    }

    /// Measures forward distance in the flat source space.
    fn source_distance(start: &u32, end: &u32) -> Option<usize> {
        end.checked_sub(*start).map(|distance| distance as usize)
    }

    /// Advances by UTF-16 units, rejecting 32-bit overflow.
    fn advance_source(start: &u32, distance: usize) -> Option<u32> {
        start.checked_add(u32::try_from(distance).ok()?)
    }
}

#[test]
fn empty_map_has_no_matches() {
    let map = SourceMap::<TestDocument>::empty();

    assert_eq!(map.get_source_locations(TextOffset(10)), (None, None));
    assert_eq!(map.get_text_offsets(10), (None, None));
}

#[test]
fn resolves_positions_and_endpoints_within_an_ascii_run() {
    let mut map = SourceMap::<TestDocument>::empty();
    map.map_run(TextOffset(10), 100, "hello").unwrap();

    assert_eq!(map.get_source_locations(TextOffset(5)), (None, Some(100)));
    for (text, source) in [(10, 100), (12, 102), (15, 105)] {
        let offset = TextOffset(text);
        assert_eq!(
            map.get_source_locations(offset),
            (Some(source), Some(source))
        );
        assert_eq!(map.get_text_offsets(source), (Some(offset), Some(offset)));
    }
    assert_eq!(map.get_source_locations(TextOffset(25)), (Some(105), None));
    assert_eq!(map.get_text_offsets(90), (None, Some(TextOffset(10))));
    assert_eq!(map.get_text_offsets(110), (Some(TextOffset(15)), None));
}

#[test]
fn brackets_gaps_using_the_order_of_the_queried_side() {
    let mut map = SourceMap::<TestDocument>::empty();
    map.map_run(TextOffset(20), 100, "last").unwrap();
    map.map_run(TextOffset(10), 200, "first").unwrap();

    assert_eq!(
        map.get_source_locations(TextOffset(17)),
        (Some(205), Some(100))
    );
    assert_eq!(
        map.get_text_offsets(150),
        (Some(TextOffset(24)), Some(TextOffset(10)))
    );
}

#[test]
fn returns_both_exact_matches_at_touching_endpoints() {
    let mut map = SourceMap::<TestDocument>::empty();
    map.map_run(TextOffset(10), 200, "first").unwrap();
    map.map_run(TextOffset(15), 100, "second").unwrap();
    map.map_run(TextOffset(25), 106, "third").unwrap();

    assert_eq!(
        map.get_source_locations(TextOffset(15)),
        (Some(100), Some(205))
    );
    assert_eq!(
        map.get_text_offsets(106),
        (Some(TextOffset(21)), Some(TextOffset(25)))
    );
}

#[test]
fn converts_utf16_units_and_brackets_partial_characters() {
    let mut map = SourceMap::<TestDocument>::empty();
    map.map_run(TextOffset(10), 100, "aé😀z").unwrap();

    for (text, source) in [(11, 101), (13, 102), (17, 104), (18, 105)] {
        let offset = TextOffset(text);
        assert_eq!(
            map.get_source_locations(offset),
            (Some(source), Some(source))
        );
        assert_eq!(map.get_text_offsets(source), (Some(offset), Some(offset)));
    }
    assert_eq!(
        map.get_source_locations(TextOffset(12)),
        (Some(101), Some(102))
    );
    assert_eq!(
        map.get_source_locations(TextOffset(14)),
        (Some(102), Some(104))
    );
    assert_eq!(
        map.get_text_offsets(103),
        (Some(TextOffset(13)), Some(TextOffset(17)))
    );
}

#[test]
fn brackets_partial_character_at_shared_run_boundary() {
    let mut map = SourceMap::<TestDocument>::empty();
    // Plaintext is "éa"; source order is "aé".
    map.map_run(TextOffset(0), 1, "é").unwrap();
    map.map_run(TextOffset(2), 0, "a").unwrap();

    assert_eq!(map.get_source_locations(TextOffset(1)), (Some(1), Some(2)));
    assert_eq!(map.get_source_locations(TextOffset(2)), (Some(0), Some(2)));
    assert_eq!(
        map.get_text_offsets(1),
        (Some(TextOffset(0)), Some(TextOffset(3)))
    );
}

#[test]
fn rejects_invalid_runs_without_changing_either_index() {
    let mut map = SourceMap::<TestDocument>::empty();
    map.map_run(TextOffset(10), 100, "hello").unwrap();

    assert_eq!(
        map.map_run(TextOffset(20), 200, ""),
        Err(MapRunError::EmptyRun)
    );
    assert_eq!(
        map.map_run(TextOffset(9), 200, "overlap"),
        Err(MapRunError::OverlappingRun)
    );
    assert_eq!(
        map.map_run(TextOffset(20), 104, "overlap"),
        Err(MapRunError::OverlappingRun)
    );
    assert_eq!(
        map.map_run(TextOffset(u64::MAX), 200, "a"),
        Err(MapRunError::OffsetOverflow)
    );
    assert_eq!(
        map.map_run(TextOffset(20), u32::MAX, "a"),
        Err(MapRunError::OffsetOverflow)
    );
    assert_eq!(map.get_source_locations(TextOffset(20)), (Some(105), None));
    assert_eq!(map.get_text_offsets(200), (Some(TextOffset(15)), None));
    map.map_run(TextOffset(20), 200, "valid").unwrap();
}

#[test]
fn preserves_dom_node_boundaries_and_uses_utf16_offsets() {
    let location = |node, offset| epub::tests::location(2, node, offset);
    let mut map = SourceMap::<epub::EpubDocument>::empty();
    map.map_run(TextOffset(0), location(5, 4), "é😀").unwrap();
    map.map_run(TextOffset(6), location(6, 0), "next").unwrap();

    let (before, after) = map.get_source_locations(TextOffset(6));
    assert!(before == Some(location(5, 7)));
    assert!(after == Some(location(6, 0)));
    assert_eq!(
        map.get_text_offsets(location(5, 6)),
        (Some(TextOffset(2)), Some(TextOffset(6)))
    );
    assert_eq!(
        map.get_text_offsets(location(5, 8)),
        (Some(TextOffset(6)), Some(TextOffset(6)))
    );
}

/// Nonempty mapped text with separate preceding gaps in plaintext bytes and
/// source UTF-16 units, plus a key for ordering it in the source.
#[derive(Clone, Debug)]
struct GeneratedRun {
    text: String,
    text_gap: u64,
    source_gap: u32,
    source_order: u8,
}

/// Generates ASCII and Unicode runs with independent gaps and source order keys.
/// Zero-length gaps allow adjacent runs to share an endpoint.
fn generated_runs(count: RangeInclusive<usize>) -> impl Strategy<Value = Vec<GeneratedRun>> {
    let character = prop_oneof![
        3 => proptest::char::range(' ', '~'),
        2 => proptest::sample::select(vec!['é', '\u{0301}', '字', '😀']),
        1 => any::<char>(),
    ];
    let run = (
        proptest::collection::vec(character, 1..=8),
        0u64..=4,
        0u32..=4,
        any::<u8>(),
    )
        .prop_map(
            |(characters, text_gap, source_gap, source_order)| GeneratedRun {
                text: characters.into_iter().collect(),
                text_gap,
                source_gap,
                source_order,
            },
        );
    proptest::collection::vec(run, count)
}

/// Pairs generated runs with a permutation of their insertion order.
fn shuffled_runs() -> impl Strategy<Value = (Vec<GeneratedRun>, Vec<usize>)> {
    generated_runs(2..=8).prop_flat_map(|runs| {
        let indices = (0..runs.len()).collect::<Vec<_>>();
        (Just(runs), Just(indices).prop_shuffle())
    })
}

/// Picks a run and an interior UTF-8 character boundary so both halves are nonempty.
fn splittable_runs() -> impl Strategy<Value = (Vec<GeneratedRun>, (usize, usize))> {
    generated_runs(1..=8)
        .prop_filter(
            "at least one run has an interior character boundary",
            |runs| runs.iter().any(|run| run.text.chars().nth(1).is_some()),
        )
        .prop_flat_map(|runs| {
            let splits = runs
                .iter()
                .enumerate()
                .flat_map(|(index, run)| {
                    run.text
                        .char_indices()
                        .skip(1)
                        .map(move |(byte, _)| (index, byte))
                })
                .collect::<Vec<_>>();
            (Just(runs), proptest::sample::select(splits))
        })
}

/// Places runs in input order in plaintext and by sort key in the source.
/// Returns their paired starts in input order and the final endpoint on each side.
fn place_runs(runs: &[GeneratedRun]) -> (Vec<(TextOffset, u32)>, u64, u32) {
    let mut source_order = (0..runs.len()).collect::<Vec<_>>();
    source_order.sort_by_key(|&index| runs[index].source_order);

    let mut starts = vec![(TextOffset(0), 0); runs.len()];
    let mut source_end = 0;
    for index in source_order {
        let run = &runs[index];
        let source_start = source_end + run.source_gap;
        starts[index].1 = source_start;
        source_end = source_start + run.text.encode_utf16().count() as u32;
    }

    let mut text_end = 0;
    for (run, (text_start, _)) in runs.iter().zip(&mut starts) {
        *text_start = TextOffset(text_end + run.text_gap);
        text_end = text_start.0 + run.text.len() as u64;
    }

    (starts, text_end, source_end)
}

/// Builds a map by inserting the prepositioned runs in the supplied index order.
fn map_in_order(
    runs: &[GeneratedRun],
    starts: &[(TextOffset, u32)],
    order: impl IntoIterator<Item = usize>,
) -> SourceMap<TestDocument> {
    let mut map = SourceMap::empty();
    for index in order {
        let (text_start, source_start) = starts[index];
        map.map_run(text_start, source_start, &runs[index].text)
            .unwrap();
    }
    map
}

/// Compares every lookup in both coordinate systems through one unit beyond
/// the supplied endpoints.
fn assert_same_lookups(
    first: &SourceMap<TestDocument>,
    second: &SourceMap<TestDocument>,
    text_end: u64,
    source_end: u32,
) -> proptest::test_runner::TestCaseResult {
    for query in 0..=text_end + 1 {
        let offset = TextOffset(query);
        prop_assert_eq!(
            first.get_source_locations(offset),
            second.get_source_locations(offset),
            "plaintext byte {}",
            query,
        );
    }
    for offset in 0..=source_end + 1 {
        prop_assert_eq!(
            first.get_text_offsets(offset),
            second.get_text_offsets(offset),
            "source UTF-16 offset {}",
            offset,
        );
    }
    Ok(())
}

/// Searches a flat list of character boundaries grouped by run. Uses the
/// containing character's endpoints first, then exact matches or nearest neighbors.
fn reference_lookup<K: Copy + Ord, V: Copy + Ord>(
    pairs: impl Iterator<Item = (usize, K, V)> + Clone,
    point: K,
) -> (Option<V>, Option<V>) {
    // Inside a character, use that character's two boundaries even if another
    // run shares one of them in the queried coordinate system.
    for ((run, start, target_start), (next_run, end, target_end)) in
        pairs.clone().zip(pairs.clone().skip(1))
    {
        if run == next_run && start < point && point < end {
            return (Some(target_start), Some(target_end));
        }
    }

    let pairs = pairs.map(|(_, position, target)| (position, target));
    let before = pairs
        .clone()
        .filter(|&(position, _)| position <= point)
        .max();
    let after = pairs.filter(|&(position, _)| position >= point).min();

    match (before, after) {
        (Some((left, last)), Some((right, first))) if left == point && right == point => {
            (Some(first), Some(last))
        }
        _ => (
            before.map(|(_, value)| value),
            after.map(|(_, value)| value),
        ),
    }
}

proptest! {
    /// Both lookup directions match a flat scan of character boundaries,
    /// including gaps, shared endpoints, and positions inside characters.
    #[test]
    fn both_lookups_match_flat_boundary_model(runs in generated_runs(0..=8)) {
        let (starts, text_end, source_end) = place_runs(&runs);
        let map = map_in_order(&runs, &starts, 0..runs.len());
        let mut pairs = Vec::new();
        for (index, (run, (text_start, source_start))) in runs.iter().zip(starts).enumerate() {
            let boundaries = run.text.char_indices().map(|(byte, _)| byte);
            for byte in boundaries.chain([run.text.len()]) {
                let text_offset = TextOffset(text_start.0 + byte as u64);
                let source_offset = source_start + run.text[..byte].encode_utf16().count() as u32;
                pairs.push((index, text_offset, source_offset));
            }
        }

        for query in 0..=text_end + 1 {
            let offset = TextOffset(query);
            prop_assert_eq!(
                map.get_source_locations(offset),
                reference_lookup(pairs.iter().copied(), offset),
                "plaintext byte {}", query,
            );
        }
        for offset in 0..=source_end + 1 {
            let reversed = pairs.iter().map(|&(run, text, source)| (run, source, text));
            prop_assert_eq!(
                map.get_text_offsets(offset),
                reference_lookup(reversed, offset),
                "source UTF-16 offset {}", offset,
            );
        }
    }

    /// Inserting the same positioned runs in a different order leaves
    /// both lookup directions unchanged.
    #[test]
    fn insertion_order_does_not_affect_lookups((runs, order) in shuffled_runs()) {
        prop_assume!(!order.iter().copied().eq(0..runs.len()));
        let (starts, text_end, source_end) = place_runs(&runs);
        let ordered = map_in_order(&runs, &starts, 0..runs.len());
        let shuffled = map_in_order(&runs, &starts, order);
        assert_same_lookups(&ordered, &shuffled, text_end, source_end)?;
    }

    /// Replacing one run with two touching runs at a character boundary
    /// leaves all lookups unchanged.
    #[test]
    fn splitting_a_run_preserves_lookups((runs, (split_index, split_byte)) in splittable_runs()) {
        let (starts, text_end, source_end) = place_runs(&runs);
        let original = map_in_order(&runs, &starts, 0..runs.len());
        let mut split = SourceMap::<TestDocument>::empty();

        for (index, (run, (text_start, source_start))) in runs.iter().zip(starts).enumerate() {
            if index != split_index {
                split.map_run(text_start, source_start, &run.text).unwrap();
                continue;
            }

            let (left, right) = run.text.split_at(split_byte);
            let right_text_start = TextOffset(text_start.0 + left.len() as u64);
            let right_source_start = source_start + left.encode_utf16().count() as u32;
            split.map_run(text_start, source_start, left).unwrap();
            split.map_run(right_text_start, right_source_start, right).unwrap();
        }

        assert_same_lookups(&original, &split, text_end, source_end)?;
    }

    /// Empty, overlapping, and overflowing runs return their expected errors
    /// without changing lookups, including near the maximum offsets.
    #[test]
    fn rejected_insertions_preserve_lookups(
        runs in generated_runs(1..=8),
        selected in any::<Index>(),
        overlap_point in any::<Index>(),
    ) {
        let (starts, text_end, source_end) = place_runs(&runs);
        let original = map_in_order(&runs, &starts, 0..runs.len());
        let index = selected.index(runs.len());
        let text = runs[index].text.as_str();
        let (text_start, source_start) = starts[index];
        let text_length = text.len() as u64;
        let source_length = text.encode_utf16().count() as u32;
        let free_text = text_end + 1;
        let free_source = source_end + 1;
        let overlapping_text = text_start.0 + overlap_point.index(text.len()) as u64;
        let overlapping_source = source_start + overlap_point.index(source_length as usize) as u32;
        let overflowing_text = u64::MAX - (text_length - 1);
        let overflowing_source = u32::MAX - (source_length - 1);

        for (case, byte, source, input, error) in [
            ("empty run", free_text, free_source, "", MapRunError::EmptyRun),
            ("plaintext overlap", overlapping_text, free_source, text, MapRunError::OverlappingRun),
            ("source overlap", free_text, overlapping_source, text, MapRunError::OverlappingRun),
            ("plaintext overflow", overflowing_text, free_source, text, MapRunError::OffsetOverflow),
            ("source overflow", free_text, overflowing_source, text, MapRunError::OffsetOverflow),
        ] {
            let mut map = map_in_order(&runs, &starts, 0..runs.len());
            prop_assert_eq!(map.map_run(TextOffset(byte), source, input), Err(error), "{}", case);
            assert_same_lookups(
                &original,
                &map,
                free_text + text_length,
                free_source + source_length,
            )?;

            for query in overflowing_text - 1..=u64::MAX {
                let offset = TextOffset(query);
                prop_assert_eq!(
                    map.get_source_locations(offset),
                    original.get_source_locations(offset),
                    "{} at plaintext byte {}", case, query,
                );
            }
            for offset in overflowing_source - 1..=u32::MAX {
                prop_assert_eq!(
                    map.get_text_offsets(offset),
                    original.get_text_offsets(offset),
                    "{} at source UTF-16 offset {}", case, offset,
                );
            }
        }
    }
}
