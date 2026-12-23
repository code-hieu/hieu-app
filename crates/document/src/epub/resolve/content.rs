//! An owned CFI-addressed view of one XHTML body.

use roxmltree::Node;

use super::CfiResolveError;
use crate::epub::XHTML_NS;
use crate::epub::archive::child_with_index;
use crate::epub::cfi::{Offset, Step, TextAssertion, character_data_step, element_step};

/// Resolves CFI content paths within one parsed XHTML body.
pub(super) struct ContentIndex {
    package_steps: Vec<Step>,
    body_step: Step,
    nodes: Vec<ContentNode>,
}

pub(super) struct ResolvedContentPoint {
    pub source_utf16_offset: usize,
    pub content_steps: Vec<Step>,
    pub offset: Option<Offset>,
}

struct ContentNode {
    step: Step,
    source_start: usize,
    addressable: bool,
    kind: NodeKind,
    children: Vec<usize>,
}

enum NodeKind {
    Element,
    Text { text: String },
    Skipped,
}

struct Builder {
    nodes: Vec<ContentNode>,
    cursor: usize,
}

impl ContentIndex {
    /// Builds the index from a parsed XHTML document's root element.
    pub(super) fn new(
        package_steps: Vec<Step>,
        root: Node<'_, '_>,
    ) -> Result<Self, CfiResolveError> {
        let (body_index, body) =
            child_with_index(root, "body", XHTML_NS).ok_or(CfiResolveError::NotContentPoint)?;
        let body_step = element_step(body_index, body);
        let mut builder = Builder {
            nodes: Vec::new(),
            cursor: 0,
        };
        let body_node = builder.build_element(body, body_step.clone());
        assert_eq!(body_node, 0);
        Ok(Self {
            package_steps,
            body_step,
            nodes: builder.nodes,
        })
    }

    pub(super) fn package_steps(&self) -> &[Step] {
        &self.package_steps
    }

    /// Resolves content steps and a terminal offset to a canonical point and
    /// its UTF-16 offset from the start of the body's source text.
    pub(super) fn resolve(
        &self,
        requested_steps: &[Step],
        requested_offset: &Option<Offset>,
    ) -> Result<ResolvedContentPoint, CfiResolveError> {
        let Some((first, rest)) = requested_steps.split_first() else {
            return Err(CfiResolveError::NotContentPoint);
        };
        if first.index != self.body_step.index {
            return Err(CfiResolveError::ContentNotFound);
        }
        self.check_assertion(&self.body_step, first)?;

        let mut current = 0;
        let mut canonical_steps = Vec::with_capacity(requested_steps.len());
        canonical_steps.push(self.body_step.clone());

        for requested in rest {
            let Some(child) = self.nodes[current]
                .children
                .iter()
                .copied()
                .find(|&index| self.nodes[index].step.index == requested.index)
            else {
                return Err(CfiResolveError::ContentNotFound);
            };
            if !self.nodes[child].addressable {
                return Err(CfiResolveError::NotAddressable);
            }
            self.check_assertion(&self.nodes[child].step, requested)?;
            current = child;
            canonical_steps.push(self.nodes[current].step.clone());
        }

        let node = &self.nodes[current];
        let (source_utf16_offset, offset) = match requested_offset {
            Some(Offset::Character {
                utf16_offset,
                text_assertion,
            }) => {
                let NodeKind::Text { text } = &node.kind else {
                    return Err(CfiResolveError::OffsetOnElement);
                };
                let length = text.encode_utf16().count();
                let offset = *utf16_offset as usize;
                if offset > length {
                    return Err(CfiResolveError::OffsetOutOfBounds {
                        offset: *utf16_offset,
                        length,
                    });
                }
                if let Some(assertion) = text_assertion {
                    self.verify_text_assertion(current, offset, assertion)?;
                }
                (
                    node.source_start + offset,
                    Some(Offset::Character {
                        utf16_offset: *utf16_offset,
                        text_assertion: None,
                    }),
                )
            }
            None => (node.source_start, None),
        };

        Ok(ResolvedContentPoint {
            source_utf16_offset,
            content_steps: canonical_steps,
            offset,
        })
    }

    fn check_assertion(&self, actual: &Step, requested: &Step) -> Result<(), CfiResolveError> {
        let Some(assertion) = &requested.id_assertion else {
            return Ok(());
        };
        if actual.id_assertion.as_ref() == Some(assertion) {
            Ok(())
        } else {
            Err(CfiResolveError::IdAssertionMismatch)
        }
    }

