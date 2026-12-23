//! Flattens XHTML bodies into plaintext and maps unchanged runs to their source.

use roxmltree::Node;

use super::cfi::{CfiPath, Offset, Step, character_data_step, element_step};
use super::{EpubDocument, EpubError, EpubLocation, SourceMap, TextNodeId, TextOffset, XHTML_NS};

#[cfg(test)]
mod tests;

/// Separator requests in increasing priority, so a stronger request replaces
/// a weaker one.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Separator {
    #[default]
    None,
    Space,
    Tab,
    Line,
    Paragraph,
}

/// Whitespace waiting to be emitted before the next text run.
#[derive(Clone, Default)]
struct Pending {
    separator: Separator,
    /// Explicit `<br>` breaks accumulate independently of separator requests.
    breaks: usize,
    /// Source of a single literal space that can be emitted unchanged.
    space_source: Option<EpubLocation>,
    /// CFI location of the same literal space.
    space_cfi: Option<CfiPath>,
    /// Whole-document UTF-16 offset of the same literal space.
    space_document_utf16_offset: Option<usize>,
}

/// Accumulates plaintext and its source map across spine items.
pub(super) struct ExtractedText {
    text: String,
    source_map: SourceMap<EpubDocument>,
    pending: Pending,
    document_utf16_offset: usize,
}

impl Default for ExtractedText {
    /// Starts with empty plaintext, an empty source map, and no pending whitespace.
    fn default() -> Self {
        Self {
            text: String::new(),
            source_map: SourceMap::empty(),
            pending: Pending::default(),
            document_utf16_offset: 0,
        }
    }
}

/// Inherited element context for whitespace and block separator handling.
#[derive(Clone, Copy, Default)]
struct TextContext {
    preformatted: bool,
    in_cell: bool,
    in_list_item: bool,
}

/// CFI state to apply when entering a node.
enum EnterCfi {
    /// An element step to append, or `None` for the starting body whose step
    /// is already in the base content path.
    Element(Option<Step>),
    Text {
        chunk_step: Step,
        utf16_offset: usize,
    },
}

/// A step in the depth-first walk of a body.
enum Visit<'a, 'input> {
    Enter {
        node: Node<'a, 'input>,
        context: TextContext,
        cfi: EnterCfi,
    },
    /// Restores the previous pending whitespace if the element emitted no
    /// text; otherwise requests its closing separator.
    Leave {
        separator: Separator,
        text_start: usize,
        previous: Pending,
    },
    PopCfi,
}

impl ExtractedText {
    /// Appends a body at its original spine index and requests a paragraph
    /// break before its text. Call in spine order.
    pub(super) fn push_body(
        &mut self,
        spine_index: usize,
        base_cfi: &CfiPath,
        body: Node<'_, '_>,
    ) -> Result<(), EpubError> {
        self.request(Separator::Paragraph);
        self.read_body(body, spine_index, base_cfi)
    }

    /// Returns the plaintext and source map, discarding pending separators.
    pub(super) fn finish(self) -> (String, SourceMap<EpubDocument>) {
        (self.text, self.source_map)
    }

