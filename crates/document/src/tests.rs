use crate::{
    DocumentMetadata, ExtractedDocument, ExtractedPiece, SourceMap, TextOffset, txt::TxtDocument,
};

/// Builds a multi-piece TXT-shaped document whose pieces share local coordinates.
pub(crate) fn txt_pieces(parts: &[&str]) -> ExtractedDocument<TxtDocument> {
    let pieces = parts
        .iter()
        .map(|part| {
            let mut source_map = SourceMap::empty();
            if !part.is_empty() {
                source_map
                    .map_run(TextOffset(0), TextOffset(0), part)
                    .unwrap();
            }
            ExtractedPiece::new((*part).to_owned(), source_map)
        })
        .collect();
    ExtractedDocument::from_pieces(
        DocumentMetadata {
            title: None,
            author: None,
            language: None,
        },
        pieces,
    )
}
