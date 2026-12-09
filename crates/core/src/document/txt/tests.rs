use super::{Document, TextOffset, TxtDocument};

#[test]
fn preserves_text_and_maps_utf8_offsets_in_both_directions() {
    let text = " a\r\né😀\n";
    let extracted = TxtDocument::new(text).extract().unwrap();

    assert_eq!(extracted.plaintext, text);
    for byte in text
        .char_indices()
        .map(|(byte, _)| byte)
        .chain([text.len()])
    {
        let offset = TextOffset(byte as u64);
        let exact = (Some(offset), Some(offset));
        assert_eq!(extracted.source_map.get_source_locations(offset), exact);
        assert_eq!(extracted.source_map.get_text_offsets(offset), exact);
    }

    let inside = TextOffset(5);
    let bounds = (Some(TextOffset(4)), Some(TextOffset(6)));
    assert_eq!(extracted.source_map.get_source_locations(inside), bounds);
    assert_eq!(extracted.source_map.get_text_offsets(inside), bounds);
}

#[test]
fn extracts_an_empty_document_without_mapped_runs() {
    let extracted = TxtDocument::new("").extract().unwrap();

    assert!(extracted.plaintext.is_empty());
    assert_eq!(
        extracted.source_map.get_source_locations(TextOffset(0)),
        (None, None)
    );
    assert_eq!(
        extracted.source_map.get_text_offsets(TextOffset(0)),
        (None, None)
    );
}
