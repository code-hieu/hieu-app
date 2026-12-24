//! Reads the EPUB package and supplies XHTML bodies in spine order.

use std::{
    collections::HashMap,
    io::{Cursor, Read},
};

use percent_encoding::percent_decode_str;
use quick_xml::{Reader, events::Event};
use roxmltree::{Document as XmlDocument, Node, ParsingOptions};
use zip::ZipArchive;

use crate::LanguageTag;

use super::cfi::{CfiPath, Step, element_step};
use super::{DocumentMetadata, EpubError, XHTML_NS};

#[cfg(test)]
pub(super) mod tests;

const CONTAINER_PATH: &str = "META-INF/container.xml";
const CONTAINER_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:container";
const OPF_NS: &str = "http://www.idpf.org/2007/opf";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

/// An open EPUB with its manifest indexed by ID and its spine in package order.
pub(super) struct Archive<'a> {
    entries: Entries<'a>,
    package_path: String,
    manifest: HashMap<String, Resource>,
    /// Keeps one slot per `itemref`, even when `idref` is missing.
    spine: Vec<SpineItem>,
}

struct SpineItem {
    idref: Option<String>,
    package_cfi: CfiPath,
}

/// Result of matching package steps against the package's spine items.
pub(super) enum SpineLookup {
    Found(usize),
    AssertionMismatch,
    NotFound,
}

/// A manifest item with an unresolved `href` and fallback ID, either of which
/// may be absent.
struct Resource {
    is_xhtml: bool,
    href: Option<String>,
    fallback: Option<String>,
}

impl<'a> Archive<'a> {
    /// Opens the ZIP and reads the package and its metadata. Spine references
    /// are resolved and XHTML is read only during traversal.
    pub(super) fn open(bytes: &'a [u8]) -> Result<(Self, DocumentMetadata), EpubError> {
        let mut entries = Entries {
            zip: ZipArchive::new(Cursor::new(bytes)).map_err(EpubError::Archive)?,
            remaining: 128 * 1024 * 1024,
        };
        let package_path = package_path(&mut entries)?;
        let package = entries.read_xml(&package_path)?;
        let package = parse_xml(&package_path, &package)?;
        let root = package.root_element();
        if !has_tag(root, "package", OPF_NS) {
            return Err(structure(&package_path, "missing package element"));
        }
        let manifest = child(root, "manifest", OPF_NS)
            .ok_or_else(|| structure(&package_path, "missing manifest"))?;
        let (spine_index, spine) = child_with_index(root, "spine", OPF_NS)
            .ok_or_else(|| structure(&package_path, "missing spine"))?;
        let spine_step = element_step(spine_index, spine);
        let manifest = manifest
            .children()
            .filter(|&node| has_tag(node, "item", OPF_NS))
            .filter_map(|node| {
                Some((
                    node.attribute("id")?.to_owned(),
                    Resource {
                        is_xhtml: node.attribute("media-type") == Some("application/xhtml+xml"),
                        href: node.attribute("href").map(str::to_owned),
                        fallback: node.attribute("fallback").map(str::to_owned),
                    },
                ))
            })
            .collect();
        let spine = spine
            .children()
            .filter(Node::is_element)
            .enumerate()
            .filter(|&(_, node)| has_tag(node, "itemref", OPF_NS))
            .map(|(index, node)| SpineItem {
                idref: node.attribute("idref").map(str::to_owned),
                package_cfi: CfiPath::new(
                    vec![spine_step.clone(), element_step(index, node)],
                    Vec::new(),
                    None,
                )
                .expect("extracted package path is valid"),
            })
            .collect();
        let metadata = child(root, "metadata", OPF_NS);
        let metadata_value = |name| {
            metadata?
                .children()
                .filter(|node| node.has_tag_name((DC_NS, name)))
                .filter_map(|node| node.text().map(str::trim))
                .find(|text| !text.is_empty())
                .map(str::to_owned)
        };
        let language = metadata.and_then(|metadata| {
            metadata
                .children()
                .filter(|node| node.has_tag_name((DC_NS, "language")))
                .filter_map(|node| node.text().map(str::trim))
                .find_map(|text| text.parse::<LanguageTag>().ok())
        });
        let metadata = DocumentMetadata {
            title: metadata_value("title"),
            author: metadata_value("creator"),
            language,
        };

        Ok((
            Self {
                entries,
                package_path,
                manifest,
                spine,
            },
            metadata,
        ))
    }

    /// Number of spine item references, including items without XHTML content.
    pub(super) fn spine_len(&self) -> usize {
        self.spine.len()
    }

    /// Finds the spine occurrence selected by package steps.
    pub(super) fn find_spine(&self, steps: &[Step]) -> SpineLookup {
        for (index, item) in self.spine.iter().enumerate() {
            let actual = item.package_cfi.package_steps();
            if actual.len() != steps.len()
                || !actual
                    .iter()
                    .zip(steps)
                    .all(|(actual, requested)| actual.index() == requested.index())
            {
                continue;
            }
            let asserted = actual.iter().zip(steps).all(|(actual, requested)| {
                requested
                    .id_assertion()
                    .is_none_or(|requested| actual.id_assertion() == Some(requested))
            });
            return if asserted {
                SpineLookup::Found(index)
            } else {
                SpineLookup::AssertionMismatch
            };
        }
        SpineLookup::NotFound
    }

