#[cfg(test)]
mod tests;

use crate::{
    BlobId, DocumentId, EventDescriptor, EventPayload, EventType, EventValue, PayloadError,
    SchemaVersion,
};

/// Payload for `document.deleted` schema version 1.
///
/// Deletion permanently tombstones one document instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentDeleted {
    document_id: DocumentId,
}

impl DocumentDeleted {
    /// Creates a deletion payload for `document_id`.
    pub const fn new(document_id: DocumentId) -> Self {
        Self { document_id }
    }

    /// The permanently deleted document.
    pub const fn document_id(self) -> DocumentId {
        self.document_id
    }

    /// The content blob referenced by the deleted document.
    pub const fn blob_id(self) -> BlobId {
        self.document_id.blob_id()
    }

    /// The deleted document's generation within its content blob.
    pub const fn generation(self) -> u64 {
        self.document_id.generation()
    }
}

impl EventPayload for DocumentDeleted {
    fn descriptor() -> EventDescriptor {
        EventDescriptor::new(
            EventType::new("document.deleted").expect("document.deleted is a valid event type"),
            SchemaVersion::new(1).expect("schema version 1 is positive"),
        )
    }

    fn to_value(&self) -> EventValue {
        self.document_id.to_value()
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        Ok(Self {
            document_id: DocumentId::from_value(value)?,
        })
    }
}
