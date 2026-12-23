use std::str::FromStr;

use super::{
    CfiParseError, CfiPath, CfiRange, EpubCfi, IdAssertion, LocalPath, Offset, Step, TextAssertion,
};

fn step(index: u32, id: Option<&str>) -> Step {
    Step {
        index,
        id_assertion: id.map(|id| IdAssertion { id: id.to_owned() }),
    }
}

#[test]
fn formats_point_cfis() {
    let cfi = EpubCfi::Point(CfiPath {
        package_steps: vec![step(6, None), step(4, Some("chap01ref"))],
        content_steps: vec![
            step(4, Some("body01")),
            step(10, Some("para05")),
            step(2, None),
            step(1, None),
        ],
        offset: Some(Offset::Character {
            utf16_offset: 3,
            text_assertion: Some(TextAssertion {
                before: Some("yyy".to_owned()),
                after: None,
            }),
        }),
    });

    assert_eq!(
        cfi.to_string(),
        "epubcfi(/6/4[chap01ref]!/4[body01]/10[para05]/2/1:3[yyy])"
    );
}

#[test]
fn formats_range_cfis() {
    let cfi = EpubCfi::Range(CfiRange {
        parent: CfiPath {
            package_steps: vec![step(6, None), step(4, Some("chap01ref"))],
            content_steps: vec![step(4, Some("body01")), step(10, Some("para05"))],
            offset: None,
        },
        start: LocalPath {
            steps: vec![step(2, None), step(1, None)],
            offset: Some(Offset::Character {
                utf16_offset: 1,
                text_assertion: None,
            }),
        },
        end: LocalPath {
            steps: vec![step(3, None)],
            offset: Some(Offset::Character {
                utf16_offset: 4,
                text_assertion: None,
            }),
        },
    });

    assert_eq!(
        cfi.to_string(),
        "epubcfi(/6/4[chap01ref]!/4[body01]/10[para05],/2/1:1,/3:4)"
    );
}

#[test]
fn formats_text_assertion_forms_and_escapes() {
    let with_text = |before: Option<&str>, after: Option<&str>| {
        EpubCfi::Point(CfiPath {
            package_steps: vec![step(6, None)],
            content_steps: vec![step(1, None)],
            offset: Some(Offset::Character {
                utf16_offset: 0,
                text_assertion: Some(TextAssertion {
                    before: before.map(str::to_owned),
                    after: after.map(str::to_owned),
                }),
            }),
        })
        .to_string()
    };

    assert_eq!(
        with_text(Some("before"), Some("after")),
        "epubcfi(/6!/1:0[before,after])"
    );
    assert_eq!(with_text(Some("before"), None), "epubcfi(/6!/1:0[before])");
    assert_eq!(with_text(None, Some("after")), "epubcfi(/6!/1:0[,after])");
    assert_eq!(with_text(None, None), "epubcfi(/6!/1:0)");

    let cfi = EpubCfi::Point(CfiPath {
        package_steps: vec![step(6, Some("a^b[c](d),e;f=g"))],
        content_steps: vec![step(1, None)],
        offset: Some(Offset::Character {
            utf16_offset: 0,
            text_assertion: Some(TextAssertion {
                before: Some("x,y^z".to_owned()),
                after: Some("p[q];r=s".to_owned()),
            }),
        }),
    });
    assert_eq!(
        cfi.to_string(),
        "epubcfi(/6[a^^b^[c^]^(d^)^,e^;f^=g]!/1:0[x^,y^^z,p^[q^]^;r^=s])"
    );
}

#[test]
fn parses_and_round_trips_spec_examples() {
    let point = "epubcfi(/6/4[chap01ref]!/4[body01]/10[para05]/3:10)";
    let parsed = EpubCfi::parse(point).unwrap();
    assert_eq!(parsed.to_string(), point);
    assert_eq!(
        parsed,
        EpubCfi::Point(CfiPath {
            package_steps: vec![step(6, None), step(4, Some("chap01ref"))],
            content_steps: vec![
                step(4, Some("body01")),
                step(10, Some("para05")),
                step(3, None),
            ],
            offset: Some(Offset::Character {
                utf16_offset: 10,
                text_assertion: None,
            }),
        })
    );

    let range = "epubcfi(/6/4[chap01ref]!/4[body01]/10[para05],/2/1:1,/3:4)";
    let parsed = EpubCfi::parse(range).unwrap();
    assert_eq!(parsed.to_string(), range);
    assert_eq!(
        parsed,
        EpubCfi::Range(CfiRange {
            parent: CfiPath {
                package_steps: vec![step(6, None), step(4, Some("chap01ref"))],
                content_steps: vec![step(4, Some("body01")), step(10, Some("para05"))],
                offset: None,
            },
            start: LocalPath {
                steps: vec![step(2, None), step(1, None)],
                offset: Some(Offset::Character {
                    utf16_offset: 1,
                    text_assertion: None,
                }),
            },
            end: LocalPath {
                steps: vec![step(3, None)],
                offset: Some(Offset::Character {
                    utf16_offset: 4,
                    text_assertion: None,
                }),
            },
        })
    );

    let escaped = "epubcfi(/6/14[chap05ref]!/4[body01]/10/2/1:3[2^[1^]])";
    let parsed = EpubCfi::parse(escaped).unwrap();
    assert_eq!(
        parsed,
        EpubCfi::Point(CfiPath {
            package_steps: vec![step(6, None), step(14, Some("chap05ref"))],
            content_steps: vec![
                step(4, Some("body01")),
                step(10, None),
                step(2, None),
                step(1, None),
            ],
            offset: Some(Offset::Character {
                utf16_offset: 3,
                text_assertion: Some(TextAssertion {
                    before: Some("2[1]".to_owned()),
                    after: None,
                }),
            }),
        })
    );
    assert_eq!(parsed.to_string(), escaped);

    for (source, before, after) in [
        ("epubcfi(/6/4!/4/2/1:3[xx,y])", Some("xx"), Some("y")),
        ("epubcfi(/6/4!/4/2/1:3[,y])", None, Some("y")),
        ("epubcfi(/6/4!/4/2/1:3[xx])", Some("xx"), None),
    ] {
        let parsed = EpubCfi::from_str(source).unwrap();
        assert_eq!(
            parsed,
            EpubCfi::Point(CfiPath {
                package_steps: vec![step(6, None), step(4, None)],
                content_steps: vec![step(4, None), step(2, None), step(1, None)],
                offset: Some(Offset::Character {
                    utf16_offset: 3,
                    text_assertion: Some(TextAssertion {
                        before: before.map(str::to_owned),
                        after: after.map(str::to_owned),
                    }),
                }),
            })
        );
        assert_eq!(parsed.to_string(), source);
    }
}

