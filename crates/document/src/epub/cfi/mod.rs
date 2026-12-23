#[cfg(test)]
mod tests;

/// A parsed EPUB Canonical Fragment Identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EpubCfi {
    Point(CfiPath),
    Range(CfiRange),
}

/// An absolute CFI path with optional package-to-content indirection.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CfiPath {
    /// Steps resolving through the package document, ending at the spine step.
    pub package_steps: Vec<Step>,
    /// Steps resolving inside the referenced content document after `!`.
    pub content_steps: Vec<Step>,
    pub offset: Option<Offset>,
}

/// A relative CFI path used as a range endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LocalPath {
    pub steps: Vec<Step>,
    pub offset: Option<Offset>,
}

/// A CFI range expressed as a common parent path and relative endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CfiRange {
    pub parent: CfiPath,
    pub start: LocalPath,
    pub end: LocalPath,
}

/// A CFI assertion that an element step has a specific XML ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdAssertion {
    pub id: String,
}

/// A CFI assertion about the text immediately before and/or after a point.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextAssertion {
    pub before: Option<String>,
    pub after: Option<String>,
}

/// A terminal CFI offset.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Offset {
    Character {
        utf16_offset: u32,
        text_assertion: Option<TextAssertion>,
    },
}

/// One CFI path step selecting a child element or character-data chunk.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Step {
    pub index: u32,
    pub id_assertion: Option<IdAssertion>,
}
