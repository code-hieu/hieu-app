use super::archive::tests::spine_order_book;
use super::{Document, EpubDocument, EpubLocation, TextNodeId, TextOffset};

pub(in crate::document) fn location(
    spine_index: usize,
    node: usize,
    utf16_offset: usize,
) -> EpubLocation {
    EpubLocation {
        spine_index,
        text_node_id: TextNodeId(node),
        utf16_offset,
    }
}

#[test]
fn separates_chapters_and_maps_their_original_spine_indices() {
    let extracted = EpubDocument::new(spine_order_book()).extract().unwrap();

    assert_eq!(extracted.plaintext, "First\n\nNotes");
    assert!(extracted.word_boundaries.is_empty());
    assert!(extracted.sentence_boundaries.is_empty());
    let (before, after) = extracted.source_map.get_source_locations(TextOffset(6));
    assert!(before == Some(location(0, 0, 5)));
    assert!(after == Some(location(2, 0, 0)));
}
