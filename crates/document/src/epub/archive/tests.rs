use std::fmt::Write as _;
use std::io::{Cursor, Write};

use proptest::prelude::*;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::super::cfi::{IdAssertion, Step};

fn step(index: u32, id: Option<&str>) -> Step {
    Step::new(index, id.map(|id| IdAssertion::new(id.to_owned()).unwrap())).unwrap()
}
use crate::LanguageTag;

use super::{Archive, Entries, EpubError, SpineLookup, package_path, parse_xml, resolve_path};

const CONTAINER: &str = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
    <rootfiles><rootfile full-path="OPS/package/book.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;
const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#;

/// Builds an in-memory EPUB with the supplied metadata, manifest, and spine XML.
/// Writes resource entries in the given order.
pub(in crate::epub) fn book_with_metadata(
    metadata: &str,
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
            <metadata>{metadata}</metadata>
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

/// Builds an in-memory EPUB with the standard test metadata.
pub(in crate::epub) fn book(manifest: &str, spine: &str, entries: &[(&str, &[u8])]) -> Vec<u8> {
    book_with_metadata(
        "<dc:title> A &amp; B </dc:title><dc:creator>An Author</dc:creator>",
        manifest,
        spine,
        entries,
    )
}

pub(in crate::epub) fn spine_order_book() -> Vec<u8> {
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
    assert_eq!(metadata.language, None);

    let mut visits = Vec::new();
    archive
        .for_each_xhtml_body(|index, _, body| {
            visits.push((index, body.text().unwrap().to_owned()));
            Ok(())
        })
        .unwrap();
    assert_eq!(visits, [(0, "First".to_owned()), (2, "Notes".to_owned())]);
}

#[test]
fn builds_cfi_prefixes_for_package_and_xhtml_root_paths() {
    let bytes = book(
        r#"<item id="first" href="first.xhtml" media-type="application/xhtml+xml"/>
           <item id="second" href="second.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref id="first-ref" idref="first"/><itemref idref="second"/>"#,
        &[
            (
                "OPS/package/first.xhtml",
                b"<html><head><title>First</title></head><body id=\"body01\">First</body></html>",
            ),
            (
                "OPS/package/second.xhtml",
                b"<html><body>Second</body></html>",
            ),
        ],
    );
    let (mut archive, _) = Archive::open(&bytes).unwrap();
    let mut prefixes = Vec::new();
    archive
        .for_each_xhtml_body(|index, prefix, _body| {
            prefixes.push((
                index,
                prefix.package_steps().to_vec(),
                prefix.content_steps().to_vec(),
                prefix.offset().is_none(),
            ));
            Ok(())
        })
        .unwrap();

    assert_eq!(prefixes.len(), 2);
    assert_eq!(
        prefixes[0],
        (
            0,
            vec![step(6, None), step(2, Some("first-ref"))],
            vec![step(4, Some("body01"))],
            true,
        )
    );
    assert_eq!(
        prefixes[1],
        (
            1,
            vec![step(6, None), step(4, None)],
            vec![step(2, None)],
            true,
        )
    );
}

#[test]
fn reads_epub_language_metadata_when_valid() {
    let language = |metadata: &str| {
        let bytes = book_with_metadata(metadata, "", "", &[]);
        Archive::open(&bytes).unwrap().1.language
    };

    assert_eq!(
        language("<dc:language> FR-ca </dc:language>"),
        Some("fr-CA".parse().unwrap()),
    );
    assert_eq!(
        language("<dc:language>und</dc:language>"),
        Some(LanguageTag::und()),
    );
    assert_eq!(
        language("<dc:language>not a tag</dc:language><dc:language>es</dc:language>"),
        Some("es".parse().unwrap()),
    );
    assert_eq!(language(""), None);
    assert_eq!(language("<dc:language>   </dc:language>"), None);
    assert_eq!(language("<dc:language>not a tag</dc:language>"), None);
}

#[test]
fn uses_local_xhtml_fallbacks_and_decodes_utf16_xml() {
    let chapter = "<?xml version=\"1.0\" encoding=\"UTF-16\"?><html><body>café</body></html>";
    for (bom, little_endian) in [([0xff, 0xfe], true), ([0xfe, 0xff], false)] {
        let chapter_bytes = bom
            .into_iter()
            .chain(chapter.encode_utf16().flat_map(move |unit| {
                if little_endian {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                }
            }))
            .collect::<Vec<_>>();
        let bytes = book(
            r#"<item id="foreign" href="image.svg" media-type="image/svg+xml" fallback="text"/>
               <item id="text" href="text.xhtml" media-type="application/xhtml+xml"/>"#,
            r#"<itemref idref="foreign"/>"#,
            &[("OPS/package/text.xhtml", &chapter_bytes)],
        );
        let (mut archive, _) = Archive::open(&bytes).unwrap();
        let mut visits = 0;
        archive
            .for_each_xhtml_body(|index, _, body| {
                assert_eq!(index, 0);
                assert_eq!(body.text(), Some("café"));
                visits += 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(visits, 1);
    }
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
        archive.for_each_xhtml_body(|_, _, _| Ok(())),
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
            archive.for_each_xhtml_body(|_, _, _| Ok(())),
            Err(EpubError::Path(path)) if path == href
        ));
    }
}