    /// Reads the XHTML resource for a spine occurrence. Returns no value when
    /// the occurrence has no XHTML resource, even through fallbacks.
    pub(super) fn read_spine_xhtml(
        &mut self,
        spine_index: usize,
    ) -> Result<Option<(CfiPath, String, String)>, EpubError> {
        let item = self
            .spine
            .get(spine_index)
            .ok_or_else(|| structure(&self.package_path, "unknown spine occurrence"))?;
        let idref = item
            .idref
            .as_deref()
            .ok_or_else(|| structure(&self.package_path, "spine item without idref"))?;
        let Some(href) = xhtml_resource(&self.manifest, idref, &self.package_path)? else {
            return Ok(None);
        };
        let path = resolve_path(&self.package_path, href)?;
        let xhtml = self.entries.read_xml(&path)?;
        Ok(Some((item.package_cfi.clone(), path, xhtml)))
    }

    /// Visits XHTML bodies one at a time, using the original zero-based spine
    /// index even for fallbacks. Skips non-XHTML items without an XHTML
    /// fallback and stops on the first error, including visitor errors.
    pub(super) fn for_each_xhtml_body(
        &mut self,
        mut visit: impl FnMut(usize, &CfiPath, Node<'_, '_>) -> Result<(), EpubError>,
    ) -> Result<(), EpubError> {
        for (spine_index, item) in self.spine.iter().enumerate() {
            let idref = item
                .idref
                .as_deref()
                .ok_or_else(|| structure(&self.package_path, "spine item without idref"))?;
            let Some(href) = xhtml_resource(&self.manifest, idref, &self.package_path)? else {
                continue;
            };
            let path = resolve_path(&self.package_path, href)?;
            let xhtml = self.entries.read_xml(&path)?;
            let xhtml = parse_xml(&path, &xhtml)?;
            let root = xhtml.root_element();
            if !has_tag(root, "html", XHTML_NS) {
                return Err(structure(&path, "missing XHTML root element"));
            }
            let (body_index, body) = child_with_index(root, "body", XHTML_NS)
                .ok_or_else(|| structure(&path, "missing XHTML body"))?;
            let body_step = element_step(body_index, body);
            let base_cfi = CfiPath::new(
                item.package_cfi.package_steps().to_vec(),
                vec![body_step],
                None,
            )
            .expect("extracted content path is valid");
            visit(spine_index, &base_cfi, body)?;
        }
        Ok(())
    }
}

/// ZIP reader with a shared budget for decompressed entry bytes.
struct Entries<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    /// Bytes left from the initial 128 MiB budget, counting repeated reads.
    remaining: u64,
}

impl Entries<'_> {
    /// Reads one entry within the 16 MiB entry cap and remaining archive budget.
    /// Decodes UTF-8 or BOM-marked UTF-16 and strips the BOM if present.
    fn read_xml(&mut self, path: &str) -> Result<String, EpubError> {
        let entry = self.zip.by_name(path).map_err(|source| EpubError::Entry {
            path: path.into(),
            source,
        })?;
        let limit = self.remaining.min(16 * 1024 * 1024);
        if entry.size() > limit {
            return Err(EpubError::Limit(path.into()));
        }
        let mut bytes = Vec::new();
        entry
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|source| EpubError::Read {
                path: path.into(),
                source,
            })?;
        if bytes.len() as u64 > limit {
            return Err(EpubError::Limit(path.into()));
        }
        self.remaining -= bytes.len() as u64;

        let encoding_error = || EpubError::Encoding(path.into());
        let (utf16, little_endian) = match bytes.as_slice() {
            [0xff, 0xfe, rest @ ..] => (rest, true),
            [0xfe, 0xff, rest @ ..] => (rest, false),
            _ => {
                let mut text = String::from_utf8(bytes).map_err(|_| encoding_error())?;
                if text.starts_with('\u{feff}') {
                    text.drain(..'\u{feff}'.len_utf8());
                }
                return Ok(text);
            }
        };
        let (units, remainder) = utf16.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(encoding_error());
        }
        char::decode_utf16(units.iter().copied().map(if little_endian {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        }))
        .collect::<Result<String, _>>()
        .map_err(|_| encoding_error())
    }
}

