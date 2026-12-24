//! EPUB CFI types, canonical formatting, and parsing.
//!
//! # Supported syntax
//! - Point CFIs and simple ranges with package-to-content indirection (`!`).
//! - Even steps for child elements; odd steps for character-data chunks.
//! - UTF-16 character offsets on character-data steps.
//! - ID assertions on element steps and before/after text assertions on offsets.
//! - Side bias (`s=a`/`s=b`) only on character offsets; point resolution ignores it.
//! - Unknown assertion parameters are ignored.
//!
//! # Rejected syntax
//! Temporal/spatial offsets, nested or endpoint indirection, zero steps, IDs on
//! character-data steps, side bias on steps or ranges, character offsets on
//! elements or package-only paths, steps after character data, malformed
//! assertions, and empty paths or range ends.
//!
//! # Invariants
//! Constructors enforce the structural rules above, so successfully constructed
//! values format into CFIs that parse back to the same value. `Display` does not
//! validate values; valid construction is the guarantee.
//!
//! CFI path ordering is not implemented here. [`EpubLocation`] ordering is
//! piece-local and only valid for locations from the same extracted piece.
//!
//! [`EpubLocation`]: super::EpubLocation

use std::{fmt, str::FromStr};

use roxmltree::Node;

mod parser;
#[cfg(test)]
mod tests;

pub use parser::CfiParseError;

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
    package_steps: Vec<Step>,
    /// Steps resolving inside the referenced content document after `!`.
    content_steps: Vec<Step>,
    offset: Option<Offset>,
}

/// A relative CFI path used as a range endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LocalPath {
    steps: Vec<Step>,
    offset: Option<Offset>,
}

/// A CFI range expressed as a common parent path and relative endpoints.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CfiRange {
    parent: CfiPath,
    start: LocalPath,
    end: LocalPath,
}

/// A CFI assertion that an element step has a specific XML ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdAssertion {
    id: String,
}

/// A CFI assertion about the text immediately before and/or after a point.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TextAssertion {
    before: Option<String>,
    after: Option<String>,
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
    index: u32,
    id_assertion: Option<IdAssertion>,
}

/// Why a programmatically constructed CFI value is structurally invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CfiBuildError {
    reason: &'static str,
}

impl CfiBuildError {
    pub(crate) const fn new(reason: &'static str) -> Self {
        Self { reason }
    }
}

impl CfiPath {
    pub(crate) fn new(
        package_steps: Vec<Step>,
        content_steps: Vec<Step>,
        offset: Option<Offset>,
    ) -> Result<Self, CfiBuildError> {
        if package_steps.is_empty() {
            return Err(CfiBuildError::new("empty package path"));
        }
        validate_steps(&package_steps)?;
        validate_steps(&content_steps)?;
        if offset.is_some() && !content_steps.last().is_some_and(|step| step.index % 2 == 1) {
            return Err(CfiBuildError::new(
                "character offset requires a character-data step",
            ));
        }
        Ok(Self {
            package_steps,
            content_steps,
            offset,
        })
    }

    pub fn package_steps(&self) -> &[Step] {
        &self.package_steps
    }

    pub fn content_steps(&self) -> &[Step] {
        &self.content_steps
    }

    pub fn offset(&self) -> Option<&Offset> {
        self.offset.as_ref()
    }

    pub(crate) fn advance_character_offset(&mut self, distance: u32) -> Option<()> {
        match &mut self.offset {
            Some(Offset::Character { utf16_offset, .. }) => {
                *utf16_offset = utf16_offset.checked_add(distance)?;
            }
            None => {
                self.offset = Some(Offset::Character {
                    utf16_offset: distance,
                    text_assertion: None,
                });
            }
        }
        Some(())
    }
}

