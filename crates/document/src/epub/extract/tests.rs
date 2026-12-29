use std::fmt::Write as _;

use proptest::prelude::*;

use super::super::cfi::{CfiPath, EpubCfi, Offset, Step};
use super::{EpubDocument, EpubLocation, ExtractedText, SourceMap, TextOffset, XHTML_NS};

fn test_package_steps() -> Vec<Step> {
    vec![Step::new(2, None).unwrap()]
}

/// Wraps an XHTML fragment in a body and extracts it at spine index zero.
fn single_chapter(body: &str) -> (String, SourceMap<EpubDocument>) {
    let xhtml = format!(r#"<body xmlns="{XHTML_NS}">{body}</body>"#);
    let document = roxmltree::Document::parse(&xhtml).unwrap();
    let mut extracted = ExtractedText::default();
    let empty_prefix = CfiPath::new(test_package_steps(), Vec::new(), None).unwrap();
    extracted
        .push_body(&empty_prefix, document.root_element())
        .unwrap();
    extracted.finish()
}

fn location_with_steps(
    steps: &[u32],
    utf16_offset: u32,
    source_utf16_offset: usize,
) -> EpubLocation {
    EpubLocation {
        source_utf16_offset,
        cfi: EpubCfi::Point(
            CfiPath::new(
                test_package_steps(),
                steps
                    .iter()
                    .map(|&index| Step::new(index, None).unwrap())
                    .collect(),
                Some(Offset::Character {
                    utf16_offset,
                    text_assertion: None,
                }),
            )
            .unwrap(),
        ),
    }
}

#[test]
fn flattens_html_structure_without_adding_spaces_inside_words() {
    let (plaintext, map) = single_chapter(concat!(
        "<script>not visible</script><h1>Title</h1>",
        "<p>un<em>broken</em>  and <span>   linked</span> ",
        "<span hidden=\"hidden\">hidden</span><a href=\"elsewhere.xhtml\">text</a>",
        "<br/><br/>line<!-- ignored --><img alt=\"not text\"/> ",
        "<ruby>字<rp>(</rp><rt>ji</rt><rp>)</rp></ruby></p><div/>",
        "<ul><li><p>One</p></li><li><p>Two</p></li></ul>",
        "<table><tr><th><p>Col 1</p></th><th>Col 2</th></tr><tr><td>A</td><td>B</td></tr></table>",
        "<pre>  a\r\n b\t </pre> \n",
    ));

    assert_eq!(
        plaintext,
        "Title\n\nunbroken and linked text\n\nline 字\n\nOne\nTwo\n\nCol 1\tCol 2\nA\tB\n\n  a\n b\t "
    );
    let title_start = location_with_steps(&[4, 1], 0, 11);
    let (before, after) = map.get_source_locations(TextOffset(0));
    assert!(before == Some(title_start.clone()));
    assert!(after == before);
}

#[test]
fn maps_decoded_unicode_and_brackets_collapsed_whitespace() {
    let (plaintext, map) = single_chapter("<p>un<em>broken</em>  café&#160;&amp;😀</p><p>next</p>");
    assert_eq!(plaintext, "unbroken café\u{a0}&😀\n\nnext");

    let (before, after) = map.get_source_locations(TextOffset(2));
    assert!(before == Some(location_with_steps(&[2, 1], 2, 2)));
    assert!(after == Some(location_with_steps(&[2, 2, 1], 0, 2)));
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 3], 1, 9)),
        (Some(TextOffset(8)), Some(TextOffset(9)))
    );
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 3], 7, 15)),
        (Some(TextOffset(16)), Some(TextOffset(16)))
    );
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 3], 9, 17)),
        (Some(TextOffset(17)), Some(TextOffset(21)))
    );
    let (before, after) = map.get_source_locations(TextOffset(22));
    assert!(before == Some(location_with_steps(&[2, 3], 10, 18)));
    assert!(after == Some(location_with_steps(&[4, 1], 0, 18)));
}

