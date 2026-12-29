use super::super::archive::tests::book;
use super::super::cfi::{
    CfiPath, CfiRange, EpubCfi, IdAssertion, LocalPath, Offset, Step, TextAssertion,
};
use super::{CfiResolveError, EpubDocument, EpubResolver, ResolvedEpubCfi};
use crate::{Document, PieceId, TextOffset};
use std::collections::HashSet;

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
fn rejects_mismatched_after_text_assertions() {
    let document = single_body(r#"<p id="p">alpha</p>"#);
    let wrong_after = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1:2[al,zz])").unwrap();
    assert!(matches!(
        document.resolve_cfi(&wrong_after),
        Err(CfiResolveError::TextAssertionMismatch)
    ));
}

#[test]
fn skips_non_rendered_elements_and_foreign_namespaces() {
    for body in [
        "<p>before<script>ignored</script>after</p>",
        "<p>before<style>ignored</style>after</p>",
        r#"<p>before<foreign xmlns="urn:example">ignored</foreign>after</p>"#,
    ] {
        let document = single_body(body);
        let extracted = document.extract().unwrap();
        let piece = extracted.piece(PieceId::new(0)).unwrap();
        assert_eq!(piece.text(), "beforeafter", "body: {body}");

        let skipped = EpubCfi::parse("epubcfi(/6/2!/2/2/2)").unwrap();
        assert!(
            matches!(
                document.resolve_cfi(&skipped),
                Err(CfiResolveError::NotAddressable)
            ),
            "body: {body}",
        );
    }
}

#[test]
fn void_elements_do_not_index_children() {
    for tag in ["br", "hr"] {
        let body = format!("<p>a<{tag}>b</{tag}>c</p>");
        let document = single_body(&body);
        let child = EpubCfi::parse("epubcfi(/6/2!/2/2/2/1:0)").unwrap();
        assert!(
            matches!(
                document.resolve_cfi(&child),
                Err(CfiResolveError::ContentNotFound)
            ),
            "tag: {tag}",
        );
    }
}

#[test]
fn text_assertions_preserve_collapsed_whitespace() {
    let document = single_body("<p>alpha beta</p>");
    let wrong = EpubCfi::parse("epubcfi(/6/2!/2/2/1:5[alpha,beta])").unwrap();
    assert!(matches!(
        document.resolve_cfi(&wrong),
        Err(CfiResolveError::TextAssertionMismatch)
    ));

    let right = EpubCfi::parse("epubcfi(/6/2!/2/2/1:5[alpha, beta])").unwrap();
    assert!(document.resolve_cfi(&right).is_ok());
}