impl LocalPath {
    pub(crate) fn new(steps: Vec<Step>, offset: Option<Offset>) -> Result<Self, CfiBuildError> {
        validate_steps(&steps)?;
        if offset.is_some() && steps.last().is_some_and(|step| step.index % 2 == 0) {
            return Err(CfiBuildError::new(
                "character offset requires a character-data step",
            ));
        }
        Ok(Self { steps, offset })
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn offset(&self) -> Option<&Offset> {
        self.offset.as_ref()
    }
}

impl CfiRange {
    pub(crate) fn new(
        parent: CfiPath,
        start: LocalPath,
        end: LocalPath,
    ) -> Result<Self, CfiBuildError> {
        if parent.offset.is_some() {
            return Err(CfiBuildError::new("range parent cannot have an offset"));
        }
        if end.steps.is_empty() && end.offset.is_none() {
            return Err(CfiBuildError::new("empty range end"));
        }
        if parent.ends_on_character_data() && (!start.steps.is_empty() || !end.steps.is_empty()) {
            return Err(CfiBuildError::new("step after character-data step"));
        }
        for local in [&start, &end] {
            if local.offset.is_some()
                && !local
                    .steps
                    .last()
                    .or_else(|| parent.content_steps.last())
                    .or_else(|| parent.package_steps.last())
                    .is_some_and(|step| step.index % 2 == 1)
            {
                return Err(CfiBuildError::new(
                    "character offset requires a character-data step",
                ));
            }
        }
        Ok(Self { parent, start, end })
    }

    pub fn parent(&self) -> &CfiPath {
        &self.parent
    }

    pub fn start(&self) -> &LocalPath {
        &self.start
    }

    pub fn end(&self) -> &LocalPath {
        &self.end
    }
}

impl Step {
    pub(crate) fn new(
        index: u32,
        id_assertion: Option<IdAssertion>,
    ) -> Result<Self, CfiBuildError> {
        if index == 0 {
            return Err(CfiBuildError::new("CFI step index must be positive"));
        }
        if id_assertion.is_some() && index % 2 == 1 {
            return Err(CfiBuildError::new("ID assertion on character-data step"));
        }
        Ok(Self {
            index,
            id_assertion,
        })
    }

    pub fn index(&self) -> u32 {
        self.index
    }