#[test]
fn horizontal_rule_requests_paragraph_separator() {
    let (plaintext, _) = single_chapter("<p>A<hr/>B</p>");
    assert_eq!(plaintext, "A\n\nB");
}

#[test]
fn preformatted_text_advances_source_offset_for_later_nodes() {
    let (plaintext, map) = single_chapter("<p>A😀</p><pre>a😀b</pre><p>Z</p>");
    assert_eq!(plaintext, "A😀\n\na😀b\n\nZ");
    let z_bytes = TextOffset(plaintext.find('Z').unwrap() as u64);
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[6, 1], 0, 7)),
        (Some(z_bytes), Some(z_bytes)),
    );
}

#[test]
fn drops_leading_space_but_keeps_interior_space_in_mapped_run() {
    let (plaintext, map) = single_chapter("<p> A B</p>");
    assert_eq!(plaintext, "A B");
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 1], 0, 0)),
        (None, Some(TextOffset(0))),
    );
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 1], 1, 1)),
        (Some(TextOffset(0)), Some(TextOffset(0))),
    );
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 1], 2, 2)),
        (Some(TextOffset(1)), Some(TextOffset(1))),
    );
    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 1], 3, 3)),
        (Some(TextOffset(2)), Some(TextOffset(2))),
    );
}

#[test]
fn preserves_a_literal_space_at_an_inline_boundary() {
    let (plaintext, map) = single_chapter("<p><em>A </em>B</p>");
    assert_eq!(plaintext, "A B");

    assert_eq!(
        map.get_text_offsets(location_with_steps(&[2, 2, 1], 1, 1)),
        (Some(TextOffset(1)), Some(TextOffset(1)))
    );
    let (before, after) = map.get_source_locations(TextOffset(2));
    assert!(before == Some(location_with_steps(&[2, 2, 1], 2, 2)));
    assert!(after == Some(location_with_steps(&[2, 3], 0, 2)));
}

/// Generates nonempty text safe to insert into XHTML without escaping, including
/// multibyte characters, supplementary characters, and combining marks.
fn visible_fragment() -> impl Strategy<Value = String> {
    let character = prop_oneof![
        3 => proptest::char::range('a', 'z'),
        2 => proptest::sample::select(vec!['é', '字', '😀', '\u{0301}']),
    ];
    proptest::collection::vec(character, 1..=8)
        .prop_map(|characters| characters.into_iter().collect())
}

