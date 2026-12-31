#[cfg(test)]
mod tests;

use crate::{
    BlobId, DocumentId, EventDescriptor, EventInteger, EventPayload, EventType, EventValue,
    PayloadError, SchemaVersion,
};

use super::DocumentFormat;

/// Payload for `document.created` schema version 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocumentCreated {
    blob_id: BlobId,
    generation: u64,
    format: DocumentFormat,
}

impl DocumentCreated {
    /// Creates a creation payload, rejecting generations outside the stored range.
    pub const fn new(blob_id: BlobId, generation: u64, format: DocumentFormat) -> Option<Self> {
        if generation == 0 || generation > i64::MAX as u64 {
            None
        } else {
            Some(Self {
                blob_id,
                generation,
                format,
            })
        }
    }

    /// The content-addressed blob for this document.
    pub const fn blob_id(self) -> BlobId {
        self.blob_id
    }

    /// This document's generation within its content blob.
    pub const fn generation(self) -> u64 {
        self.generation
    }

    /// The document format.
    pub const fn format(self) -> DocumentFormat {
        self.format
    }

    /// The document identity derived from the blob ID and generation.
    pub fn document_id(self) -> DocumentId {
        DocumentId::new(self.blob_id, self.generation)
            .expect("generation validated at construction")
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
            EventValue::Bytes(self.blob_id.as_bytes().to_vec()),
            EventValue::Integer(EventInteger::from_u64(self.generation)),
            EventValue::Text(self.format.as_str().to_owned()),
        ])
    }

    fn from_value(value: EventValue) -> Result<Self, PayloadError> {
        let [blob_id, generation, format] = value.into_array::<3>("document.created")?;
        let blob_id = BlobId::from(blob_id.into_byte_array::<32>("blob ID")?);
        let generation = generation.into_u64("generation")?;
        let format = format
            .into_text("format")?
            .parse::<DocumentFormat>()
            .map_err(|error| PayloadError::new(error.to_string()))?;
        Self::new(blob_id, generation, format)
            .ok_or_else(|| PayloadError::new("generation is outside the supported range"))
    }
}