#[test]
fn resolve_path_normalizes_and_rejects_unsafe_paths() {
    let base = "OPS/package/book.opf";
    assert_eq!(
        resolve_path(base, "dir/./chapter.xhtml").unwrap(),
        "OPS/package/dir/chapter.xhtml",
    );
    for href in [
        "",
        "/absolute.xhtml",
        "dir//chapter.xhtml",
        "dir/",
        "http:foo.xhtml",
        "a%2Fb.xhtml",
        "a%5Cb.xhtml",
        "a%00b.xhtml",
    ] {
        assert!(
            matches!(resolve_path(base, href), Err(EpubError::Path(path)) if path == href),
            "expected {href:?} to be rejected",
        );
    }
}

#[test]
fn package_path_selects_only_the_oebps_rootfile() {
    let container = r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
        <rootfiles>
            <rootfile full-path="DECOY.opf" media-type="text/plain"/>
            <rootfile full-path="OPS/package/book.opf" media-type="application/oebps-package+xml"/>
        </rootfiles>
    </container>"#;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file("META-INF/container.xml", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(container.as_bytes()).unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let mut entries = Entries {
        zip: zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap(),
        remaining: 1024 * 1024,
    };

    assert_eq!(package_path(&mut entries).unwrap(), "OPS/package/book.opf",);
}

#[test]
fn find_spine_matches_optional_id_assertions() {
    let bytes = book(
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref id="first-ref" idref="main"/>"#,
        &[("OPS/package/main.xhtml", b"<html><body>Text</body></html>")],
    );
    let (mut archive, _) = Archive::open(&bytes).unwrap();
    let mut matching = Vec::new();
    archive
        .for_each_xhtml_body(|_, prefix, _| {
            matching = prefix.package_steps().to_vec();
            Ok(())
        })
        .unwrap();

    let without_assertion = vec![matching[0].clone(), step(matching[1].index(), None)];
    let mismatch = vec![
        matching[0].clone(),
        step(matching[1].index(), Some("wrong-ref")),
    ];

    assert!(matches!(
        archive.find_spine(&without_assertion),
        SpineLookup::Found(0)
    ));
    assert!(matches!(
        archive.find_spine(&matching),
        SpineLookup::Found(0)
    ));
    assert!(matches!(
        archive.find_spine(&mismatch),
        SpineLookup::AssertionMismatch
    ));
}