proptest! {
    /// Wrapping fragments in inline elements leaves their concatenated text
    /// unchanged. Each join maps both adjacent node endpoints to the same byte.
    #[test]
    fn inline_wrappers_preserve_text_and_map_joins(
        fragments in proptest::collection::vec(
            (visible_fragment(), proptest::sample::select(vec!["em", "span"])),
            2..=5,
        ),
    ) {
        let mut body = String::from("<p>");
        let mut expected = String::new();
        for (node, (fragment, tag)) in fragments.iter().enumerate() {
            if node == 0 {
                body.push_str(fragment);
            } else {
                write!(body, "<{tag}>{fragment}</{tag}>").unwrap();
            }
            expected.push_str(fragment);
        }
        body.push_str("</p>");

        let (plaintext, map) = single_chapter(&body);
        prop_assert_eq!(plaintext, expected);

        let steps = |node: usize| {
            if node == 0 {
                vec![2, 1]
            } else {
                vec![2, 2 * node as u32, 1]
            }
        };
        let mut byte = 0;
        let mut document_offset = 0;
        for (node, (fragment, _)) in fragments.iter().take(fragments.len() - 1).enumerate() {
            byte += fragment.len();
            let offset = TextOffset(byte as u64);
            let fragment_utf16 = fragment.encode_utf16().count();
            let left = location_with_steps(
                &steps(node),
                fragment_utf16 as u32,
                document_offset + fragment_utf16,
            );
            let right = location_with_steps(
                &steps(node + 1),
                0,
                document_offset + fragment_utf16,
            );
            let (before, after) = map.get_source_locations(offset);
            prop_assert!(before.as_ref() == Some(&left), "preceding node at join {}", node);
            prop_assert!(after.as_ref() == Some(&right), "following node at join {}", node);
            prop_assert_eq!(map.get_text_offsets(left), (Some(offset), Some(offset)));
            prop_assert_eq!(map.get_text_offsets(right), (Some(offset), Some(offset)));
            document_offset += fragment_utf16;
        }
    }

    /// Literal text, named escapes, and numeric references yield the same
    /// decoded text and mappings between UTF-8 bytes and UTF-16 source offsets.
    #[test]
    fn equivalent_entity_spellings_preserve_text_and_offsets(
        characters in proptest::collection::vec(
            proptest::sample::select(vec!['a', '&', '<', '>', '"', '\'', 'é', '字', '😀', '\u{0301}']),
            0..=12,
        ),
    ) {
        let expected: String = characters.into_iter().chain(['&', '😀']).collect();
        let mut literal = String::new();
        let mut numeric = String::new();
        for (index, character) in expected.chars().enumerate() {
            match character {
                '&' => literal.push_str("&amp;"),
                '<' => literal.push_str("&lt;"),
                '>' => literal.push_str("&gt;"),
                '"' => literal.push_str("&quot;"),
                '\'' => literal.push_str("&apos;"),
                _ => literal.push(character),
            }
            let code_point = u32::from(character);
            if index % 2 == 0 {
                write!(numeric, "&#{code_point};").unwrap();
            } else {
                write!(numeric, "&#x{code_point:X};").unwrap();
            }
        }

        let (literal_text, literal_map) = single_chapter(&format!("<p>{literal}</p>"));
        let (numeric_text, numeric_map) = single_chapter(&format!("<p>{numeric}</p>"));
        prop_assert_eq!(literal_text.as_str(), expected.as_str());
        prop_assert_eq!(numeric_text.as_str(), expected.as_str());

        for byte in 0..=expected.len() + 1 {
            let offset = TextOffset(byte as u64);
            let anchors = numeric_map.get_source_locations(offset);
            prop_assert!(
                anchors == literal_map.get_source_locations(offset),
                "plaintext byte {}", byte,
            );
            if expected.is_char_boundary(byte) {
                let utf16_offset = expected[..byte].encode_utf16().count();
                let loc = location_with_steps(&[2, 1], utf16_offset as u32, utf16_offset);
                prop_assert!(
                    anchors.0.as_ref() == Some(&loc) && anchors.1.as_ref() == Some(&loc),
                    "plaintext byte {}", byte,
                );
                prop_assert_eq!(numeric_map.get_text_offsets(loc), (Some(offset), Some(offset)));
            }
        }
        for offset in 0..=expected.encode_utf16().count() + 1 {
            let loc = location_with_steps(&[2, 1], offset as u32, offset);
            prop_assert_eq!(
                numeric_map.get_text_offsets(loc.clone()),
                literal_map.get_text_offsets(loc),
                "source UTF-16 offset {}", offset,
            );
        }
    }

    /// Hidden text and breaks leave plaintext unchanged. Hidden nodes still
    /// count toward the next visible node's ID, and their offsets map to the gap.
    #[test]
    fn skips_hidden_text_but_preserves_visible_node_coordinates(
        left in visible_fragment(),
        right in visible_fragment(),
        hidden in proptest::collection::vec(visible_fragment(), 1..=4),
    ) {
        let (baseline, _) = single_chapter(&format!("<p>{left}</p><p>{right}</p>"));
        let mut body = format!(r#"<p>{left}</p><div hidden="hidden">"#);
        for fragment in &hidden {
            write!(body, "<span>{fragment}</span><br/>").unwrap();
        }
        write!(body, "</div><p>{right}</p>").unwrap();

        let (plaintext, map) = single_chapter(&body);
        prop_assert_eq!(baseline.as_str(), format!("{left}\n\n{right}"));
        prop_assert_eq!(plaintext, baseline);

        let left_end = TextOffset(left.len() as u64);
        let right_start = TextOffset(left_end.0 + 2);
        let left_utf16 = left.encode_utf16().count();
        let hidden_utf16: usize = hidden
            .iter()
            .map(|fragment| fragment.encode_utf16().count())
            .sum();
        let left_node_end = location_with_steps(&[2, 1], left_utf16 as u32, left_utf16);
        let right_node_start = location_with_steps(
            &[6, 1],
            0,
            left_utf16 + hidden_utf16,
        );
        let (before, after) = map.get_source_locations(TextOffset(left_end.0 + 1));
        prop_assert!(before.as_ref() == Some(&left_node_end));
        prop_assert!(after.as_ref() == Some(&right_node_start));
        prop_assert_eq!(
            map.get_text_offsets(right_node_start),
            (Some(right_start), Some(right_start)),
        );

        let mut hidden_offset = left_utf16;
        for (index, fragment) in hidden.iter().enumerate() {
            let span_step = 4 * index as u32 + 2;
            let fragment_utf16 = fragment.encode_utf16().count();
            for offset in 0..=fragment_utf16 {
                let hidden_location = location_with_steps(
                    &[4, span_step, 1],
                    offset as u32,
                    hidden_offset + offset,
                );
                prop_assert_eq!(
                    map.get_text_offsets(hidden_location),
                    (Some(left_end), Some(right_start)),
                    "hidden node {}, UTF-16 offset {}", index, offset,
                );
            }
            hidden_offset += fragment_utf16;
        }
    }

    /// A whitespace run becomes one unmapped space in a paragraph and maps
    /// exactly in `<pre>`. The two source nodes bracket the generated break.
    #[test]
    fn normalizes_whitespace_without_losing_surrounding_anchors(
        left in visible_fragment(),
        right in visible_fragment(),
        whitespace in proptest::collection::vec(proptest::sample::select(vec![' ', '\t', '\n']), 2..=8),
    ) {
        let whitespace: String = whitespace.into_iter().collect();
        let paragraph = format!("{left} {right}");
        let preformatted = format!("{left}{whitespace}{right}");
        let body = format!("<p>{preformatted}</p><pre>{preformatted}</pre>");
        let (plaintext, map) = single_chapter(&body);
        prop_assert_eq!(plaintext, format!("{paragraph}\n\n{preformatted}"));

        let source_whitespace_start = left.encode_utf16().count();
        let preformatted_utf16 = preformatted.encode_utf16().count();
        let collapsed_start = TextOffset(left.len() as u64);
        let collapsed_end = TextOffset(collapsed_start.0 + 1);
        for offset in 1..whitespace.len() {
            let loc = location_with_steps(
                &[2, 1],
                (source_whitespace_start + offset) as u32,
                source_whitespace_start + offset,
            );
            prop_assert_eq!(
                map.get_text_offsets(loc),
                (Some(collapsed_start), Some(collapsed_end)),
                "collapsed whitespace offset {}", offset,
            );
        }

        let (before, after) = map.get_source_locations(TextOffset(paragraph.len() as u64 + 1));
        prop_assert!(
            before
                == Some(location_with_steps(
                    &[2, 1],
                    preformatted_utf16 as u32,
                    preformatted_utf16,
                ))
        );
        prop_assert!(
            after
                == Some(location_with_steps(
                    &[4, 1],
                    0,
                    preformatted_utf16,
                ))
        );

        let pre_whitespace_start = paragraph.len() + 2 + left.len();
        for offset in 0..=whitespace.len() {
            let byte = TextOffset((pre_whitespace_start + offset) as u64);
            let loc = location_with_steps(
                &[4, 1],
                (source_whitespace_start + offset) as u32,
                preformatted_utf16 + source_whitespace_start + offset,
            );
            let (before, after) = map.get_source_locations(byte);
            prop_assert!(
                before.as_ref() == Some(&loc) && after.as_ref() == Some(&loc),
                "preformatted whitespace offset {}", offset,
            );
            prop_assert_eq!(map.get_text_offsets(loc), (Some(byte), Some(byte)));
        }
    }
}

#[derive(Clone, Debug)]
enum TestNode {
    Text(String),
    Element {
        tag: &'static str,
        id: Option<&'static str>,
        children: Vec<TestNode>,
    },
    Hidden {
        children: Vec<TestNode>,
    },
    Comment(String),
    Pi(String),
}

fn visible_text() -> impl Strategy<Value = String> {
    let character = prop_oneof![
        3 => proptest::char::range('a', 'z'),
        2 => proptest::sample::select(vec!['é', '字', '😀', '\u{0301}']),
    ];
    proptest::collection::vec(character, 1..=4)
        .prop_map(|characters| characters.into_iter().collect())
}

fn alphanumeric_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::char::range('a', 'z'), 1..=4)
        .prop_map(|characters| characters.into_iter().collect())
}