#[test]
fn reports_missing_unaddressable_and_invalid_paths() {
    let document = single_body(r#"<p><span hidden="hidden">hidden</span>visible</p>"#);
    let missing = EpubCfi::parse("epubcfi(/6/2!/2/2/8/1:0)").unwrap();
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

#[derive(Clone, Debug)]
enum DocNode {
    Text(String),
    Element {
        tag: &'static str,
        id: Option<&'static str>,
        children: Vec<DocNode>,
    },
    Hidden(Vec<DocNode>),
    Comment(String),
    Pi(String),
}

fn doc_text() -> impl Strategy<Value = String> {
    let character = prop_oneof![
        3 => proptest::char::range('a', 'z'),
        2 => proptest::sample::select(vec!['é', '字', '😀', '\u{0301}']),
    ];
    proptest::collection::vec(character, 0..=4)
        .prop_map(|characters| characters.into_iter().collect())
}

fn doc_name() -> impl Strategy<Value = String> {
    proptest::collection::vec(proptest::char::range('a', 'z'), 1..=4)
        .prop_map(|characters| characters.into_iter().collect())
}

fn doc_node() -> BoxedStrategy<DocNode> {
    let leaf = prop_oneof![
        doc_text().prop_map(DocNode::Text),
        doc_name().prop_map(DocNode::Comment),
        doc_name().prop_map(DocNode::Pi),
    ];
    leaf.prop_recursive(3, 24, 3, |inner| {
        prop_oneof![
            (
                proptest::sample::select(vec!["span", "em", "strong"]),
                proptest::option::of(proptest::sample::select(vec!["id-a", "id-b", "id-c"])),
                proptest::collection::vec(inner.clone(), 0..=3),
            )
                .prop_map(|(tag, id, children)| DocNode::Element { tag, id, children }),
            proptest::collection::vec(inner, 0..=3).prop_map(DocNode::Hidden),
        ]
    })
    .boxed()
}

fn render_nodes(nodes: &[DocNode], output: &mut String) {
    use std::fmt::Write as _;

    for node in nodes {
        match node {
            DocNode::Text(text) => output.push_str(text),
            DocNode::Element { tag, id, children } => {
                write!(output, "<{tag}").unwrap();
                if let Some(id) = id {
                    write!(output, r#" id="{id}""#).unwrap();
                }
                output.push('>');
                render_nodes(children, output);
                write!(output, "</{tag}>").unwrap();
            }
            DocNode::Hidden(children) => {
                output.push_str(r#"<span hidden="hidden">"#);
                render_nodes(children, output);
                output.push_str("</span>");
            }
            DocNode::Comment(text) => write!(output, "<!--{text}-->").unwrap(),
            DocNode::Pi(text) => write!(output, "<?pi data{text}?>").unwrap(),
        }
    }
}

fn document_from_body(body: &str) -> EpubDocument {
    let xhtml = format!("<html><body>{body}</body></html>");
    EpubDocument::new(book(
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[("OPS/package/main.xhtml", xhtml.as_bytes())],
    ))
}

proptest! {
    #[test]
    fn generated_locations_round_trip_to_the_same_location(
        first in doc_text(),
        nodes in proptest::collection::vec(doc_node(), 0..=5),
    ) {
        let mut body = first;
        render_nodes(&nodes, &mut body);
        let document = document_from_body(&body);
        let extracted = document.extract().unwrap();
        let piece = extracted.piece(PieceId::new(0)).unwrap();
        let map = piece.source_map();
        let text = piece.text();
        let mut resolver = document.resolver().unwrap();

        for byte in text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([text.len()])
        {
            let (before, after) = map.get_source_locations(TextOffset(byte as u64));
            for location in [before, after].into_iter().flatten() {
                let cfi = EpubCfi::parse(&location.cfi.to_string()).unwrap();
                let resolved = resolver.resolve(&cfi).unwrap();
                prop_assert_eq!(resolved, ResolvedEpubCfi::Point(Box::new(location)));
            }
        }
    }
}

proptest! {
    #[test]
    fn canonical_resolved_cfis_are_idempotent(
        first in doc_text(),
        nodes in proptest::collection::vec(doc_node(), 0..=5),
    ) {
        let mut body = first;
        render_nodes(&nodes, &mut body);
        let document = document_from_body(&body);
        let extracted = document.extract().unwrap();
        let piece = extracted.piece(PieceId::new(0)).unwrap();
        let map = piece.source_map();
        let text = piece.text();
        let mut resolver = document.resolver().unwrap();

        for byte in text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([text.len()])
        {
            let (before, after) = map.get_source_locations(TextOffset(byte as u64));
            for location in [before, after].into_iter().flatten() {
                let generated = EpubCfi::parse(&location.cfi.to_string()).unwrap();
                let ResolvedEpubCfi::Point(resolved) = resolver.resolve(&generated).unwrap()
                else {
                    panic!("expected a point");
                };
                let canonical = EpubCfi::parse(&resolved.cfi.to_string()).unwrap();
                let resolved_again = resolver.resolve(&canonical).unwrap();
                prop_assert_eq!(
                    resolved_again,
                    ResolvedEpubCfi::Point(resolved)
                );
            }
        }
    }
}

proptest! {
    #[test]
    fn id_assertions_do_not_change_resolution_but_wrong_ones_fail(
        first in doc_text(),
        nodes in proptest::collection::vec(doc_node(), 0..=5),
    ) {
        let mut body = first;
        render_nodes(&nodes, &mut body);
        let document = document_from_body(&body);
        let extracted = document.extract().unwrap();
        let piece = extracted.piece(PieceId::new(0)).unwrap();
        let map = piece.source_map();
        let text = piece.text();
        let mut resolver = document.resolver().unwrap();

        for byte in text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([text.len()])
        {
            let (before, after) = map.get_source_locations(TextOffset(byte as u64));
            for location in [before, after].into_iter().flatten() {
                let generated = EpubCfi::parse(&location.cfi.to_string()).unwrap();
                let EpubCfi::Point(path) = generated.clone() else {
                    panic!("expected a point");
                };
                let without_ids = CfiPath::new(
                    path.package_steps()
                        .iter()
                        .map(|step| Step::new(step.index(), None).unwrap())
                        .collect(),
                    path.content_steps()
                        .iter()
                        .map(|step| Step::new(step.index(), None).unwrap())
                        .collect(),
                    path.offset().cloned(),
                )
                .unwrap();
                prop_assert_eq!(
                    resolver.resolve(&EpubCfi::Point(without_ids)).unwrap(),
                    ResolvedEpubCfi::Point(Box::new(location.clone()))
                );

                let mut content_steps = path.content_steps().to_vec();
                content_steps[0] = Step::new(
                    content_steps[0].index(),
                    Some(IdAssertion::new("missing-id".to_owned()).unwrap()),
                )
                .unwrap();
                let wrong_id = CfiPath::new(
                    path.package_steps().to_vec(),
                    content_steps,
                    path.offset().cloned(),
                )
                .unwrap();
                prop_assert!(matches!(
                    resolver.resolve(&EpubCfi::Point(wrong_id)),
                    Err(CfiResolveError::IdAssertionMismatch)
                ));

                let Some(Offset::Character { utf16_offset, .. }) = path.offset() else {
                    continue;
                };
                let wrong_text = CfiPath::new(
                    path.package_steps().to_vec(),
                    path.content_steps().to_vec(),
                    Some(Offset::Character {
                        utf16_offset: *utf16_offset,
                        text_assertion: Some(
                            TextAssertion::new(
                                Some("\u{10ffff}not-in-document".to_owned()),
                                None,
                            )
                            .unwrap(),
                        ),
                    }),
                )
                .unwrap();
                prop_assert!(matches!(
                    resolver.resolve(&EpubCfi::Point(wrong_text)),
                    Err(CfiResolveError::TextAssertionMismatch)
                ));
            }
        }
    }

    #[test]
    fn correct_text_assertions_do_not_change_resolution(
        before in doc_name(),
        between in doc_name(),
        after in doc_name(),
    ) {
        let body = format!("<p>{before}<em>{between}</em>{after}</p>");
        let document = document_from_body(&body);
        let mut resolver = document.resolver().unwrap();
        let plain = EpubCfi::parse("epubcfi(/6/2!/2/2/3:0)").unwrap();
        let asserted = EpubCfi::parse(&format!(
            "epubcfi(/6/2!/2/2/3:0[{before}{between},{after}])"
        ))
        .unwrap();
        prop_assert_eq!(resolver.resolve(&plain).unwrap(), resolver.resolve(&asserted).unwrap());
    }
}

proptest! {
    #[test]
    fn every_text_chunk_offset_is_valid_and_ordered(
        first in doc_text(),
        nodes in proptest::collection::vec(doc_node(), 0..=5),
    ) {
        let mut body = first;
        render_nodes(&nodes, &mut body);
        let document = document_from_body(&body);
        let extracted = document.extract().unwrap();
        let piece = extracted.piece(PieceId::new(0)).unwrap();
        let map = piece.source_map();
        let text = piece.text();
        let mut resolver = document.resolver().unwrap();
        let mut seen_chunks = HashSet::new();

        for byte in text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([text.len()])
        {
            let (before, after) = map.get_source_locations(TextOffset(byte as u64));
            for location in [before, after].into_iter().flatten() {
                let EpubCfi::Point(path) = EpubCfi::parse(&location.cfi.to_string()).unwrap()
                else {
                    panic!("expected a point");
                };
                let path = CfiPath::new(
                    path.package_steps().to_vec(),
                    path.content_steps().to_vec(),
                    None,
                )
                .unwrap();
                if !seen_chunks.insert(EpubCfi::Point(path.clone()).to_string()) {
                    continue;
                }

                let mut base_offset = None;
                for utf16_offset in 0u32..=10_000 {
                    let point = CfiPath::new(
                        path.package_steps().to_vec(),
                        path.content_steps().to_vec(),
                        Some(Offset::Character {
                            utf16_offset,
                            text_assertion: None,
                        }),
                    )
                    .unwrap();
                    match resolver.resolve(&EpubCfi::Point(point)) {
                        Ok(ResolvedEpubCfi::Point(resolved)) => {
                            let base = *base_offset.get_or_insert(resolved.source_utf16_offset);
                            prop_assert_eq!(
                                resolved.source_utf16_offset,
                                base + utf16_offset as usize
                            );
                        }
                        Ok(ResolvedEpubCfi::Range(_)) => {
                            prop_assert!(false, "point resolved as a range");
                            break;
                        }
                        Err(CfiResolveError::OffsetOutOfBounds { offset, length }) => {
                            prop_assert_eq!(offset, utf16_offset);
                            prop_assert_eq!(length + 1, utf16_offset as usize);
                            break;
                        }
                        Err(error) => {
                            prop_assert!(false, "unexpected resolution error: {error}");
                            break;
                        }
                    }
                }
            }
        }
    }
}

fn range_between(start: &CfiPath, end: &CfiPath) -> CfiRange {
    assert_eq!(start.package_steps(), end.package_steps());
    let common = start
        .content_steps()
        .iter()
        .zip(end.content_steps())
        .take_while(|(left, right)| left == right)
        .count();
    let parent = CfiPath::new(
        start.package_steps().to_vec(),
        start.content_steps()[..common].to_vec(),
        None,
    )
    .unwrap();
    let start = LocalPath::new(
        start.content_steps()[common..].to_vec(),
        start.offset().cloned(),
    )
    .unwrap();
    let end = LocalPath::new(
        end.content_steps()[common..].to_vec(),
        end.offset().cloned(),
    )
    .unwrap();
    CfiRange::new(parent, start, end).unwrap()
}

proptest! {
    #[test]
    fn ranges_match_point_resolution_and_reject_empty_or_reversed(
        first in doc_text(),
        nodes in proptest::collection::vec(doc_node(), 0..=5),
    ) {
        let mut body = first;
        render_nodes(&nodes, &mut body);
        let document = document_from_body(&body);
        let extracted = document.extract().unwrap();
        let piece = extracted.piece(PieceId::new(0)).unwrap();
        let map = piece.source_map();
        let text = piece.text();
        let mut points = Vec::new();
        for byte in text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([text.len()])
        {
            let (before, after) = map.get_source_locations(TextOffset(byte as u64));
            for location in [before, after].into_iter().flatten() {
                if !points.contains(&location) {
                    points.push(location);
                }
            }
        }
        points.sort();
        if points.len() < 2 {
            return Ok(());
        }
        let start = points.first().unwrap();
        let end = points.last().unwrap();
        let EpubCfi::Point(start_path) = EpubCfi::parse(&start.cfi.to_string()).unwrap() else {
            panic!("expected a point");
        };
        let EpubCfi::Point(end_path) = EpubCfi::parse(&end.cfi.to_string()).unwrap() else {
            panic!("expected a point");
        };
        let mut resolver = document.resolver().unwrap();
        let start_location = resolver.resolve(&EpubCfi::Point(start_path.clone())).unwrap();
        let end_location = resolver.resolve(&EpubCfi::Point(end_path.clone())).unwrap();

        let range = range_between(&start_path, &end_path);
        let resolved = resolver.resolve(&EpubCfi::Range(range)).unwrap();
        let ResolvedEpubCfi::Range(resolved) = resolved else {
            panic!("expected a range");
        };
        prop_assert_eq!(&resolved.start, match &start_location {
            ResolvedEpubCfi::Point(point) => point.as_ref(),
            _ => panic!("expected a point"),
        });
        prop_assert_eq!(&resolved.end, match &end_location {
            ResolvedEpubCfi::Point(point) => point.as_ref(),
            _ => panic!("expected a point"),
        });

        let equal = range_between(&start_path, &start_path);
        prop_assert!(matches!(
            resolver.resolve(&EpubCfi::Range(equal)),
            Err(CfiResolveError::InvalidRange)
        ));
        let reversed = range_between(&end_path, &start_path);
        prop_assert!(matches!(
            resolver.resolve(&EpubCfi::Range(reversed)),
            Err(CfiResolveError::InvalidRange)
        ));
    }
}

proptest! {
    #[test]
    fn resolver_reuse_is_independent_of_query_order(
        first in doc_text(),
        nodes in proptest::collection::vec(doc_node(), 0..=5),
        indices in proptest::collection::vec(any::<usize>(), 0..=24),
    ) {
        let mut body = first;
        render_nodes(&nodes, &mut body);
        let document = document_from_body(&body);
        let extracted = document.extract().unwrap();
        let piece = extracted.piece(PieceId::new(0)).unwrap();
        let map = piece.source_map();
        let text = piece.text();
        let mut anchors: Vec<(EpubCfi, ResolvedEpubCfi)> = Vec::new();
        for byte in text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain([text.len()])
        {
            let (before, after) = map.get_source_locations(TextOffset(byte as u64));
            for location in [before, after].into_iter().flatten() {
                let result = ResolvedEpubCfi::Point(Box::new(location.clone()));
                if anchors.iter().any(|(_, existing)| existing == &result) {
                    continue;
                }
                let cfi = EpubCfi::parse(&location.cfi.to_string()).unwrap();
                anchors.push((cfi, result));
            }
        }
        if anchors.is_empty() {
            return Ok(());
        }

        let mut resolver = document.resolver().unwrap();
        for round in 0..2 {
            for &index in &indices {
                let (cfi, expected) = &anchors[index % anchors.len()];
                prop_assert_eq!(resolver.resolve(cfi).unwrap(), expected.clone());
            }
            if round == 0 {
                for (cfi, expected) in anchors.iter().rev() {
                    prop_assert_eq!(resolver.resolve(cfi).unwrap(), expected.clone());
                }
            }
        }

        let fresh = document.resolve_cfi(&anchors[0].0).unwrap();
        prop_assert_eq!(fresh, anchors[0].1.clone());
    }
}

proptest! {
    #[test]
    fn arbitrary_documents_and_cfis_never_panic(
        first in doc_text(),
        nodes in proptest::collection::vec(doc_node(), 0..=5),
        input in any::<String>(),
    ) {
        let mut body = first;
        render_nodes(&nodes, &mut body);
        let document = document_from_body(&body);
        let mut resolver = document.resolver().unwrap();
        let Ok(cfi) = EpubCfi::parse(&input) else {
            return Ok(());
        };
        if let Ok(result) = resolver.resolve(&cfi) {
            match (&cfi, result) {
                (EpubCfi::Point(_), ResolvedEpubCfi::Point(_)) => {}
                (EpubCfi::Range(_), ResolvedEpubCfi::Range(range)) => {
                    prop_assert!(range.start < range.end);
                    prop_assert!(
                        EpubDocument::source_distance(&range.start, &range.end).is_some()
                    );
                }
                _ => prop_assert!(false, "resolution variant did not match the input CFI"),
            }
        }
    }
}

#[test]
fn cfi_anchor_cache_preloads_and_resolves_lazily() {
    let document = single_body(r#"<p id="p">alpha</p>"#);
    let first = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1:1)").unwrap();
    let second = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1:3)").unwrap();
    let invalid = EpubCfi::parse("epubcfi(/6/2!/2/2[wrong]/1:1)").unwrap();
    let expected_first = document.resolve_cfi(&first).unwrap();
    let expected_second = document.resolve_cfi(&second).unwrap();
    let mut cache = document.cfi_cache().unwrap();

    cache
        .preload([first.clone(), invalid.clone(), first.clone()])
        .unwrap();

    assert_eq!(cache.get(&first).unwrap(), &expected_first);
    let error = cache.get(&invalid).unwrap_err();
    assert!(matches!(
        error.as_ref(),
        CfiResolveError::IdAssertionMismatch
    ));
    assert_eq!(cache.get(&second).unwrap(), &expected_second);
    assert_eq!(cache.get(&first).unwrap(), &expected_first);
    assert_eq!(cache.get(&second).unwrap(), &expected_second);
    assert_eq!(cache.get(&first).unwrap(), &expected_first);
    assert!(matches!(
        cache.get(&invalid).unwrap_err().as_ref(),
        CfiResolveError::IdAssertionMismatch
    ));
}

#[test]
fn cfi_anchor_cache_preloads_and_caches_ranges() {
    let document = single_body(r#"<p id="p">alpha</p>"#);
    let valid = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1,:1,:4)").unwrap();
    let reversed = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1,:4,:1)").unwrap();
    let empty = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1,:2,:2)").unwrap();
    let expected = document.resolve_cfi(&valid).unwrap();
    let mut cache = document.cfi_cache().unwrap();

    cache
        .preload([
            valid.clone(),
            reversed.clone(),
            empty.clone(),
            valid.clone(),
        ])
        .unwrap();

    assert_eq!(cache.get(&valid).unwrap(), &expected);
    assert!(matches!(
        cache.get(&reversed).unwrap_err().as_ref(),
        CfiResolveError::InvalidRange
    ));
    assert!(matches!(
        cache.get(&empty).unwrap_err().as_ref(),
        CfiResolveError::InvalidRange
    ));
}

#[test]
fn cfi_anchor_cache_distinguishes_repeated_spine_occurrences() {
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
    let expected_first = document.resolve_cfi(&first).unwrap();
    let expected_second = document.resolve_cfi(&second).unwrap();
    let mut cache = document.cfi_cache().unwrap();

    cache.preload([first.clone(), second.clone()]).unwrap();

    assert_eq!(cache.get(&first).unwrap(), &expected_first);
    assert_eq!(cache.get(&second).unwrap(), &expected_second);
    assert_eq!(cache.get(&first).unwrap(), &expected_first);
    assert_ne!(expected_first, expected_second);
    let (ResolvedEpubCfi::Point(first), ResolvedEpubCfi::Point(second)) =
        (&expected_first, &expected_second)
    else {
        panic!("expected points");
    };
    assert_eq!(first.cfi.to_string(), "epubcfi(/6/2!/2/2/1:0)");
    assert_eq!(second.cfi.to_string(), "epubcfi(/6/4!/2/2/1:0)");
}

#[test]
fn cfi_anchor_cache_reuses_resource_load_failures() {
    let document = EpubDocument::new(book(
        r#"<item id="main" href="main.xhtml" media-type="application/xhtml+xml"/>"#,
        r#"<itemref idref="main"/>"#,
        &[(
            "OPS/package/main.xhtml",
            b"<html><body><p>unclosed</body></html>",
        )],
    ));
    let anchor = EpubCfi::parse("epubcfi(/6/2!/2/2/1:0)").unwrap();
    let mut cache = document.cfi_cache().unwrap();

    cache.preload([anchor.clone()]).unwrap();
    let first = cache.get(&anchor).unwrap_err();
    let second = cache.get(&anchor).unwrap_err();

    assert!(matches!(first.as_ref(), CfiResolveError::Epub(_)));
    assert!(std::sync::Arc::ptr_eq(&first, &second));
}

#[test]
fn cached_point_and_range_results_match_direct_resolution() {
    let document = single_body(r#"<p id="p">alpha</p>"#);
    let first = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1:1)").unwrap();
    let lazy = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1:4)").unwrap();
    let range = EpubCfi::parse("epubcfi(/6/2!/2/2[p]/1,:1,:4)").unwrap();
    let expected_first = document.resolve_cfi(&first).unwrap();
    let expected_lazy = document.resolve_cfi(&lazy).unwrap();
    let expected_range = document.resolve_cfi(&range).unwrap();
    let mut cache = document.cfi_cache().unwrap();

    cache.preload([range.clone(), first.clone()]).unwrap();

    assert_eq!(cache.get(&first).unwrap(), &expected_first);
    assert_eq!(cache.get(&lazy).unwrap(), &expected_lazy);
    assert_eq!(cache.get(&range).unwrap(), &expected_range);
    assert_eq!(cache.get(&lazy).unwrap(), &expected_lazy);
    assert_eq!(cache.get(&first).unwrap(), &expected_first);
    assert_eq!(cache.get(&range).unwrap(), &expected_range);
}
