use std::{
    cmp::Ordering,
    collections::HashMap,
    io::{self, Cursor, Read},
};

use percent_encoding::percent_decode_str;
use quick_xml::{Reader, events::Event};
use roxmltree::{Document as XmlDocument, Node, ParsingOptions};
use thiserror::Error;
use zip::{ZipArchive, result::ZipError};

use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, SourceMap, TextOffset};

#[cfg(test)]
pub(super) mod tests;

/// The zero-based text-node ordinal under the parsed XHTML body, including
/// nodes skipped by extraction. A renderer must preserve these identities.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct TextNodeId(usize);

#[derive(Clone, PartialEq, Eq)]
pub struct EpubLocation {
    spine_index: usize,
    text_node_id: TextNodeId,
    utf16_offset: usize,
}

impl Ord for EpubLocation {
    fn cmp(&self, other: &Self) -> Ordering {
        self.spine_index
            .cmp(&other.spine_index)
            .then_with(|| self.text_node_id.cmp(&other.text_node_id))
            .then_with(|| self.utf16_offset.cmp(&other.utf16_offset))
    }
}

impl PartialOrd for EpubLocation {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Error)]
pub enum EpubError {
    #[error("could not open EPUB archive: {0}")]
    Archive(#[source] ZipError),
    #[error("could not open EPUB entry {path}: {source}")]
    Entry { path: String, source: ZipError },
    #[error("could not read EPUB entry {path}: {source}")]
    Read { path: String, source: io::Error },
    #[error("invalid XML in EPUB entry {path}: {source}")]
    Xml {
        path: String,
        source: roxmltree::Error,
    },
    #[error("unsupported or invalid XML encoding in EPUB entry {0}")]
    Encoding(String),
    #[error("invalid EPUB resource path: {0}")]
    Path(String),
    #[error("invalid EPUB structure in {path}: {problem}")]
    Structure { path: String, problem: String },
    #[error("EPUB extraction limit exceeded in {0}")]
    Limit(String),
    #[error("could not map extracted EPUB text: {0:?}")]
    MapRun(MapRunError),
}

pub struct EpubDocument {
    bytes: Vec<u8>,
}

impl EpubDocument {
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
        }
    }
}

impl Document for EpubDocument {
    type SourceLocation = EpubLocation;
    type Error = EpubError;

    fn extract(&self) -> Result<ExtractedDocument<Self>, Self::Error> {
        let mut archive = Archive {
            zip: ZipArchive::new(Cursor::new(self.bytes.as_slice())).map_err(EpubError::Archive)?,
            remaining: 128 * 1024 * 1024,
        };
        let container = archive.read_xml(CONTAINER_PATH)?;
        let container = parse_xml(CONTAINER_PATH, &container)?;
        let container = container.root_element();
        if !has_tag(container, "container", CONTAINER_NS) {
            return Err(structure(CONTAINER_PATH, "missing container element"));
        }
        let package_path = child(container, "rootfiles", CONTAINER_NS)
            .and_then(|rootfiles| {
                rootfiles.children().find_map(|node| {
                    (has_tag(node, "rootfile", CONTAINER_NS)
                        && node.attribute("media-type") == Some("application/oebps-package+xml"))
                    .then(|| node.attribute("full-path"))
                    .flatten()
                })
            })
            .ok_or_else(|| structure(CONTAINER_PATH, "missing package rootfile"))?;
        let package_path = resolve_path("", package_path)?;
        let package = archive.read_xml(&package_path)?;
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
            .filter_map(|node| Some((node.attribute("id")?, node)))
            .collect::<HashMap<_, _>>();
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

        let mut output = TextOutput::default();
        for (spine_index, item) in spine
            .children()
            .filter(|&node| has_tag(node, "itemref", OPF_NS))
            .enumerate()
        {
            let idref = item
                .attribute("idref")
                .ok_or_else(|| structure(&package_path, "spine item without idref"))?;
            let Some(href) = xhtml_resource(&manifest, idref, &package_path)? else {
                continue;
            };
            let path = resolve_path(&package_path, href)?;
            let xhtml = archive.read_xml(&path)?;
            let xhtml = parse_xml(&path, &xhtml)?;
            let root = xhtml.root_element();
            if !has_tag(root, "html", XHTML_NS) {
                return Err(structure(&path, "missing XHTML root element"));
            }
            let body = child(root, "body", XHTML_NS)
                .ok_or_else(|| structure(&path, "missing XHTML body"))?;
            output.request(Separator::Paragraph);
            output.read_body(body, spine_index)?;
        }

        Ok(ExtractedDocument {
            metadata,
            plaintext: output.text,
            source_map: output.source_map,
            word_boundaries: Default::default(),
            sentence_boundaries: Default::default(),
        })
    }