/// Returns the ZIP path of the first OPF rootfile with a `full-path` in `container.xml`.
fn package_path(entries: &mut Entries<'_>) -> Result<String, EpubError> {
    let container = entries.read_xml(CONTAINER_PATH)?;
    let container = parse_xml(CONTAINER_PATH, &container)?;
    let container = container.root_element();
    if !has_tag(container, "container", CONTAINER_NS) {
        return Err(structure(CONTAINER_PATH, "missing container element"));
    }
    let path = child(container, "rootfiles", CONTAINER_NS)
        .and_then(|rootfiles| {
            rootfiles.children().find_map(|node| {
                (has_tag(node, "rootfile", CONTAINER_NS)
                    && node.attribute("media-type") == Some("application/oebps-package+xml"))
                .then(|| node.attribute("full-path"))
                .flatten()
            })
        })
        .ok_or_else(|| structure(CONTAINER_PATH, "missing package rootfile"))?;
    resolve_path("", path)
}

/// Parses XML with a 500,000-node limit. Accepts legacy DOCTYPE declarations
/// without internal subsets and never loads external entities.
pub(super) fn parse_xml<'a>(path: &str, text: &'a str) -> Result<XmlDocument<'a>, EpubError> {
    let options = |allow_dtd| ParsingOptions {
        allow_dtd,
        nodes_limit: 500_000,
        entity_resolver: None,
    };
    let result = match XmlDocument::parse_with_options(text, options(false)) {
        Err(roxmltree::Error::DtdDetected) => {
            let mut prolog = Reader::from_str(text);
            loop {
                match prolog.read_event() {
                    Ok(Event::DocType(doctype)) if !doctype.contains('[') => break,
                    Ok(Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::Text(_)) => {}
                    _ => return Err(structure(path, "unsupported DOCTYPE declaration")),
                }
            }
            XmlDocument::parse_with_options(text, options(true))
        }
        result => result,
    };
    result.map_err(|source| EpubError::Xml {
        path: path.into(),
        source,
    })
}

/// Reports a structural problem in the named ZIP entry.
fn structure(path: &str, problem: impl Into<String>) -> EpubError {
    EpubError::Structure {
        path: path.into(),
        problem: problem.into(),
    }
}

/// Matches an element by local name in the expected namespace or no namespace.
pub(super) fn has_tag(node: Node<'_, '_>, name: &str, namespace: &str) -> bool {
    node.has_tag_name((namespace, name))
        || (node.is_element() && node.tag_name().namespace().is_none() && node.has_tag_name(name))
}

/// Finds the first direct child matching the same rules as [`has_tag`], along
/// with its zero-based index among the parent's element children.
pub(super) fn child_with_index<'a, 'input>(
    node: Node<'a, 'input>,
    name: &str,
    namespace: &str,
) -> Option<(usize, Node<'a, 'input>)> {
    node.children()
        .filter(Node::is_element)
        .enumerate()
        .find(|&(_, node)| has_tag(node, name, namespace))
}

/// Finds the first direct child matching the same rules as [`has_tag`].
fn child<'a, 'input>(
    node: Node<'a, 'input>,
    name: &str,
    namespace: &str,
) -> Option<Node<'a, 'input>> {
    child_with_index(node, name, namespace).map(|(_, node)| node)
}

/// Follows manifest fallbacks to the first XHTML URL. A chain ending at a
/// non-XHTML item without a fallback returns `None`; broken or cyclic chains fail.
fn xhtml_resource<'a>(
    manifest: &'a HashMap<String, Resource>,
    mut id: &'a str,
    package_path: &str,
) -> Result<Option<&'a str>, EpubError> {
    for _ in 0..manifest.len() {
        let item = manifest
            .get(id)
            .ok_or_else(|| structure(package_path, format!("unknown manifest item {id}")))?;
        if item.is_xhtml {
            return item
                .href
                .as_deref()
                .map(Some)
                .ok_or_else(|| structure(package_path, format!("item {id} has no href")));
        }
        let Some(fallback) = item.fallback.as_deref() else {
            return Ok(None);
        };
        id = fallback;
    }
    Err(structure(
        package_path,
        format!("invalid fallback chain from manifest item {id}"),
    ))
}

/// Resolves a relative URL against the base file's directory, or the ZIP root
/// if the base is empty. Drops queries and fragments, decodes each segment,
/// and rejects paths that escape the ZIP root.
fn resolve_path(base_file: &str, href: &str) -> Result<String, EpubError> {
    let invalid = || EpubError::Path(href.into());
    let path = href.split(['?', '#']).next().unwrap_or_default();
    if path.is_empty()
        || path.starts_with('/')
        || path.split('/').next().unwrap_or("").contains(':')
    {
        return Err(invalid());
    }
    let base = base_file
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let mut parts = base
        .split('/')
        .filter(|part| !part.is_empty())
        .map(std::borrow::Cow::Borrowed)
        .collect::<Vec<_>>();
    for segment in path.split('/') {
        let part = percent_decode_str(segment)
            .decode_utf8()
            .map_err(|_| invalid())?;
        match part.as_ref() {
            "" => return Err(invalid()),
            "." => {}
            ".." => {
                parts.pop().ok_or_else(invalid)?;
            }
            _ if part.contains(['/', '\\', '\0']) => return Err(invalid()),
            _ => parts.push(part),
        }
    }
    if parts.is_empty() {
        return Err(invalid());
    }
    Ok(parts.join("/"))
}
