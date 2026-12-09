use super::{EpubLocation, TextNodeId};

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