    pub fn id_assertion(&self) -> Option<&IdAssertion> {
        self.id_assertion.as_ref()
    }
}

impl IdAssertion {
    pub(crate) fn new(id: String) -> Result<Self, CfiBuildError> {
        if id.is_empty() {
            return Err(CfiBuildError::new("empty ID assertion"));
        }
        Ok(Self { id })
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

impl TextAssertion {
    pub(crate) fn new(
        before: Option<String>,
        after: Option<String>,
    ) -> Result<Self, CfiBuildError> {
        let before = before.filter(|text| !text.is_empty());
        let after = after.filter(|text| !text.is_empty());
        if before.is_none() && after.is_none() {
            return Err(CfiBuildError::new("empty text assertion"));
        }
        Ok(Self { before, after })
    }

    pub fn before(&self) -> Option<&str> {
        self.before.as_deref()
    }

    pub fn after(&self) -> Option<&str> {
        self.after.as_deref()
    }
}

impl CfiPath {
    fn ends_on_character_data(&self) -> bool {
        self.content_steps
            .last()
            .or_else(|| self.package_steps.last())
            .is_some_and(|step| step.index % 2 == 1)
    }
}

fn validate_steps(steps: &[Step]) -> Result<(), CfiBuildError> {
    if steps
        .iter()
        .take(steps.len().saturating_sub(1))
        .any(|step| step.index % 2 == 1)
    {
        return Err(CfiBuildError::new("step after character-data step"));
    }
    Ok(())
}

impl FromStr for EpubCfi {
    type Err = CfiParseError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::parse(input)
    }
}

/// Builds the CFI step for a child element at zero-based `index`.
pub(super) fn element_step(index: usize, node: Node<'_, '_>) -> Step {
    let index = 2 * (index + 1);
    Step {
        index: u32::try_from(index).expect("parsed XML node limit keeps CFI steps within u32"),
        id_assertion: node
            .attribute("id")
            .filter(|id| !id.is_empty())
            .map(|id| IdAssertion { id: id.to_owned() }),
    }
}

/// Builds the odd CFI step for a character-data chunk after `element_count`
/// preceding child elements.
pub(super) fn character_data_step(element_count: usize) -> Step {
    let index = 2 * element_count + 1;
    Step {
        index: u32::try_from(index).expect("parsed XML node limit keeps CFI steps within u32"),
        id_assertion: None,
    }
}

impl fmt::Display for EpubCfi {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("epubcfi(")?;
        match self {
            Self::Point(path) => write_path(formatter, path)?,
            Self::Range(range) => {
                write_path(formatter, &range.parent)?;
                formatter.write_str(",")?;
                write_local_path(formatter, &range.start)?;
                formatter.write_str(",")?;
                write_local_path(formatter, &range.end)?;
            }
        }
        formatter.write_str(")")
    }
}

fn write_path(formatter: &mut fmt::Formatter<'_>, path: &CfiPath) -> fmt::Result {
    for step in &path.package_steps {
        write_step(formatter, step)?;
    }
    if !path.content_steps.is_empty() || path.offset.is_some() {
        formatter.write_str("!")?;
        for step in &path.content_steps {
            write_step(formatter, step)?;
        }
        if let Some(offset) = &path.offset {
            write_offset(formatter, offset)?;
        }
    }
    Ok(())
}

fn write_local_path(formatter: &mut fmt::Formatter<'_>, path: &LocalPath) -> fmt::Result {
    for step in &path.steps {
        write_step(formatter, step)?;
    }
    if let Some(offset) = &path.offset {
        write_offset(formatter, offset)?;
    }
    Ok(())
}

fn write_step(formatter: &mut fmt::Formatter<'_>, step: &Step) -> fmt::Result {
    write!(formatter, "/{}", step.index)?;
    if let Some(assertion) = &step.id_assertion {
        formatter.write_str("[")?;
        write_escaped_assertion(formatter, &assertion.id)?;
        formatter.write_str("]")?;
    }
    Ok(())
}

fn write_offset(formatter: &mut fmt::Formatter<'_>, offset: &Offset) -> fmt::Result {
    match offset {
        Offset::Character {
            utf16_offset,
            text_assertion,
        } => {
            write!(formatter, ":{utf16_offset}")?;
            if let Some(assertion) = text_assertion {
                write_text_assertion(formatter, assertion)?;
            }
            Ok(())
        }
    }
}

fn write_text_assertion(
    formatter: &mut fmt::Formatter<'_>,
    assertion: &TextAssertion,
) -> fmt::Result {
    let before = assertion.before.as_deref().filter(|text| !text.is_empty());
    let after = assertion.after.as_deref().filter(|text| !text.is_empty());
    match (before, after) {
        (None, None) => Ok(()),
        (Some(before), None) => {
            formatter.write_str("[")?;
            write_escaped_assertion(formatter, before)?;
            formatter.write_str("]")
        }
        (None, Some(after)) => {
            formatter.write_str("[,")?;
            write_escaped_assertion(formatter, after)?;
            formatter.write_str("]")
        }
        (Some(before), Some(after)) => {
            formatter.write_str("[")?;
            write_escaped_assertion(formatter, before)?;
            formatter.write_str(",")?;
            write_escaped_assertion(formatter, after)?;
            formatter.write_str("]")
        }
    }
}

fn write_escaped_assertion(formatter: &mut fmt::Formatter<'_>, value: &str) -> fmt::Result {
    for character in value.chars() {
        if matches!(character, '^' | '[' | ']' | '(' | ')' | ',' | ';' | '=') {
            formatter.write_str("^")?;
        }
        write!(formatter, "{character}")?;
    }
    Ok(())
}
