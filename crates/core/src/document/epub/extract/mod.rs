use roxmltree::Node;

use super::{EpubDocument, EpubError, EpubLocation, SourceMap, TextNodeId, TextOffset, XHTML_NS};

#[cfg(test)]
mod tests;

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

pub(super) struct ExtractedText {
    text: String,
    source_map: SourceMap<EpubDocument>,
    pending: Pending,
}

impl Default for ExtractedText {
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

impl ExtractedText {
    pub(super) fn push_body(
        &mut self,
        spine_index: usize,
        body: Node<'_, '_>,
    ) -> Result<(), EpubError> {
        self.request(Separator::Paragraph);
        self.read_body(body, spine_index)
    }

    pub(super) fn finish(self) -> (String, SourceMap<EpubDocument>) {
        (self.text, self.source_map)
    }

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