    fn verify_text_assertion(
        &self,
        target: usize,
        target_offset: usize,
        assertion: &TextAssertion,
    ) -> Result<(), CfiResolveError> {
        let mut before = Vec::new();
        let mut after = Vec::new();
        let mut seen_target = false;
        self.collect_text(
            target,
            target_offset,
            0,
            &mut seen_target,
            &mut before,
            &mut after,
        );
        let before = normalize(&before);
        let after = normalize(&after);

        if let Some(expected) = assertion.before.as_deref().filter(|text| !text.is_empty()) {
            let expected: Vec<u16> = expected.encode_utf16().collect();
            if !before.ends_with(&normalize(&expected)) {
                return Err(CfiResolveError::TextAssertionMismatch);
            }
        }
        if let Some(expected) = assertion.after.as_deref().filter(|text| !text.is_empty()) {
            let expected: Vec<u16> = expected.encode_utf16().collect();
            if !after.starts_with(&normalize(&expected)) {
                return Err(CfiResolveError::TextAssertionMismatch);
            }
        }
        Ok(())
    }

    fn collect_text(
        &self,
        target: usize,
        target_offset: usize,
        current: usize,
        seen_target: &mut bool,
        before: &mut Vec<u16>,
        after: &mut Vec<u16>,
    ) {
        let node = &self.nodes[current];
        match &node.kind {
            NodeKind::Text { text } => {
                let units: Vec<u16> = text.encode_utf16().collect();
                if current == target {
                    let (left, right) = units.split_at(target_offset);
                    before.extend_from_slice(left);
                    after.extend_from_slice(right);
                    *seen_target = true;
                } else if *seen_target {
                    after.extend_from_slice(&units);
                } else {
                    before.extend_from_slice(&units);
                }
                return;
            }
            NodeKind::Skipped => return,
            NodeKind::Element => {}
        }
        for &child in &node.children {
            self.collect_text(target, target_offset, child, seen_target, before, after);
        }
    }
}

impl Builder {
    fn build_element(&mut self, node: Node<'_, '_>, step: Step) -> usize {
        let index = self.nodes.len();
        let source_start = self.cursor;
        self.nodes.push(ContentNode {
            step,
            source_start,
            addressable: true,
            kind: NodeKind::Element,
            children: Vec::new(),
        });

        if is_void_content(node) {
            return index;
        }

        let mut element_count = 0usize;
        let mut pending = String::new();
        for child in node.children() {
            if child.is_element() {
                self.flush_text(index, element_count, std::mem::take(&mut pending));
                let step = element_step(element_count, child);
                element_count += 1;
                let child_index = if is_skipped(child) {
                    self.build_skipped(child, step)
                } else {
                    self.build_element(child, step)
                };
                self.nodes[index].children.push(child_index);
            } else if child.is_text() {
                pending.push_str(child.text().unwrap_or_default());
            }
        }
        self.flush_text(index, element_count, pending);
        index
    }

    fn flush_text(&mut self, parent: usize, element_count: usize, text: String) {
        if text.is_empty() {
            return;
        }
        let length = text.encode_utf16().count();
        let start = self.cursor;
        let index = self.nodes.len();
        self.nodes.push(ContentNode {
            step: character_data_step(element_count),
            source_start: start,
            addressable: true,
            kind: NodeKind::Text { text },
            children: Vec::new(),
        });
        self.cursor += length;
        self.nodes[parent].children.push(index);
    }

    fn build_skipped(&mut self, node: Node<'_, '_>, step: Step) -> usize {
        let length = descendant_text_utf16(node);
        let start = self.cursor;
        let index = self.nodes.len();
        self.nodes.push(ContentNode {
            step,
            source_start: start,
            addressable: false,
            kind: NodeKind::Skipped,
            children: Vec::new(),
        });
        self.cursor += length;
        index
    }
}

fn is_skipped(node: Node<'_, '_>) -> bool {
    let tag = node.tag_name();
    node.attribute("hidden").is_some()
        || matches!(tag.namespace(), Some(ns) if ns != XHTML_NS)
        || matches!(
            tag.name(),
            "script" | "style" | "template" | "rt" | "rp" | "rtc" | "svg" | "math"
        )
}

fn is_void_content(node: Node<'_, '_>) -> bool {
    matches!(node.tag_name().name(), "br" | "hr")
}

fn descendant_text_utf16(node: Node<'_, '_>) -> usize {
    node.descendants()
        .filter(Node::is_text)
        .filter_map(|node| node.text())
        .map(|text| text.encode_utf16().count())
        .sum()
}

fn normalize(units: &[u16]) -> Vec<u16> {
    let mut normalized = Vec::with_capacity(units.len());
    let mut in_space = false;
    for &unit in units {
        if matches!(unit, 0x20 | 0x09 | 0x0d | 0x0a | 0x0c) {
            if !in_space {
                normalized.push(0x20);
                in_space = true;
            }
        } else {
            normalized.push(unit);
            in_space = false;
        }
    }
    normalized
}
