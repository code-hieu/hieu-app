use super::archive::tests::{book, spine_order_book};
use super::{Document, EpubDocument, EpubLocation, TextNodeId, TextOffset};

pub(in crate::document) fn location(
    spine_index: usize,
    node: usize,
    utf16_offset: usize,
) -> EpubLocation {
    EpubLocation {
        spine_index,
        text_node_id: TextNodeId(node),
        utf16_offset,
    }
}

fn single_chapter(body: &str) -> EpubDocument {
    let chapter =
        format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>{body}</body></html>"#);
    EpubDocument::new(book(
        r#"<item id="main" href="../text/main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[("OPS/text/main.xhtml", chapter.as_bytes())],
    ))
}

#[test]
fn separates_chapters_and_maps_their_original_spine_indices() {
    let extracted = EpubDocument::new(spine_order_book()).extract().unwrap();

    assert_eq!(extracted.plaintext, "First\n\nNotes");
    assert!(extracted.word_boundaries.is_empty());
    assert!(extracted.sentence_boundaries.is_empty());
    let (before, after) = extracted.source_map.get_source_locations(TextOffset(6));
    assert!(before == Some(location(0, 0, 5)));
    assert!(after == Some(location(2, 0, 0)));
}

#[test]
fn flattens_html_structure_without_adding_spaces_inside_words() {
    let extracted = single_chapter(concat!(
        "<script>not visible</script><h1>Title</h1>",
        "<p>un<em>broken</em>  and <span>   linked</span> ",
        "<span hidden=\"hidden\">hidden</span><a href=\"elsewhere.xhtml\">text</a>",
        "<br/><br/>line<!-- ignored --><img alt=\"not text\"/> ",
        "<ruby>字<rp>(</rp><rt>ji</rt><rp>)</rp></ruby></p><div/>",
        "<ul><li><p>One</p></li><li><p>Two</p></li></ul>",
        "<table><tr><th><p>Col 1</p></th><th>Col 2</th></tr><tr><td>A</td><td>B</td></tr></table>",
        "<pre>  a\r\n b\t </pre> \n",
    ))
    .extract()
    .unwrap();

    assert_eq!(
        extracted.plaintext,
        "Title\n\nunbroken and linked text\n\nline 字\n\nOne\nTwo\n\nCol 1\tCol 2\nA\tB\n\n  a\n b\t "
    );
    let (before, after) = extracted.source_map.get_source_locations(TextOffset(0));
    assert!(before == Some(location(0, 1, 0)));
    assert!(after == before);
}

#[test]
fn maps_decoded_unicode_and_brackets_collapsed_whitespace() {
    let extracted = single_chapter("<p>un<em>broken</em>  café&#160;&amp;😀</p><p>next</p>")
        .extract()
        .unwrap();
    assert_eq!(extracted.plaintext, "unbroken café\u{a0}&😀\n\nnext");
    let map = extracted.source_map;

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
    let extracted = single_chapter("<p><em>A </em>B</p>").extract().unwrap();
    assert_eq!(extracted.plaintext, "A B");
    let map = extracted.source_map;

    assert_eq!(
        map.get_text_offsets(location(0, 0, 1)),
        (Some(TextOffset(1)), Some(TextOffset(1)))
    );
    let (before, after) = map.get_source_locations(TextOffset(2));
    assert!(before == Some(location(0, 0, 2)));
    assert!(after == Some(location(0, 1, 0)));
}
