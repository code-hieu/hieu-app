use super::super::tests::location;
use super::{EpubDocument, ExtractedText, SourceMap, TextOffset, XHTML_NS};

fn single_chapter(body: &str) -> (String, SourceMap<EpubDocument>) {
    let xhtml = format!(r#"<body xmlns="{XHTML_NS}">{body}</body>"#);
    let document = roxmltree::Document::parse(&xhtml).unwrap();
    let mut extracted = ExtractedText::default();
    extracted.push_body(0, document.root_element()).unwrap();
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
