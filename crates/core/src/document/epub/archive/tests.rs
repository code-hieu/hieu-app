use std::io::{Cursor, Write};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::{Archive, EpubError};

const CONTAINER: &str = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
    <rootfiles><rootfile full-path="OPS/package/book.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

pub(in crate::document::epub) fn book(
    manifest: &str,
    spine: &str,
    entries: &[(&str, &[u8])],
) -> Vec<u8> {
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
    zip.finish().unwrap().into_inner()
}

pub(in crate::document::epub) fn spine_order_book() -> Vec<u8> {
    book(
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
    )
}

fn main_chapter(chapter: &[u8]) -> Vec<u8> {
    book(
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[("OPS/package/main.xhtml", chapter)],
    )
}

#[test]
fn reads_metadata_and_visits_only_xhtml_in_spine_order() {
    let bytes = spine_order_book();
    let (mut archive, metadata) = Archive::open(&bytes).unwrap();
    assert_eq!(metadata.title.as_deref(), Some("A & B"));
    assert_eq!(metadata.author.as_deref(), Some("An Author"));

    let mut visits = Vec::new();
    archive
        .for_each_xhtml_body(|index, body| {
            visits.push((index, body.text().unwrap().to_owned()));
            Ok(())
        })
        .unwrap();
    assert_eq!(visits, [(0, "First".to_owned()), (2, "Notes".to_owned())]);
}

#[test]
fn uses_local_xhtml_fallbacks_and_decodes_utf16_xml() {
    let chapter = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><html><body>café</body></html>";
    let chapter = [0xff, 0xfe]
        .into_iter()
        .chain(chapter.encode_utf16().flat_map(u16::to_le_bytes))
        .collect::<Vec<_>>();
    let bytes = book(
        r#"<item id="foreign" href="image.svg" media-type="image/svg+xml" fallback="text"/>
           <item id="text" href="text.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="foreign"/>"#,
        &[("OPS/package/text.xhtml", &chapter)],
    );
    let (mut archive, _) = Archive::open(&bytes).unwrap();
    let mut visits = 0;
    archive
        .for_each_xhtml_body(|index, body| {
            assert_eq!(index, 0);
            assert_eq!(body.text(), Some("café"));
            visits += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(visits, 1);
}

#[test]
fn reports_invalid_entries_and_rejects_nonlocal_resource_paths() {
    assert!(matches!(
        Archive::open(b"not a zip"),
        Err(EpubError::Archive(_))
    ));
    let bytes = main_chapter(b"<html><body><p>unclosed</body></html>");
    let (mut archive, _) = Archive::open(&bytes).unwrap();
    assert!(matches!(
        archive.for_each_xhtml_body(|_, _| Ok(())),
        Err(EpubError::Xml { path, .. }) if path == "OPS/package/main.xhtml"
    ));
    for href in [
        "https://example.com/chapter.xhtml",
        "../../../outside.xhtml",
    ] {
        let bytes = book(
            &format!(r#"<item id="main" href="{href}" media-type="application/xhtml+xml"/>"#),
            r#"<itemref idref="main"/>"#,
            &[],
        );
        let (mut archive, _) = Archive::open(&bytes).unwrap();
        assert!(matches!(
            archive.for_each_xhtml_body(|_, _| Ok(())),
            Err(EpubError::Path(path)) if path == href
        ));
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
        let bytes = main_chapter(chapter.as_bytes());
        let (mut archive, _) = Archive::open(&bytes).unwrap();
        let mut text = None;
        let result = archive.for_each_xhtml_body(|_, body| {
            text = body.text().map(str::to_owned);
            Ok(())
        });
        if allowed {
            result.unwrap();
            assert_eq!(text.as_deref(), Some("A & B"));
        } else {
            assert!(matches!(result, Err(EpubError::Structure { .. })));
        }
    }
}
