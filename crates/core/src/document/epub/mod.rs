use std::cmp::Ordering;

use crate::document::{Document, ExtractedDocument};

#[cfg(test)]
pub(super) mod tests;

/// Identifies a text node in DOM traversal order within a spine item.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TextNodeId(usize);

#[derive(Clone, PartialEq, Eq)]
pub struct EpubLocation {
    spine_index: usize,
    text_node_id: TextNodeId,
    utf16_offset: usize,
}

impl Ord for EpubLocation {
    fn cmp(&self, other: &Self) -> Ordering {
        self.spine_index
            .cmp(&other.spine_index)
            .then_with(|| self.text_node_id.cmp(&other.text_node_id))
            .then_with(|| self.utf16_offset.cmp(&other.utf16_offset))
    }
}

impl PartialOrd for EpubLocation {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub enum EpubError {}

pub struct EpubDocument {}
impl Document for EpubDocument {
    type SourceLocation = EpubLocation;
    type Error = EpubError;

    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        todo!()
    }

    fn source_char_width(character: char) -> usize {
        character.len_utf16()
    }

    fn source_distance(start: &EpubLocation, end: &EpubLocation) -> Option<usize> {
        if start.spine_index != end.spine_index || start.text_node_id != end.text_node_id {
            return None;
        }

        end.utf16_offset.checked_sub(start.utf16_offset)
    }

    fn advance_source(start: &EpubLocation, distance: usize) -> Option<EpubLocation> {
        Some(EpubLocation {
            utf16_offset: start.utf16_offset.checked_add(distance)?,
            ..start.clone()
        })
    }
}
