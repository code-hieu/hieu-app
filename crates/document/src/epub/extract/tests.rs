use std::fmt::Write as _;

use proptest::prelude::*;

use super::super::cfi::CfiPath;
use super::super::tests::location;
use super::{EpubDocument, ExtractedText, SourceMap, TextOffset, XHTML_NS};

/// Wraps an XHTML fragment in a body and extracts it at spine index zero.
fn single_chapter(body: &str) -> (String, SourceMap<EpubDocument>) {
    let xhtml = format!(r#"<body xmlns="{XHTML_NS}">{body}</body>"#);
    let document = roxmltree::Document::parse(&xhtml).unwrap();
    let mut extracted = ExtractedText::default();
    let empty_prefix = CfiPath {
        package_steps: Vec::new(),
        content_steps: Vec::new(),
        offset: None,
    };
    extracted
        .push_body(0, &empty_prefix, document.root_element())
        .unwrap();
    extracted.finish()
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
    let (before, after) = map.get_source_locations(TextOffset(0));
    assert!(before == Some(location(0, 1, 0)));
    assert!(after == before);
}

#[test]
fn maps_decoded_unicode_and_brackets_collapsed_whitespace() {
    let (plaintext, map) = single_chapter("<p>un<em>broken</em>  café&#160;&amp;😀</p><p>next</p>");
    assert_eq!(plaintext, "unbroken café\u{a0}&😀\n\nnext");

    let (before, after) = map.get_source_locations(TextOffset(2));
    assert!(before == Some(location(0, 0, 2)));
    assert!(after == Some(location(0, 1, 0)));
    assert_eq!(
        map.get_text_offsets(location(0, 2, 1)),
        (Some(TextOffset(8)), Some(TextOffset(9)))
    );
    assert_eq!(
        map.get_text_offsets(location(0, 2, 7)),
        (Some(TextOffset(16)), Some(TextOffset(16)))
    );
    assert_eq!(
        map.get_text_offsets(location(0, 2, 9)),
        (Some(TextOffset(17)), Some(TextOffset(21)))
    );
    let (before, after) = map.get_source_locations(TextOffset(22));
    assert!(before == Some(location(0, 2, 10)));
    assert!(after == Some(location(0, 3, 0)));
}

#[test]
fn preserves_a_literal_space_at_an_inline_boundary() {
    let (plaintext, map) = single_chapter("<p><em>A </em>B</p>");
    assert_eq!(plaintext, "A B");

    assert_eq!(
        map.get_text_offsets(location(0, 0, 1)),
        (Some(TextOffset(1)), Some(TextOffset(1)))
    );
    let (before, after) = map.get_source_locations(TextOffset(2));
    assert!(before == Some(location(0, 0, 2)));
    assert!(after == Some(location(0, 1, 0)));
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

        let mut byte = 0;
        for (node, (fragment, _)) in fragments.iter().take(fragments.len() - 1).enumerate() {
            byte += fragment.len();
            let offset = TextOffset(byte as u64);
            let left = location(0, node, fragment.encode_utf16().count());
            let right = location(0, node + 1, 0);
            let (before, after) = map.get_source_locations(offset);
            prop_assert!(before.as_ref() == Some(&left), "preceding node at join {}", node);
            prop_assert!(after.as_ref() == Some(&right), "following node at join {}", node);
            prop_assert_eq!(map.get_text_offsets(left), (Some(offset), Some(offset)));
            prop_assert_eq!(map.get_text_offsets(right), (Some(offset), Some(offset)));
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
                let loc = location(0, 0, expected[..byte].encode_utf16().count());
                prop_assert!(
                    anchors.0.as_ref() == Some(&loc) && anchors.1.as_ref() == Some(&loc),
                    "plaintext byte {}", byte,
                );
                prop_assert_eq!(numeric_map.get_text_offsets(loc), (Some(offset), Some(offset)));
            }
        }
        for offset in 0..=expected.encode_utf16().count() + 1 {
            let loc = location(0, 0, offset);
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
        let left_node_end = location(0, 0, left.encode_utf16().count());
        let right_node_start = location(0, hidden.len() + 1, 0);
        let (before, after) = map.get_source_locations(TextOffset(left_end.0 + 1));
        prop_assert!(before == Some(left_node_end));
        prop_assert!(after.as_ref() == Some(&right_node_start));
        prop_assert_eq!(
            map.get_text_offsets(right_node_start),
            (Some(right_start), Some(right_start)),
        );

        for (index, fragment) in hidden.iter().enumerate() {
            let node = index + 1;
            for offset in 0..=fragment.encode_utf16().count() {
                prop_assert_eq!(
                    map.get_text_offsets(location(0, node, offset)),
                    (Some(left_end), Some(right_start)),
                    "hidden node {}, UTF-16 offset {}", node, offset,
                );
            }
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
        let collapsed_start = TextOffset(left.len() as u64);
        let collapsed_end = TextOffset(collapsed_start.0 + 1);
        for offset in 1..whitespace.len() {
            let loc = location(0, 0, source_whitespace_start + offset);
            prop_assert_eq!(
                map.get_text_offsets(loc),
                (Some(collapsed_start), Some(collapsed_end)),
                "collapsed whitespace offset {}", offset,
            );
        }

        let (before, after) = map.get_source_locations(TextOffset(paragraph.len() as u64 + 1));
        prop_assert!(before == Some(location(0, 0, preformatted.encode_utf16().count())));
        prop_assert!(after == Some(location(0, 1, 0)));

        let pre_whitespace_start = paragraph.len() + 2 + left.len();
        for offset in 0..=whitespace.len() {
            let byte = TextOffset((pre_whitespace_start + offset) as u64);
            let loc = location(0, 1, source_whitespace_start + offset);
            let (before, after) = map.get_source_locations(byte);
            prop_assert!(
                before.as_ref() == Some(&loc) && after.as_ref() == Some(&loc),
                "preformatted whitespace offset {}", offset,
            );
            prop_assert_eq!(map.get_text_offsets(loc), (Some(byte), Some(byte)));
        }
    }
}