#[test]
fn parses_escaped_assertions_and_ignores_parameters() {
    let escaped = "epubcfi(/6[a^^b^[c^]^(d^)^,e^;f^=g]!/1:0[x^,y^^z,p^[q^]^;r^=s])";
    let parsed = EpubCfi::parse(escaped).unwrap();
    assert_eq!(
        parsed,
        EpubCfi::Point(CfiPath {
            package_steps: vec![step(6, Some("a^b[c](d),e;f=g"))],
            content_steps: vec![step(1, None)],
            offset: Some(Offset::Character {
                utf16_offset: 0,
                text_assertion: Some(TextAssertion {
                    before: Some("x,y^z".to_owned()),
                    after: Some("p[q];r=s".to_owned()),
                }),
            }),
        })
    );
    assert_eq!(parsed.to_string(), escaped);

    let parameterized =
        EpubCfi::parse("epubcfi(/6[chap01ref;vnd.foo=1]!/4/2/1:7[yyy;foo=bar])").unwrap();
    assert_eq!(
        parameterized.to_string(),
        "epubcfi(/6[chap01ref]!/4/2/1:7[yyy])"
    );

    let side_biased = EpubCfi::parse("epubcfi(/6/4!/4/2/1:7[;s=b])").unwrap();
    assert_eq!(side_biased.to_string(), "epubcfi(/6/4!/4/2/1:7)");
}

#[test]
fn parses_empty_start_range_endpoint() {
    let source = "epubcfi(/6/4!/4/2,,/1:1)";
    let parsed = EpubCfi::parse(source).unwrap();
    assert_eq!(
        parsed,
        EpubCfi::Range(CfiRange {
            parent: CfiPath {
                package_steps: vec![step(6, None), step(4, None)],
                content_steps: vec![step(4, None), step(2, None)],
                offset: None,
            },
            start: LocalPath {
                steps: Vec::new(),
                offset: None,
            },
            end: LocalPath {
                steps: vec![step(1, None)],
                offset: Some(Offset::Character {
                    utf16_offset: 1,
                    text_assertion: None,
                }),
            },
        })
    );
    assert_eq!(parsed.to_string(), source);
}

#[test]
fn rejects_invalid_cfi_syntax() {
    for input in [
        "",
        "epubcfi()",
        "epubcfi(/6/4",
        "not-epubcfi(/6/4)",
        "epubcfi(/6/4)x",
        "epubcfi( /6/4)",
        "epubcfi(/6/04)",
        "epubcfi(/4294967296)",
        "epubcfi(/6//4)",
        "epubcfi(/6/4!/)",
        "epubcfi(!/4)",
        "epubcfi(/6[abc)",
        "epubcfi(/6[])",
        "epubcfi(/6[abc^q])",
        "epubcfi(/6[abc[d])",
        "epubcfi(/6[abc=def])",
        "epubcfi(/6[;foo])",
        "epubcfi(/6[;s=x])",
        "epubcfi(/6/4!)",
        "epubcfi(/6/4!/4/2/1:0:1)",
        "epubcfi(/6/4!/4/2/1:0/2)",
        "epubcfi(/6/4!/4/2/1:0,before,after,extra])",
        "epubcfi(/6/4!/4/2/1:0[before,after,extra])",
        "epubcfi(/6/4!/4/2/1:0[])",
        "epubcfi(/6/4,/2,/3,/4)",
        "epubcfi(/6/4,/2,)",
        "epubcfi(/6/4!/4/1:0,/2:0,/3:0)",
    ] {
        assert!(
            matches!(EpubCfi::parse(input), Err(CfiParseError::Invalid { .. })),
            "expected invalid syntax for {input:?}"
        );
    }
}

#[test]
fn reports_unsupported_cfi_features() {
    for (input, feature) in [
        ("epubcfi(/6/4!/4/2/1~1.5)", "temporal CFI offset"),
        ("epubcfi(/6/4!/4/2/1@50:50)", "spatial CFI offset"),
        ("epubcfi(/6/4!/4/2:0)", "character offset on element step"),
        ("epubcfi(/6/4!/4/2!/2:1)", "nested CFI indirection"),
        (
            "epubcfi(/6/4!/4/2,/1!/2:0,/3:0)",
            "indirection inside range endpoint",
        ),
        ("epubcfi(/6/4!/4/2,/1:0[;s=a],/3:0)", "side bias in range"),
    ] {
        assert!(
            matches!(
                EpubCfi::parse(input),
                Err(CfiParseError::Unsupported {
                    feature: actual,
                    ..
                }) if actual == feature
            ),
            "expected unsupported {feature:?} for {input:?}"
        );
    }
}