fn test_node() -> BoxedStrategy<TestNode> {
    let leaf = prop_oneof![
        visible_text().prop_map(TestNode::Text),
        alphanumeric_text().prop_map(TestNode::Comment),
        alphanumeric_text().prop_map(TestNode::Pi),
    ];
    leaf.prop_recursive(3, 24, 3, |inner| {
        prop_oneof![
            (
                proptest::sample::select(vec!["span", "em", "strong"]),
                proptest::option::of(proptest::sample::select(vec!["id-a", "id-b", "id-c"])),
                proptest::collection::vec(inner.clone(), 1..=3),
            )
                .prop_map(|(tag, id, children)| TestNode::Element {
                    tag,
                    id,
                    children
                }),
            proptest::collection::vec(inner, 1..=3)
                .prop_map(|children| TestNode::Hidden { children }),
        ]
    })
    .boxed()
}

fn render_nodes(nodes: &[TestNode], output: &mut String) {
    for node in nodes {
        match node {
            TestNode::Text(text) => output.push_str(text),
            TestNode::Element { tag, id, children } => {
                write!(output, "<{tag}").unwrap();
                if let Some(id) = id {
                    write!(output, r#" id="{id}""#).unwrap();
                }
                output.push('>');
                render_nodes(children, output);
                write!(output, "</{tag}>").unwrap();
            }
            TestNode::Hidden { children } => {
                output.push_str(r#"<span hidden="hidden">"#);
                render_nodes(children, output);
                output.push_str("</span>");
            }
            TestNode::Comment(text) => write!(output, "<!--{text}-->").unwrap(),
            TestNode::Pi(text) => write!(output, "<?pi data{text}?>").unwrap(),
        }
    }
}

struct ExpectedDocument {
    plaintext: String,
    locations: Vec<EpubLocation>,
    text_nodes: Vec<ExpectedTextNode>,
}

struct ExpectedTextNode {
    text_start: usize,
    text_end: usize,
    start: EpubLocation,
    end: EpubLocation,
}

#[derive(Default)]
struct ExpectedBuilder {
    plaintext: String,
    locations: Vec<EpubLocation>,
    text_nodes: Vec<ExpectedTextNode>,
    source_utf16_offset: usize,
}

impl ExpectedBuilder {
    fn visit_children(&mut self, children: &[TestNode], content_steps: &[Step]) {
        let mut element_count = 0usize;
        let mut chunk_utf16_offset = 0usize;
        for child in children {
            match child {
                TestNode::Text(text) => {
                    let mut steps = content_steps.to_vec();
                    steps.push(
                        Step::new(u32::try_from(2 * element_count + 1).unwrap(), None).unwrap(),
                    );
                    let utf16_len = text.encode_utf16().count();
                    let start_utf16 = u32::try_from(chunk_utf16_offset).unwrap();
                    let end_utf16 = u32::try_from(chunk_utf16_offset + utf16_len).unwrap();
                    let start = EpubLocation {
                        source_utf16_offset: self.source_utf16_offset,
                        cfi: EpubCfi::Point(
                            CfiPath::new(
                                test_package_steps(),
                                steps.clone(),
                                Some(Offset::Character {
                                    utf16_offset: start_utf16,
                                    text_assertion: None,
                                }),
                            )
                            .unwrap(),
                        ),
                    };
                    let end = EpubLocation {
                        source_utf16_offset: self.source_utf16_offset + utf16_len,
                        cfi: EpubCfi::Point(
                            CfiPath::new(
                                test_package_steps(),
                                steps,
                                Some(Offset::Character {
                                    utf16_offset: end_utf16,
                                    text_assertion: None,
                                }),
                            )
                            .unwrap(),
                        ),
                    };
                    let text_start = self.plaintext.len();
                    self.plaintext.push_str(text);
                    let text_end = self.plaintext.len();
                    self.locations.push(start.clone());
                    self.locations.push(end.clone());
                    self.text_nodes.push(ExpectedTextNode {
                        text_start,
                        text_end,
                        start,
                        end,
                    });
                    self.source_utf16_offset += utf16_len;
                    chunk_utf16_offset += utf16_len;
                }
                TestNode::Element { id, children, .. } => {
                    let mut steps = content_steps.to_vec();
                    steps.push(
                        Step::new(
                            u32::try_from(2 * (element_count + 1)).unwrap(),
                            id.map(|id| {
                                super::super::cfi::IdAssertion::new(id.to_owned()).unwrap()
                            }),
                        )
                        .unwrap(),
                    );
                    element_count += 1;
                    chunk_utf16_offset = 0;
                    self.visit_children(children, &steps);
                }
                TestNode::Hidden { children } => {
                    element_count += 1;
                    chunk_utf16_offset = 0;
                    self.source_utf16_offset += text_utf16_len(children);
                }
                TestNode::Comment(_) | TestNode::Pi(_) => {}
            }
        }
    }
}

fn text_utf16_len(nodes: &[TestNode]) -> usize {
    nodes
        .iter()
        .map(|node| match node {
            TestNode::Text(text) => text.encode_utf16().count(),
            TestNode::Element { children, .. } | TestNode::Hidden { children } => {
                text_utf16_len(children)
            }
            TestNode::Comment(_) | TestNode::Pi(_) => 0,
        })
        .sum()
}

fn expected_document(nodes: &[TestNode]) -> ExpectedDocument {
    let mut builder = ExpectedBuilder::default();
    builder.visit_children(nodes, &[]);
    ExpectedDocument {
        plaintext: builder.plaintext,
        locations: builder.locations,
        text_nodes: builder.text_nodes,
    }
}

proptest! {
    #[test]
    fn generated_locations_follow_document_order(
        nodes in proptest::collection::vec(test_node(), 0..=6),
    ) {
        let mut body = String::new();
        render_nodes(&nodes, &mut body);
        let expected = expected_document(&nodes);
        let (plaintext, map) = single_chapter(&body);

        prop_assert_eq!(plaintext.as_str(), expected.plaintext.as_str());

        for text in &expected.text_nodes {
            let start_offset = TextOffset(text.text_start as u64);
            let end_offset = TextOffset(text.text_end as u64);
            prop_assert_eq!(
                map.get_text_offsets(text.start.clone()),
                (Some(start_offset), Some(start_offset)),
            );
            prop_assert_eq!(
                map.get_text_offsets(text.end.clone()),
                (Some(end_offset), Some(end_offset)),
            );
        }

        for pair in expected.locations.windows(2) {
            prop_assert!(
                pair[0] <= pair[1],
                "locations out of document order: {:?} > {:?}",
                pair[0],
                pair[1],
            );
        }
        let mut sorted = expected.locations.clone();
        sorted.sort();
        prop_assert_eq!(sorted, expected.locations);
    }
}