#[test]
fn read_xml_enforces_entry_limits_and_remaining_budget() {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, contents) in [
        ("exact.xml", b"0123456789".as_slice()),
        ("over.xml", b"0123456789a".as_slice()),
        ("next.xml", b"x".as_slice()),
    ] {
        zip.start_file(path, SimpleFileOptions::default()).unwrap();
        zip.write_all(contents).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();

    let mut entries = Entries {
        zip: zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap(),
        remaining: 10,
    };
    assert_eq!(entries.read_xml("exact.xml").unwrap(), "0123456789");
    assert_eq!(entries.remaining, 0);
    assert!(matches!(
        entries.read_xml("next.xml"),
        Err(EpubError::Limit(path)) if path == "next.xml"
    ));

    let mut entries = Entries {
        zip: zip::ZipArchive::new(Cursor::new(bytes.as_slice())).unwrap(),
        remaining: 10,
    };
    assert!(matches!(
        entries.read_xml("over.xml"),
        Err(EpubError::Limit(path)) if path == "over.xml"
    ));
}

#[test]
fn accepts_large_package_within_archive_budget() {
    let padding = "x".repeat(1_200_000);
    let metadata = format!("<!--{padding}-->");
    let bytes = book_with_metadata(&metadata, "", "", &[]);
    let (_, metadata) = Archive::open(&bytes).unwrap();
    assert_eq!(metadata.title, None);
}

