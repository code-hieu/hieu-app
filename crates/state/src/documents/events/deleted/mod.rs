#[cfg(test)]
mod tests;

use crate::{
    BlobId, DocumentId, EventDescriptor, EventInteger, EventPayload, EventType, EventValue,
    PayloadError, SchemaVersion,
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
        EventValue::Array(vec![
            EventValue::Bytes(self.document_id.blob_id().as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_u64(self.document_id.generation())),
        ])
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        let [blob_id, generation] = value.into_array::<2>("document.deleted")?;
        let blob_id = BlobId::from(blob_id.into_byte_array::<32>("blob ID")?);
        let generation = generation.into_u64("generation")?;
        let document_id = DocumentId::new(blob_id, generation)
            .ok_or_else(|| PayloadError::new("generation is outside the supported range"))?;
        Ok(Self { document_id })
    }
}
