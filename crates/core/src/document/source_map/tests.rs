use std::convert::Infallible;

use super::{MapRunError, SourceMap};
use crate::document::{Document, DocumentMetadata, ExtractedDocument, TextOffset, epub};

struct TestDocument;

impl Document for TestDocument {
    type SourceLocation = u32;
    type Error = Infallible;

    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        Ok(ExtractedDocument {
            metadata: DocumentMetadata {
                title: None,
                author: None,
                language: None,
            },
            plaintext: String::new(),
            source_map: SourceMap::empty(),
            word_boundaries: Default::default(),
            sentence_boundaries: Default::default(),
        })
    }

    fn source_char_width(character: char) -> usize {
        character.len_utf16()
    }

    fn source_distance(start: &u32, end: &u32) -> Option<usize> {
        end.checked_sub(*start).map(|distance| distance as usize)
    }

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
