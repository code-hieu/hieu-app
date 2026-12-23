use proptest::prelude::*;

use super::{Document, TextOffset, TxtDocument};
use crate::{ExtractedDocument, ExtractedPiece, PieceId};

fn piece(extracted: &ExtractedDocument<TxtDocument>) -> &ExtractedPiece<TxtDocument> {
    extracted.piece(PieceId::new(0)).unwrap()
}

#[test]
fn preserves_text_and_maps_utf8_offsets_in_both_directions() {
    let text = " a\r\né😀\n";
    let extracted = TxtDocument::new(text).extract().unwrap();
    let piece = piece(&extracted);

    assert_eq!(piece.text(), text);
    for byte in text
        .char_indices()
        .map(|(byte, _)| byte)
        .chain([text.len()])
    {
        let offset = TextOffset(byte as u64);
        let exact = (Some(offset), Some(offset));
        assert_eq!(piece.source_map().get_source_locations(offset), exact);
        assert_eq!(piece.source_map().get_text_offsets(offset), exact);
    }

    let inside = TextOffset(5);
    let bounds = (Some(TextOffset(4)), Some(TextOffset(6)));
    assert_eq!(piece.source_map().get_source_locations(inside), bounds);
    assert_eq!(piece.source_map().get_text_offsets(inside), bounds);
}

#[test]
fn extraction_is_exposed_as_one_indexed_piece() {
    let extracted = TxtDocument::new("text").extract().unwrap();

    assert_eq!(
        extracted
            .pieces()
            .map(|(id, _)| id)
            .collect::<Vec<PieceId>>(),
        vec![PieceId::new(0)]
    );
    assert_eq!(piece(&extracted).text(), "text");
    assert!(extracted.piece(PieceId::new(1)).is_none());
}

#[test]
fn extracts_an_empty_document_without_mapped_runs() {
    let extracted = TxtDocument::new("").extract().unwrap();
    let piece = piece(&extracted);

    assert!(piece.text().is_empty());
    assert_eq!(
        piece.source_map().get_source_locations(TextOffset(0)),
        (None, None)
    );
    assert_eq!(
        piece.source_map().get_text_offsets(TextOffset(0)),
        (None, None)
    );
}

/// Generates UTF-8 text with mixed line endings, combining marks, emoji, and
/// an optional leading BOM. Includes empty input.
fn plaintext() -> impl Strategy<Value = String> {
    let chunk = prop_oneof![
        3 => any::<char>().prop_map(|character| character.to_string()),
        2 => proptest::char::range(' ', '~').prop_map(|character| character.to_string()),
        2 => proptest::sample::select(vec!["\r\n", "\r", "\n", "\t", "é", "e\u{0301}", "😀"])
            .prop_map(str::to_owned),
    ];
    (any::<bool>(), proptest::collection::vec(chunk, 0..=24)).prop_map(|(leading_bom, chunks)| {
        let mut text = chunks.concat();
        if leading_bom {
            text.insert(0, '\u{feff}');
        }
        text
    })
}

proptest! {
    /// Extraction preserves every input byte, including line endings and a BOM.
    #[test]
    fn extraction_preserves_input_bytes(text in plaintext()) {
        let extracted = TxtDocument::new(text.as_str()).extract().unwrap();
        let piece = piece(&extracted);
        prop_assert_eq!(piece.text().as_bytes(), text.as_bytes());
    }

    /// Both lookup directions return the same character boundaries around each
    /// byte query, including at and just past the end. Empty input has no anchors.
    #[test]
    fn source_map_brackets_utf8_boundaries_in_both_directions(text in plaintext()) {
        let extracted = TxtDocument::new(text.as_str()).extract().unwrap();
        let piece = piece(&extracted);
        let length = text.len();

        for byte in 0..=length + 1 {
            let expected = if text.is_empty() {
                (None, None)
            } else if byte > length {
                (Some(TextOffset(length as u64)), None)
            } else {
                let before = (0..=byte).rev().find(|&position| text.is_char_boundary(position));
                let after = (byte..=length).find(|&position| text.is_char_boundary(position));
                (
                    before.map(|position| TextOffset(position as u64)),
                    after.map(|position| TextOffset(position as u64)),
                )
            };
            let offset = TextOffset(byte as u64);
            prop_assert_eq!(
                piece.source_map().get_source_locations(offset),
                expected,
                "plaintext byte {}", byte,
            );
            prop_assert_eq!(
                piece.source_map().get_text_offsets(offset),
                expected,
                "source byte {}", byte,
            );
        }
    }
}
