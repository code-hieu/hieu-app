use super::super::archive::tests::book;
use super::super::cfi::EpubCfi;
use super::{CfiResolveError, EpubDocument, EpubRange, EpubResolver, ResolvedEpubCfi};
use crate::{Document, PieceId, TextOffset};
use proptest::prelude::*;

fn single_body(body: &str) -> EpubDocument {
    let xhtml = format!("<html><body>{body}</body></html>");
    EpubDocument::new(book(
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[("OPS/package/main.xhtml", xhtml.as_bytes())],
    ))
}

#[test]
fn generated_cfi_points_round_trip_to_extracted_locations() {
    let document =
        single_body(r#"<p>alpha<em>beta</em><span hidden="hidden">hidden</span>gamma</p>"#);
    let extracted = document.extract().unwrap();
    let map = extracted
        .piece(crate::PieceId::new(0))
        .unwrap()
        .source_map();
    let text = extracted.piece(crate::PieceId::new(0)).unwrap().text();
    let mut resolver = document.resolver().unwrap();
    let mut checked = 0;

    for byte in text
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([text.len()])
    {
        let (before, after) = map.get_source_locations(TextOffset(byte as u64));
        for location in [before, after].into_iter().flatten() {
            let cfi = EpubCfi::parse(&location.cfi.to_string()).unwrap();
            let resolved = resolver.resolve(&cfi).unwrap();
            assert_eq!(resolved, ResolvedEpubCfi::Point(Box::new(location)));
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn resolves_offsets_and_validates_assertions() {
    let document = single_body(r#"<p id="p">alpha</p>"#);
    let cfi = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1:2)").unwrap();
    let resolved = document.resolve_cfi(&cfi).unwrap();
    let ResolvedEpubCfi::Point(location) = resolved else {
        panic!("expected a point");
    };
    assert_eq!(location.cfi.to_string(), "epubcfi(/6/2!/2/2[p]/1:2)");

    let wrong_id = EpubCfi::parse("epubcfi(/6/2!/2/2[wrong]/1:2)").unwrap();
    assert!(matches!(
        document.resolve_cfi(&wrong_id),
        Err(CfiResolveError::IdAssertionMismatch)
    ));

    let wrong_offset = EpubCfi::parse("epubcfi(/6/2!/2/2/1:6)").unwrap();
    assert!(matches!(
        document.resolve_cfi(&wrong_offset),
        Err(CfiResolveError::OffsetOutOfBounds {
            offset: 6,
            length: 5
        })
    ));

    let wrong_text = EpubCfi::parse("epubcfi(/6/2!/2/2/1:2[zz])").unwrap();
    assert!(matches!(
        document.resolve_cfi(&wrong_text),
        Err(CfiResolveError::TextAssertionMismatch)
    ));

    let right_text = EpubCfi::parse("epubcfi(/6/2!/2/2/1:2[al,ph])").unwrap();
    assert!(document.resolve_cfi(&right_text).is_ok());
}

#[test]
fn resolves_ranges_and_rejects_invalid_ones() {
    let document = single_body(r#"<p id="p">alpha</p>"#);
    let range = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1,:1,:4)").unwrap();
    let resolved = document.resolve_cfi(&range).unwrap();
    let ResolvedEpubCfi::Range(range) = resolved else {
        panic!("expected a range");
    };
    assert!(range.start < range.end);
    assert_eq!(range.start.cfi.to_string(), "epubcfi(/6/2!/2/2[p]/1:1)");
    assert_eq!(range.end.cfi.to_string(), "epubcfi(/6/2!/2/2[p]/1:4)");

    let reversed = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1,:4,:1)").unwrap();
    assert!(matches!(
        document.resolve_cfi(&reversed),
        Err(CfiResolveError::InvalidRange)
    ));

    let empty = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1,:1,:1)").unwrap();
    assert!(matches!(
        document.resolve_cfi(&empty),
        Err(CfiResolveError::InvalidRange)
    ));
}

#[test]
fn reuses_parsed_content_for_multiple_queries() {
    let bytes = book(
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[(
            "OPS/package/main.xhtml",
            b"<html><body><p>one</p><p>two</p></body></html>",
        )],
    );
    let mut resolver = EpubResolver::new(&bytes).unwrap();
    let first = EpubCfi::parse("epubcfi(/6/2!/2/2/1:0)").unwrap();
    let second = EpubCfi::parse("epubcfi(/6/2!/2/4/1:3)").unwrap();
    let first = resolver.resolve(&first).unwrap();
    let second = resolver.resolve(&second).unwrap();
    assert_ne!(first, second);
}

#[test]
fn resolves_points_after_comments_pi_and_hidden_text() {
    let document = single_body(
        r#"<p>alpha<!--x-->beta<?pi data?>gamma<span hidden="hidden">hidden</span>delta</p>"#,
    );
    let extracted = document.extract().unwrap();
    let piece = extracted.piece(PieceId::new(0)).unwrap();
    assert_eq!(piece.text(), "alphabetagammadelta");
    let map = piece.source_map();
    let mut resolver = document.resolver().unwrap();
    for byte in piece
        .text()
        .char_indices()
        .map(|(offset, _)| offset)
        .chain([piece.text().len()])
    {
        let (before, after) = map.get_source_locations(TextOffset(byte as u64));
        for location in [before, after].into_iter().flatten() {
            let cfi = EpubCfi::parse(&location.cfi.to_string()).unwrap();
            assert_eq!(
                resolver.resolve(&cfi).unwrap(),
                ResolvedEpubCfi::Point(Box::new(location))
            );
        }
    }
}

#[test]
fn resolves_text_assertions_across_element_boundaries() {
    let document = single_body("<p>alpha <em> beta</em> gamma</p>");
    let assertion = "epubcfi(/6/2!/2/2/2/1:2[alpha b,eta gamma])";
    let cfi = EpubCfi::parse(assertion).unwrap();
    assert!(document.resolve_cfi(&cfi).is_ok());

    let mismatch = EpubCfi::parse("epubcfi(/6/2!/2/2/2/1:2[wrong])").unwrap();
    assert!(matches!(
        document.resolve_cfi(&mismatch),
        Err(CfiResolveError::TextAssertionMismatch)
    ));
}

#[test]
fn reports_missing_unaddressable_and_invalid_paths() {
    let document = single_body(r#"<p><span hidden="hidden">hidden</span>visible</p>"#);
    let missing = EpubCfi::parse("epubcfi(/6/2!/2/2/9/1:0)").unwrap();
    assert!(matches!(
        document.resolve_cfi(&missing),
        Err(CfiResolveError::ContentNotFound)
    ));

    let hidden = EpubCfi::parse("epubcfi(/6/2!/2/2/2/1:0)").unwrap();
    assert!(matches!(
        document.resolve_cfi(&hidden),
        Err(CfiResolveError::NotAddressable)
    ));

    let package = EpubCfi::parse("epubcfi(/6/4!/2/2/1:0)").unwrap();
    assert!(matches!(
        document.resolve_cfi(&package),
        Err(CfiResolveError::PackageNotFound)
    ));

    assert!(EpubCfi::parse("epubcfi(/6/2!/2/2:0)").is_err());
}

#[test]
fn resolves_each_spine_occurrence_in_its_own_piece() {
    let bytes = book(
        r#"<item id="text" href="text.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="text"/><itemref idref="text"/>"#,
        &[(
            "OPS/package/text.xhtml",
            b"<html><body><p>same</p></body></html>",
        )],
    );
    let document = EpubDocument::new(bytes);
    let first = EpubCfi::parse("epubcfi(/6/2!/2/2/1:0)").unwrap();
    let second = EpubCfi::parse("epubcfi(/6/4!/2/2/1:0)").unwrap();
    let ResolvedEpubCfi::Point(first) = document.resolve_cfi(&first).unwrap() else {
        panic!("expected point");
    };
    let ResolvedEpubCfi::Point(second) = document.resolve_cfi(&second).unwrap() else {
        panic!("expected point");
    };
    assert_eq!(first.cfi.to_string(), "epubcfi(/6/2!/2/2/1:0)");
    assert_eq!(second.cfi.to_string(), "epubcfi(/6/4!/2/2/1:0)");
    assert_eq!(EpubDocument::source_distance(&first, &second), None);
}

proptest! {
    #[test]
    fn arbitrary_parsed_cfis_never_panic(input in any::<String>()) {
        let document = single_body("<p>alpha <em>beta</em> gamma</p>");
        let mut resolver = document.resolver().unwrap();
        if let Ok(cfi) = EpubCfi::parse(&input) {
            let _ = resolver.resolve(&cfi);
        }
    }
}