#[test]
fn parse_xml_accepts_legacy_doctypes_after_prolog_events() {
    for prefix in [
        r#"<?xml version="1.0"?>"#,
        "<!-- comment -->",
        "<?processing instruction?>",
        "\n  ",
    ] {
        let document = format!(
            r#"{prefix}<!DOCTYPE html SYSTEM "http://example.com/xhtml.dtd"><html><body>A &amp; B</body></html>"#
        );
        assert!(
            parse_xml("chapter.xhtml", &document).is_ok(),
            "expected prolog {prefix:?} before a legacy DOCTYPE to be accepted",
        );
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
        let result = archive.for_each_xhtml_body(|_, _, body| {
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

/// Generates a chapter count, a cover position between chapters, and independent
/// manifest and ZIP entry orders that both include the cover and nav document.
fn shuffled_archive_orders() -> impl Strategy<Value = (usize, usize, Vec<usize>, Vec<usize>)> {
    (2usize..=8).prop_flat_map(|chapter_count| {
        let indices = (0..chapter_count + 2).collect::<Vec<_>>();
        (
            Just(chapter_count),
            1..chapter_count,
            Just(indices.clone()).prop_shuffle(),
            Just(indices).prop_shuffle(),
        )
    })
}

/// Collects spine indices and body text in visit order. Each fixture body must
/// have a direct text node.
fn visit_bodies(bytes: &[u8]) -> Result<Vec<(usize, String)>, EpubError> {
    let (mut archive, _) = Archive::open(bytes)?;
    let mut visits = Vec::new();
    archive.for_each_xhtml_body(|index, _, body| {
        visits.push((index, body.text().unwrap().to_owned()));
        Ok(())
    })?;
    Ok(visits)
}

/// Builds SVG manifest items and their ZIP paths. Each target is the numbered
/// `link-{target}` item to use as that SVG's fallback.
fn fallback_resources(targets: impl IntoIterator<Item = usize>) -> (String, Vec<String>) {
    let mut manifest = String::new();
    let mut paths = Vec::new();
    for (index, target) in targets.into_iter().enumerate() {
        let href = format!("link-{index}.svg");
        write!(
            manifest,
            r#"<item id="link-{index}" href="{href}" media-type="image/svg+xml" fallback="link-{target}"/>"#,
        )
        .unwrap();
        paths.push(format!("OPS/package/{href}"));
    }
    (manifest, paths)
}

proptest! {
    /// Shuffling the manifest and ZIP entries leaves chapter visits in spine
    /// order. The skipped cover leaves an index gap, and the off-spine nav is omitted.
    #[test]
    fn chapter_visits_follow_the_spine_not_manifest_or_zip_order(
        (chapter_count, skipped_at, manifest_order, zip_order) in shuffled_archive_orders(),
    ) {
        let mut items = Vec::new();
        let mut resources = Vec::new();
        let mut spine = String::new();
        let mut expected = Vec::new();

        for chapter in 0..chapter_count {
            let id = format!("chapter-{chapter}");
            items.push(format!(
                r#"<item id="{id}" href="{id}.xhtml" media-type="application/xhtml+xml"/>"#,
            ));
            resources.push((
                format!("OPS/package/{id}.xhtml"),
                format!("<html><body>{id}</body></html>"),
            ));
            if chapter == skipped_at {
                spine.push_str(r#"<itemref idref="cover"/>"#);
            }
            write!(spine, r#"<itemref idref="{id}"/>"#).unwrap();
            expected.push((chapter + usize::from(chapter >= skipped_at), id));
        }

        items.push(r#"<item id="cover" href="cover.svg" media-type="image/svg+xml"/>"#.into());
        resources.push(("OPS/package/cover.svg".into(), "<svg/>".into()));
        items.push(
            r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#.into(),
        );
        resources.push((
            "OPS/package/nav.xhtml".into(),
            "<html><body>Contents</body></html>".into(),
        ));

        let manifest: String = manifest_order.iter().map(|&index| items[index].as_str()).collect();
        let entries = zip_order
            .iter()
            .map(|&index| {
                let (path, contents) = &resources[index];
                (path.as_str(), contents.as_bytes())
            })
            .collect::<Vec<_>>();
        let bytes = book(&manifest, &spine, &entries);
        prop_assert_eq!(visit_bodies(&bytes).unwrap(), expected);
    }

    /// A chain of SVG fallbacks ending in XHTML yields one visit at the
    /// originating item's spine index, even after skipped items.
    #[test]
    fn resolves_xhtml_fallback_at_the_original_spine_index(
        links in 1usize..=8,
        skipped in 0usize..=3,
    ) {
        let (mut manifest, mut svg_paths) = fallback_resources(1..=links);
        write!(
            manifest,
            r#"<item id="link-{links}" href="../text/fallback.xhtml" media-type="application/xhtml+xml"/>"#,
        ).unwrap();

        let mut spine = String::new();
        for index in 0..skipped {
            write!(
                manifest,
                r#"<item id="skip-{index}" href="skip-{index}.svg" media-type="image/svg+xml"/>"#,
            ).unwrap();
            write!(spine, r#"<itemref idref="skip-{index}"/>"#).unwrap();
            svg_paths.push(format!("OPS/package/skip-{index}.svg"));
        }
        spine.push_str(r#"<itemref idref="link-0"/>"#);

        let mut entries = svg_paths
            .iter()
            .map(|path| (path.as_str(), SVG))
            .collect::<Vec<_>>();
        let marker = format!("Fallback after {links} hops");
        let xhtml =
            format!(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>{marker}</body></html>"#);
        entries.push(("OPS/text/fallback.xhtml", xhtml.as_bytes()));

        let bytes = book(&manifest, &spine, &entries);
        prop_assert_eq!(visit_bodies(&bytes).unwrap(), [(skipped, marker)]);
    }

    /// Fallback cycles, including self-loops and cycles reached through other
    /// items, report a package structure error before any body is visited.
    #[test]
    fn rejects_cyclic_fallbacks_without_visiting_a_body(
        prefix_length in 0usize..=4,
        cycle_length in 1usize..=5,
    ) {
        let links = prefix_length + cycle_length;
        let (manifest, paths) = fallback_resources((1..links).chain([prefix_length]));
        let entries = paths
            .iter()
            .map(|path| (path.as_str(), SVG))
            .collect::<Vec<_>>();
        let bytes = book(&manifest, r#"<itemref idref="link-0"/>"#, &entries);
        let (mut archive, _) = Archive::open(&bytes).unwrap();
        let mut visits = 0;
        let result = archive.for_each_xhtml_body(|_, _, _| {
            visits += 1;
            Ok(())
        });

        prop_assert!(
            matches!(&result, Err(EpubError::Structure { path, problem })
                if path == "OPS/package/book.opf" && problem.contains("fallback chain")),
            "expected a fallback chain error, got {:?}", result,
        );
        prop_assert_eq!(visits, 0);
    }
}
