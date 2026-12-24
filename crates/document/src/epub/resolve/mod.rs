//! Resolves EPUB CFI points and ranges against an immutable archive.
//!
//! # Resolution
//! - Package steps match a generated spine itemref prefix, including IDs.
//! - Content steps use the extractor's element/character-chunk numbering.
//! - Character offsets are UTF-16 units local to the target piece.
//! - Hidden and skipped content advances source offsets but cannot be targeted.
//! - ID assertions are checked against steps; text assertions are checked against
//!   normalized visible text around the point.
//! - Resolved paths are rebuilt from the current document, with text assertions
//!   removed from canonical locations.
//!
//! # Ranges
//! Endpoints share the range parent, must resolve within one piece, and must be
//! non-empty and ordered. Side bias and other unsupported CFI features are
//! rejected during parsing.
//!
//! # State and errors
//! A resolver reuses one package parse and lazily indexes each XHTML resource
//! once. There is no relocation fallback: missing paths, mismatched assertions,
//! and out-of-range offsets are per-anchor errors.

use std::convert::Infallible;

use thiserror::Error;

use super::archive::{Archive, SpineLookup, parse_xml};
use super::cfi::{CfiPath, CfiRange, EpubCfi, Offset, Step};
use super::{EpubDocument, EpubError, EpubLocation, XHTML_NS};
use crate::anchor::{AnchorCache, AnchorResolver};
use content::ContentIndex;

#[cfg(test)]
mod tests;

mod content;

/// A resolved CFI point or range in one extracted piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedEpubCfi {
    Point(Box<EpubLocation>),
    Range(Box<EpubRange>),
}

/// Resolved, ordered endpoints within one piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpubRange {
    pub start: EpubLocation,
    pub end: EpubLocation,
}

/// Why a parsed CFI does not resolve to source locations.
#[derive(Debug, Error)]
pub enum CfiResolveError {
    #[error("CFI package path does not select a spine occurrence")]
    PackageNotFound,
    #[error("CFI content path does not select a node")]
    ContentNotFound,
    #[error("CFI points inside content skipped by extraction")]
    NotAddressable,
    #[error("CFI does not identify a content location")]
    NotContentPoint,
    #[error("CFI applies a character offset to an element")]
    OffsetOnElement,
    #[error("CFI character offset {offset} exceeds text length {length}")]
    OffsetOutOfBounds { offset: u32, length: usize },
    #[error("CFI ID assertion does not match the document")]
    IdAssertionMismatch,
    #[error("CFI text assertion does not match the document")]
    TextAssertionMismatch,
    #[error("CFI range endpoints belong to different pieces")]
    CrossPieceRange,
    #[error("CFI range is empty or reversed")]
    InvalidRange,
    #[error("could not resolve CFI against EPUB: {0}")]
    Epub(#[from] EpubError),
}

/// A reusable CFI resolver with package state and lazily indexed resources.
pub struct EpubResolver<'a> {
    archive: Archive<'a>,
    contents: Vec<Option<ContentIndex>>,
}

impl<'a> EpubResolver<'a> {
    /// Opens the package metadata needed to resolve CFIs.
    pub fn new(bytes: &'a [u8]) -> Result<Self, EpubError> {
        let (archive, _) = Archive::open(bytes)?;
        let contents = (0..archive.spine_len()).map(|_| None).collect();
        Ok(Self { archive, contents })
    }

    /// Resolves a parsed point or range CFI.
    pub fn resolve(&mut self, cfi: &EpubCfi) -> Result<ResolvedEpubCfi, CfiResolveError> {
        match cfi {
            EpubCfi::Point(path) => self
                .resolve_point(path)
                .map(|point| ResolvedEpubCfi::Point(Box::new(point))),
            EpubCfi::Range(range) => self
                .resolve_range(range)
                .map(|range| ResolvedEpubCfi::Range(Box::new(range))),
        }
    }

