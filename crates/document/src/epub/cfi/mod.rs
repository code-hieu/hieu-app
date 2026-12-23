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
