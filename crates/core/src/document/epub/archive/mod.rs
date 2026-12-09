use std::{
    collections::HashMap,
    io::{Cursor, Read},
};

use percent_encoding::percent_decode_str;
use quick_xml::{Reader, events::Event};
use roxmltree::{Document as XmlDocument, Node, ParsingOptions};
use zip::ZipArchive;

use super::{DocumentMetadata, EpubError, XHTML_NS};

#[cfg(test)]
pub(super) mod tests;

const CONTAINER_PATH: &str = "META-INF/container.xml";
const CONTAINER_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:container";
const OPF_NS: &str = "http://www.idpf.org/2007/opf";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";

pub(super) struct Archive<'a> {
    entries: Entries<'a>,
    package_path: String,
    manifest: HashMap<String, Resource>,
    spine: Vec<Option<String>>,
}

struct Resource {
    is_xhtml: bool,
    href: Option<String>,
    fallback: Option<String>,
}

impl<'a> Archive<'a> {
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
        let spine = child(root, "spine", OPF_NS)
            .ok_or_else(|| structure(&package_path, "missing spine"))?;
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
            .filter(|&node| has_tag(node, "itemref", OPF_NS))
            .map(|node| node.attribute("idref").map(str::to_owned))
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
        let metadata = DocumentMetadata {
            title: metadata_value("title"),
            author: metadata_value("creator"),
            language: None,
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

    /// Visits one parsed XHTML body at a time with its original spine index.
    pub(super) fn for_each_xhtml_body(
        &mut self,
        mut visit: impl FnMut(usize, Node<'_, '_>) -> Result<(), EpubError>,
    ) -> Result<(), EpubError> {
        for (spine_index, idref) in self.spine.iter().enumerate() {
            let idref = idref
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
            let body = child(root, "body", XHTML_NS)
                .ok_or_else(|| structure(&path, "missing XHTML body"))?;
            visit(spine_index, body)?;
        }
        Ok(())
    }
}

struct Entries<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    remaining: u64,
}

impl Entries<'_> {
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

fn parse_xml<'a>(path: &str, text: &'a str) -> Result<XmlDocument<'a>, EpubError> {
    let options = |allow_dtd| ParsingOptions {
        allow_dtd,
        nodes_limit: 500_000,
        entity_resolver: None,
    };
    let result = match XmlDocument::parse_with_options(text, options(false)) {
        Err(roxmltree::Error::DtdDetected) => {
            // Tolerate legacy DOCTYPE declarations without loading external
            // entities or allowing expansion of internal entity declarations.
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

fn structure(path: &str, problem: impl Into<String>) -> EpubError {
    EpubError::Structure {
        path: path.into(),
        problem: problem.into(),
    }
}

fn has_tag(node: Node<'_, '_>, name: &str, namespace: &str) -> bool {
    node.has_tag_name((namespace, name))
        || (node.is_element() && node.tag_name().namespace().is_none() && node.has_tag_name(name))
}

fn child<'a, 'input>(
    node: Node<'a, 'input>,
    name: &str,
    namespace: &str,
) -> Option<Node<'a, 'input>> {
    node.children().find(|&node| has_tag(node, name, namespace))
}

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

/// Resolves a local EPUB URL to a ZIP entry, without consulting the filesystem.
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
