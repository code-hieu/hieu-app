use std::{cmp::Ordering, io};

use roxmltree::Node;
use thiserror::Error;
use zip::result::ZipError;

use super::source_map::MapRunError;
use super::{Document, DocumentMetadata, ExtractedDocument, SourceMap, TextOffset};
use archive::Archive;

mod archive;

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
        let (mut archive, metadata) = Archive::open(&self.bytes)?;
        let mut output = TextOutput::default();
        archive.for_each_xhtml_body(|spine_index, body| {
            output.request(Separator::Paragraph);
            output.read_body(body, spine_index)
        })?;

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

const XHTML_NS: &str = "http://www.w3.org/1999/xhtml";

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
