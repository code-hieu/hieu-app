use std::io::{Cursor, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{Document, EpubDocument, EpubError, EpubLocation, TextNodeId, TextOffset};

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

const CONTAINER: &str = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
    <rootfiles><rootfile full-path="OPS/package/book.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

fn book(manifest: &str, spine: &str, entries: &[(&str, &[u8])]) -> EpubDocument {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(CONTAINER.as_bytes()).unwrap();
    zip.start_file("OPS/package/book.opf", deflated).unwrap();
    write!(
        zip,
        r#"<package xmlns="http://www.idpf.org/2007/opf" xmlns:dc="http://purl.org/dc/elements/1.1/">
            <metadata><dc:title> A &amp; B </dc:title><dc:creator>An Author</dc:creator></metadata>
            <manifest>{manifest}</manifest><spine>{spine}</spine>
        </package>"#
    )
    .unwrap();
    for &(path, bytes) in entries {
        zip.start_file(path, deflated).unwrap();
        zip.write_all(bytes).unwrap();
    }
    EpubDocument::new(zip.finish().unwrap().into_inner())
}

fn single_chapter(body: &str) -> EpubDocument {
    let chapter =
        format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>{body}</body></html>"#);
    book(
        r#"<item id="main" href="../text/main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[("OPS/text/main.xhtml", chapter.as_bytes())],
    )
}

#[test]
fn follows_spine_order_including_nonlinear_items_but_not_off_spine_navigation() {
    let epub = book(
        r#"<item id="first" href="../text/part%20one.xhtml" media-type="application/xhtml+xml"/>
           <item id="cover" href="cover.svg" media-type="image/svg+xml"/>
           <item id="notes" href="notes.xhtml" media-type="application/xhtml+xml"/>
           <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#,
        r#"<itemref idref="first"/><itemref idref="cover"/><itemref idref="notes" linear="no"/>"#,
        &[
            (
                "OPS/package/nav.xhtml",
                b"<html><body>Contents</body></html>",
            ),
            (
                "OPS/package/notes.xhtml",
                b"<html><body>Notes</body></html>",
            ),
            (
                "OPS/text/part one.xhtml",
                b"<html><body>First</body></html>",
            ),
            ("OPS/package/cover.svg", b"<svg/>"),
        ],
    );
    let extracted = epub.extract().unwrap();

    assert_eq!(extracted.plaintext, "First\n\nNotes");
    assert_eq!(extracted.metadata.title.as_deref(), Some("A & B"));
    assert_eq!(extracted.metadata.author.as_deref(), Some("An Author"));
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

#[test]
fn uses_local_xhtml_fallbacks_and_decodes_utf16_xml() {
    let chapter = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><html><body>café</body></html>";
    let chapter = [0xff, 0xfe]
        .into_iter()
        .chain(chapter.encode_utf16().flat_map(u16::to_le_bytes))
        .collect::<Vec<_>>();
    let epub = book(
        r#"<item id="foreign" href="image.svg" media-type="image/svg+xml" fallback="text"/>
           <item id="text" href="text.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="foreign"/>"#,
        &[("OPS/package/text.xhtml", &chapter)],
    );
    assert_eq!(epub.extract().unwrap().plaintext, "café");
}

#[test]
fn reports_invalid_entries_and_rejects_nonlocal_resource_paths() {
    assert!(matches!(
        EpubDocument::new(b"not a zip".as_slice()).extract(),
        Err(EpubError::Archive(_))
    ));
    assert!(matches!(
        single_chapter("<p>unclosed").extract(),
        Err(EpubError::Xml { path, .. }) if path == "OPS/text/main.xhtml"
    ));
    for href in [
        "https://example.com/chapter.xhtml",
        "../../../outside.xhtml",
    ] {
        let epub = book(
            &format!(r#"<item id="main" href="{href}" media-type="application/xhtml+xml"/>"#),
            r#"<itemref idref="main"/>"#,
            &[],
        );
        assert!(matches!(epub.extract(), Err(EpubError::Path(path)) if path == href));
    }
}

#[test]
fn accepts_legacy_doctypes_without_loading_or_expanding_dtd_entities() {
    for (doctype, allowed) in [
        (
            r#"<!DOCTYPE html SYSTEM "http://example.com/xhtml.dtd">"#,
            true,
        ),
        (r#"<!DOCTYPE html [<!ENTITY example "value">]>"#, false),
    ] {
        let chapter = format!("{doctype}<html><body>A &amp; B</body></html>");
        let epub = book(
            r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<itemref idref="main"/>"#,
            &[("OPS/package/main.xhtml", chapter.as_bytes())],
        );
        if allowed {
            assert_eq!(epub.extract().unwrap().plaintext, "A & B");
        } else {
            assert!(matches!(epub.extract(), Err(EpubError::Structure { .. })));
        }
    }
}