    fn source_char_width(character: char) -> usize {
        character.len_utf16()
    }

    fn source_distance(start: &EpubLocation, end: &EpubLocation) -> Option<usize> {
        if start.spine_index != end.spine_index || start.text_node_id != end.text_node_id {
            return None;
        }

        end.utf16_offset.checked_sub(start.utf16_offset)
    }

    fn advance_source(start: &EpubLocation, distance: usize) -> Option<EpubLocation> {
        Some(EpubLocation {
            utf16_offset: start.utf16_offset.checked_add(distance)?,
            ..start.clone()
        })
    }
}

const CONTAINER_PATH: &str = "META-INF/container.xml";
const CONTAINER_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:container";
const OPF_NS: &str = "http://www.idpf.org/2007/opf";
const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

struct Archive<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    remaining: u64,
}

impl Archive<'_> {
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

fn xhtml_resource<'a, 'input>(
    manifest: &HashMap<&'a str, Node<'a, 'input>>,
    mut id: &'a str,
    package_path: &str,
) -> Result<Option<&'a str>, EpubError> {
    for _ in 0..manifest.len() {
        let item = manifest
            .get(id)
            .ok_or_else(|| structure(package_path, format!("unknown manifest item {id}")))?;
        if item.attribute("media-type") == Some("application/xhtml+xml") {
            return item
                .attribute("href")
                .map(Some)
                .ok_or_else(|| structure(package_path, format!("item {id} has no href")));
        }
        let Some(fallback) = item.attribute("fallback") else {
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

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Separator {
    #[default]
    None,
    Space,
    Tab,
    Line,
    Paragraph,
}

#[derive(Clone, Default)]
struct Pending {
    separator: Separator,
    breaks: usize,
    space_source: Option<EpubLocation>,
}

struct TextOutput {
    text: String,
    source_map: SourceMap<EpubDocument>,
    pending: Pending,
}

impl Default for TextOutput {
    fn default() -> Self {
        Self {
            text: String::new(),
            source_map: SourceMap::empty(),
            pending: Pending::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct TextContext {
    preformatted: bool,
    in_cell: bool,
    in_list_item: bool,
}

enum Visit<'a, 'input> {
    Enter(Node<'a, 'input>, TextContext),
    Leave {
        separator: Separator,
        text_start: usize,
        previous: Pending,
    },
}

impl TextOutput {
    fn read_body(&mut self, body: Node<'_, '_>, spine_index: usize) -> Result<(), EpubError> {
        let mut next_text_node = 0;
        let mut stack = vec![Visit::Enter(body, TextContext::default())];
        while let Some(visit) = stack.pop() {
            let (node, mut context) = match visit {
                Visit::Enter(node, context) => (node, context),
                Visit::Leave {
                    separator,
                    text_start,
                    previous,
                } => {
                    if text_start == self.text.len() {
                        self.pending = previous;
                    } else {
                        self.request(separator);
                    }
                    continue;
                }
            };

            if node.is_text() {
                let source = EpubLocation {
                    spine_index,
                    text_node_id: TextNodeId(next_text_node),
                    utf16_offset: 0,
                };
                next_text_node += 1;
                if let Some(text) = node.text() {
                    self.read_text(text, source, context.preformatted)?;
                }
            } else if node.is_element() {
                let tag = node.tag_name();
                if node.attribute("hidden").is_some()
                    || matches!(tag.namespace(), Some(ns) if ns != XHTML_NS)
                    || matches!(
                        tag.name(),
                        "script" | "style" | "template" | "rt" | "rp" | "rtc" | "svg" | "math"
                    )
                {
                    next_text_node += node.descendants().filter(Node::is_text).count();
                    continue;
                }

                let separator = match tag.name() {
                    "br" => {
                        self.pending.breaks += 1;
                        continue;
                    }
                    "hr" => {
                        self.request(Separator::Paragraph);
                        continue;
                    }
                    "td" | "th" => Separator::Tab,
                    "li" | "dt" | "dd" | "tr" => Separator::Line,
                    "address" | "article" | "aside" | "blockquote" | "div" | "dl" | "figure"
                    | "figcaption" | "footer" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                    | "header" | "main" | "nav" | "ol" | "p" | "pre" | "section" | "table"
                    | "ul" => {
                        if context.in_cell {
                            Separator::Space
                        } else if context.in_list_item {
                            Separator::Line
                        } else {
                            Separator::Paragraph
                        }
                    }
                    _ => Separator::None,
                };
                if separator != Separator::None {
                    stack.push(Visit::Leave {
                        separator,
                        text_start: self.text.len(),
                        previous: self.pending.clone(),
                    });
                    self.request(separator);
                }
                context.preformatted |= tag.name() == "pre";
                context.in_cell |= matches!(tag.name(), "td" | "th");
                context.in_list_item |= matches!(tag.name(), "li" | "dt" | "dd");
                stack.extend(
                    node.children()
                        .rev()
                        .map(|node| Visit::Enter(node, context)),
                );
            }
        }
        Ok(())
    }

    fn read_text(
        &mut self,
        text: &str,
        mut source: EpubLocation,
        preformatted: bool,
    ) -> Result<(), EpubError> {
        if text.is_empty() {
            return Ok(());
        }
        if preformatted {
            self.flush()?;
            return self.emit(text, source);
        }

        let mut whitespace = text.match_indices(is_collapsible_space).peekable();
        let mut run_start = 0;
        while let Some((start, space)) = whitespace.next() {
            let mut end = start + 1;
            while whitespace.peek().is_some_and(|&(next, _)| next == end) {
                whitespace.next();
                end += 1;
            }
            let single_space = end == start + 1 && space == " ";
            // Keep literal interior spaces in the surrounding mapped run.
            if single_space && start > run_start && end < text.len() {
                continue;
            }
            if run_start < start {
                let run = &text[run_start..start];
                self.flush()?;
                self.emit(run, source.clone())?;
                source.utf16_offset += run.encode_utf16().count();
            }
            let untouched_space = single_space && self.pending.separator == Separator::None;
            self.request(Separator::Space);
            self.pending.space_source = untouched_space.then(|| source.clone());
            source.utf16_offset += end - start;
            run_start = end;
        }
        if run_start < text.len() {
            self.flush()?;
            self.emit(&text[run_start..], source)?;
        }
        Ok(())
    }

    fn request(&mut self, separator: Separator) {
        if separator > self.pending.separator {
            self.pending.separator = separator;
            self.pending.space_source = None;
        }
    }

    fn flush(&mut self) -> Result<(), EpubError> {
        let pending = std::mem::take(&mut self.pending);
        if self.text.is_empty() {
            return Ok(());
        }
        let structural_lines = match pending.separator {
            Separator::Paragraph => 2,
            Separator::Line => 1,
            _ => 0,
        };
        let lines = pending.breaks.max(structural_lines);
        if lines != 0 {
            self.text.extend(std::iter::repeat_n('\n', lines));
        } else {
            match pending.separator {
                Separator::Space => {
                    if let Some(source) = pending.space_source {
                        return self.emit(" ", source);
                    }
                    self.text.push(' ');
                }
                Separator::Tab => self.text.push('\t'),
                _ => {}
            }
        }
        Ok(())
    }

    fn emit(&mut self, text: &str, source: EpubLocation) -> Result<(), EpubError> {
        self.source_map
            .map_run(TextOffset(self.text.len() as u64), source, text)
            .map_err(EpubError::MapRun)?;
        self.text.push_str(text);
        Ok(())
    }
}

fn is_collapsible_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\r' | '\n' | '\u{000c}')
}
