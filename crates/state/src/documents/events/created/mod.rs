#[cfg(test)]
mod tests;

use crate::{
    BlobId, DocumentId, EventDescriptor, EventPayload, EventType, EventValue, PayloadError,
    SchemaVersion,
};

use super::DocumentFormat;

/// Payload for `document.created` schema version 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentCreated {
    document_id: DocumentId,
    format: DocumentFormat,
}

impl DocumentCreated {
    /// Creates a creation payload for `document_id` and `format`.
    pub const fn new(document_id: DocumentId, format: DocumentFormat) -> Self {
        Self {
            document_id,
            format,
        }
    }

    /// The created document identity.
    pub const fn document_id(self) -> DocumentId {
        self.document_id
    }

    /// The content-addressed blob for this document.
    pub const fn blob_id(self) -> BlobId {
        self.document_id.blob_id()
    }

    /// This document's generation within its content blob.
    pub const fn generation(self) -> u64 {
        self.document_id.generation()
    }

    /// The document format.
    pub const fn format(self) -> DocumentFormat {
        self.format
    }
}

impl EventPayload for DocumentCreated {
    fn descriptor() -> EventDescriptor {
        EventDescriptor::new(
            EventType::new("document.created").expect("document.created is a valid event type"),
            SchemaVersion::new(1).expect("schema version 1 is positive"),
        )
    }

    fn to_value(&self) -> EventValue {
        EventValue::Array(vec![
            self.document_id.to_value(),
            EventValue::Text(self.format.as_str().to_owned()),
        ])
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        let [document_id, format] = value.into_array::<2>("document.created")?;
        let document_id = DocumentId::from_value(document_id)?;
        let format = format
            .into_text("format")?
            .parse::<DocumentFormat>()
            .map_err(|error| PayloadError::new(error.to_string()))?;
        Ok(Self::new(document_id, format))
    }
}