    /// Resolves a point CFI within one spine occurrence.
    pub fn resolve_point(&mut self, path: &CfiPath) -> Result<EpubLocation, CfiResolveError> {
        let spine_index = match self.archive.find_spine(path.package_steps()) {
            SpineLookup::Found(index) => index,
            SpineLookup::AssertionMismatch => return Err(CfiResolveError::IdAssertionMismatch),
            SpineLookup::NotFound => return Err(CfiResolveError::PackageNotFound),
        };
        self.load_content(spine_index)?;
        let content = self.contents[spine_index]
            .as_ref()
            .expect("content was loaded");
        let point = content.resolve(path.content_steps(), path.offset())?;
        let package_steps = content.package_steps().to_vec();
        Ok(EpubLocation::from_path(
            point.source_utf16_offset,
            CfiPath::new(package_steps, point.content_steps, point.offset)
                .expect("resolved path is valid"),
        ))
    }

    /// Resolves both endpoints of a range in one resource.
    pub fn resolve_range(&mut self, range: &CfiRange) -> Result<EpubRange, CfiResolveError> {
        let start = extend_path(range.parent(), range.start());
        let end = extend_path(range.parent(), range.end());
        let start = self.resolve_point(&start)?;
        let end = self.resolve_point(&end)?;
        if !start.same_source_piece(&end) {
            return Err(CfiResolveError::CrossPieceRange);
        }
        if start >= end {
            return Err(CfiResolveError::InvalidRange);
        }
        Ok(EpubRange { start, end })
    }

    fn load_content(&mut self, spine_index: usize) -> Result<(), CfiResolveError> {
        if self.contents[spine_index].is_some() {
            return Ok(());
        }
        let Some((package_cfi, path, xml)) = self.archive.read_spine_xhtml(spine_index)? else {
            return Err(CfiResolveError::NotContentPoint);
        };
        let document = parse_xml(&path, &xml)?;
        let root = document.root_element();
        if !super::archive::has_tag(root, "html", XHTML_NS) {
            return Err(CfiResolveError::NotContentPoint);
        }
        let content = ContentIndex::new(package_cfi.package_steps().to_vec(), root)?;
        self.contents[spine_index] = Some(content);
        Ok(())
    }
}

fn extend_path(parent: &CfiPath, local: &super::cfi::LocalPath) -> CfiPath {
    let mut content_steps = parent.content_steps().to_vec();
    content_steps.extend_from_slice(local.steps());
    CfiPath::new(
        parent.package_steps().to_vec(),
        content_steps,
        local.offset().cloned(),
    )
    .expect("range endpoint path is valid")
}

/// Per-document cache keyed by CFI and resolving to source locations.
pub type EpubCfiCache<'a> = AnchorCache<EpubCfi, ResolvedEpubCfi, EpubAnchorResolver<'a>>;

/// Adapts the EPUB CFI resolver to the generic anchor cache.
pub struct EpubAnchorResolver<'a> {
    resolver: EpubResolver<'a>,
}

impl<'a> EpubAnchorResolver<'a> {
    /// Opens the archive and prepares a CFI resolver for anchoring.
    pub fn new(bytes: &'a [u8]) -> Result<Self, EpubError> {
        Ok(Self {
            resolver: EpubResolver::new(bytes)?,
        })
    }
}

impl AnchorResolver<EpubCfi, ResolvedEpubCfi> for EpubAnchorResolver<'_> {
    type Error = CfiResolveError;
    type BatchError = Infallible;

    fn resolve(&mut self, anchor: &EpubCfi) -> Result<ResolvedEpubCfi, Self::Error> {
        self.resolver.resolve(anchor)
    }
}

impl EpubDocument {
    /// Creates a reusable resolver borrowing this document's archive bytes.
    pub fn resolver(&self) -> Result<EpubResolver<'_>, EpubError> {
        EpubResolver::new(&self.bytes)
    }

    /// Resolves one parsed CFI using a fresh resolver.
    pub fn resolve_cfi(&self, cfi: &EpubCfi) -> Result<ResolvedEpubCfi, CfiResolveError> {
        self.resolver()?.resolve(cfi)
    }

    /// Creates an empty per-document CFI anchor cache.
    pub fn cfi_cache(&self) -> Result<EpubCfiCache<'_>, EpubError> {
        Ok(AnchorCache::new(EpubAnchorResolver::new(&self.bytes)?))
    }
}