    /// Walks the body in document order. Text in skipped subtrees still counts
    /// toward later text-node IDs.
    fn read_body(
        &mut self,
        body: Node<'_, '_>,
        spine_index: usize,
        base_cfi: &CfiPath,
    ) -> Result<(), EpubError> {
        let package_steps = base_cfi.package_steps.clone();
        let mut content_steps = base_cfi.content_steps.clone();
        let mut next_text_node = 0;
        let mut stack = vec![Visit::Enter {
            node: body,
            context: TextContext::default(),
            cfi: EnterCfi::Element(None),
        }];
        while let Some(visit) = stack.pop() {
            let (node, mut context, cfi) = match visit {
                Visit::Enter { node, context, cfi } => (node, context, cfi),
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
                Visit::PopCfi => {
                    content_steps.pop();
                    continue;
                }
            };

            if node.is_text() {
                let EnterCfi::Text {
                    chunk_step,
                    utf16_offset,
                } = cfi
                else {
                    continue;
                };
                let source = EpubLocation {
                    spine_index,
                    text_node_id: TextNodeId(next_text_node),
                    utf16_offset: 0,
                };
                next_text_node += 1;
                if let Some(text) = node.text() {
                    let mut text_steps = content_steps.clone();
                    text_steps.push(chunk_step);
                    let mut text_cfi = CfiPath {
                        package_steps: package_steps.clone(),
                        content_steps: text_steps,
                        offset: Some(Offset::Character {
                            utf16_offset: u32::try_from(utf16_offset)
                                .expect("EPUB entry size keeps UTF-16 offsets within u32"),
                            text_assertion: None,
                        }),
                    };
                    self.document_utf16_offset = self.read_text(
                        text,
                        source,
                        &mut text_cfi,
                        self.document_utf16_offset,
                        context.preformatted,
                    )?;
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
                    let mut skipped_text_nodes = 0;
                    let mut skipped_utf16 = 0;
                    for descendant in node.descendants().filter(Node::is_text) {
                        skipped_text_nodes += 1;
                        skipped_utf16 += descendant
                            .text()
                            .map_or(0, |text| text.encode_utf16().count());
                    }
                    next_text_node += skipped_text_nodes;
                    self.document_utf16_offset += skipped_utf16;
                    continue;
                }

                let EnterCfi::Element(step) = cfi else {
                    continue;
                };
                if let Some(step) = step {
                    content_steps.push(step);
                    stack.push(Visit::PopCfi);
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

                let mut entries = Vec::new();
                let mut element_count = 0;
                let mut text_offset = 0;
                for child in node.children() {
                    if child.is_element() {
                        let step = element_step(element_count, child);
                        element_count += 1;
                        text_offset = 0;
                        entries.push(Visit::Enter {
                            node: child,
                            context,
                            cfi: EnterCfi::Element(Some(step)),
                        });
                    } else if child.is_text() {
                        let step = character_data_step(element_count);
                        let offset = text_offset;
                        text_offset += child.text().map_or(0, |text| text.encode_utf16().count());
                        entries.push(Visit::Enter {
                            node: child,
                            context,
                            cfi: EnterCfi::Text {
                                chunk_step: step,
                                utf16_offset: offset,
                            },
                        });
                    }
                }
                stack.extend(entries.into_iter().rev());
            }
        }
        Ok(())
    }

    /// Preserves preformatted text and collapses HTML whitespace elsewhere.
    /// Source offsets still advance in UTF-16 units through collapsed runs.
    fn read_text(
        &mut self,
        text: &str,
        mut source: EpubLocation,
        cfi: &mut CfiPath,
        mut document_utf16_offset: usize,
        preformatted: bool,
    ) -> Result<usize, EpubError> {
        if text.is_empty() {
            return Ok(document_utf16_offset);
        }
        if preformatted {
            self.flush()?;
            self.emit(text, source, cfi, document_utf16_offset)?;
            return Ok(document_utf16_offset + text.encode_utf16().count());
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
                self.emit(run, source.clone(), cfi, document_utf16_offset)?;
                let utf16_len = run.encode_utf16().count();
                source.utf16_offset += utf16_len;
                document_utf16_offset += utf16_len;
                advance_cfi_offset(cfi, utf16_len);
            }
            let untouched_space = single_space && self.pending.separator == Separator::None;
            self.request(Separator::Space);
            self.pending.space_source = untouched_space.then(|| source.clone());
            self.pending.space_cfi = untouched_space.then(|| cfi.clone());
            self.pending.space_document_utf16_offset =
                untouched_space.then_some(document_utf16_offset);
            let utf16_len = end - start;
            source.utf16_offset += utf16_len;
            document_utf16_offset += utf16_len;
            advance_cfi_offset(cfi, utf16_len);
            run_start = end;
        }
        if run_start < text.len() {
            self.flush()?;
            self.emit(&text[run_start..], source, cfi, document_utf16_offset)?;
            document_utf16_offset += text[run_start..].encode_utf16().count();
        }
        Ok(document_utf16_offset)
    }

    /// Keeps the strongest separator request and clears the saved space source
    /// if a stronger request replaces it.
    fn request(&mut self, separator: Separator) {
        if separator > self.pending.separator {
            self.pending.separator = separator;
            self.pending.space_source = None;
            self.pending.space_cfi = None;
            self.pending.space_document_utf16_offset = None;
        }
    }

    /// Emits pending whitespace between text runs, dropping it at the start.
    /// Uses the larger of the explicit and structural line-break counts and
    /// maps a space only if it came through unchanged.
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
                    if let (Some(source), Some(cfi), Some(document_utf16_offset)) = (
                        pending.space_source,
                        pending.space_cfi,
                        pending.space_document_utf16_offset,
                    ) {
                        return self.emit(" ", source, &cfi, document_utf16_offset);
                    }
                    self.text.push(' ');
                }
                Separator::Tab => self.text.push('\t'),
                _ => {}
            }
        }
        Ok(())
    }

    /// Maps a nonempty, unchanged run at the current plaintext byte offset
    /// before appending it.
    fn emit(
        &mut self,
        text: &str,
        source: EpubLocation,
        _cfi: &CfiPath,
        _document_utf16_offset: usize,
    ) -> Result<(), EpubError> {
        self.source_map
            .map_run(TextOffset(self.text.len() as u64), source, text)
            .map_err(EpubError::MapRun)?;
        self.text.push_str(text);
        Ok(())
    }
}

/// Advances a text-node CFI's character offset by `utf16_len` units.
fn advance_cfi_offset(cfi: &mut CfiPath, utf16_len: usize) {
    if let Some(Offset::Character { utf16_offset, .. }) = &mut cfi.offset {
        let advance =
            u32::try_from(utf16_len).expect("EPUB entry size keeps UTF-16 offsets within u32");
        *utf16_offset = utf16_offset
            .checked_add(advance)
            .expect("EPUB entry size keeps UTF-16 offsets within u32");
    }
}

/// Matches HTML's ASCII whitespace; nonbreaking spaces are preserved.
fn is_collapsible_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\r' | '\n' | '\u{000c}')
}
