use std::str::FromStr;

use proptest::prelude::*;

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
fn rejects_character_offset_without_content_path() {
    assert!(matches!(
        EpubCfi::parse("epubcfi(/6/1:0)"),
        Err(CfiParseError::Invalid {
            reason: "character offset without content path",
            ..
        })
    ));
}

#[test]
fn accepts_parameterized_empty_step_assertions() {
    let parsed = EpubCfi::parse("epubcfi(/6[;vnd.foo=1]/4!/2)").unwrap();
    assert_eq!(parsed.to_string(), "epubcfi(/6/4!/2)");

    assert!(matches!(
        EpubCfi::parse("epubcfi(/6[;s=a]/4)"),
        Err(CfiParseError::Invalid {
            reason: "side bias requires a character offset",
            ..
        })
    ));
}

#[test]
fn rejects_unescaped_parentheses_in_assertions() {
    for input in ["epubcfi(/6[abc(d])", "epubcfi(/6[abc)d])"] {
        assert!(
            matches!(
                EpubCfi::parse(input),
                Err(CfiParseError::Invalid {
                    reason: "unescaped parenthesis in assertion",
                    ..
                })
            ),
            "expected unescaped parenthesis error for {input:?}"
        );
    }
}

#[test]
fn reports_empty_step_assertion_error() {
    assert!(matches!(
        EpubCfi::parse("epubcfi(/6[])"),
        Err(CfiParseError::Invalid {
            reason: "empty step assertion",
            ..
        })
    ));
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

fn assertion_char() -> impl Strategy<Value = char> {
    prop_oneof![
        4 => proptest::sample::select(vec!['a', 'Z', '0', ' ', '-', '.']),
        2 => proptest::sample::select(vec!['^', '[', ']', '(', ')', ',', ';', '=']),
        2 => proptest::sample::select(vec!['é', '字', '😀', '\u{0301}', '\t', '\n']),
        1 => any::<char>(),
    ]
}

fn assertion_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(assertion_char(), 1..=8)
        .prop_map(|characters| characters.into_iter().collect())
}

fn optional_id_assertion() -> impl Strategy<Value = Option<IdAssertion>> {
    proptest::option::of(assertion_text().prop_map(|id| IdAssertion { id }))
}

fn test_step_strategy() -> impl Strategy<Value = Step> {
    (1u32..=500, optional_id_assertion()).prop_map(|(index, id_assertion)| Step {
        index: 2 * index,
        id_assertion,
    })
}

fn odd_step_strategy() -> impl Strategy<Value = Step> {
    (0u32..=500).prop_map(|index| Step {
        index: 2 * index + 1,
        id_assertion: None,
    })
}

fn text_assertion_option() -> impl Strategy<Value = Option<TextAssertion>> {
    prop_oneof![
        Just(None),
        (
            proptest::option::of(assertion_text()),
            proptest::option::of(assertion_text()),
        )
            .prop_filter(
                "text assertion must have a nonempty side",
                |(before, after)| before.is_some() || after.is_some(),
            )
            .prop_map(|(before, after)| Some(TextAssertion { before, after })),
    ]
}

fn character_offset() -> impl Strategy<Value = Offset> {
    (any::<u32>(), text_assertion_option()).prop_map(|(utf16_offset, text_assertion)| {
        Offset::Character {
            utf16_offset,
            text_assertion,
        }
    })
}

fn content_path() -> impl Strategy<Value = (Vec<Step>, Option<Offset>)> {
    prop_oneof![
        proptest::collection::vec(test_step_strategy(), 0..=4).prop_map(|steps| (steps, None)),
        (
            proptest::collection::vec(test_step_strategy(), 0..=3),
            odd_step_strategy(),
            character_offset(),
        )
            .prop_map(|(mut steps, last, offset)| {
                steps.push(last);
                (steps, Some(offset))
            }),
    ]
}

fn point_cfi() -> impl Strategy<Value = EpubCfi> {
    (
        proptest::collection::vec(test_step_strategy(), 1..=3),
        content_path(),
    )
        .prop_map(|(package_steps, (content_steps, offset))| {
            EpubCfi::Point(CfiPath {
                package_steps,
                content_steps,
                offset,
            })
        })
}

fn local_path_with_steps() -> impl Strategy<Value = LocalPath> {
    prop_oneof![
        proptest::collection::vec(test_step_strategy(), 1..=3).prop_map(|steps| LocalPath {
            steps,
            offset: None,
        }),
        (
            proptest::collection::vec(test_step_strategy(), 0..=2),
            odd_step_strategy(),
            character_offset(),
        )
            .prop_map(|(mut steps, last, offset)| {
                steps.push(last);
                LocalPath {
                    steps,
                    offset: Some(offset),
                }
            }),
    ]
}

fn range_cfi() -> impl Strategy<Value = EpubCfi> {
    (
        proptest::collection::vec(test_step_strategy(), 1..=3),
        proptest::collection::vec(test_step_strategy(), 1..=3),
        proptest::option::of(local_path_with_steps()),
        local_path_with_steps(),
    )
        .prop_map(|(package_steps, content_steps, start, end)| {
            EpubCfi::Range(CfiRange {
                parent: CfiPath {
                    package_steps,
                    content_steps,
                    offset: None,
                },
                start: start.unwrap_or(LocalPath {
                    steps: Vec::new(),
                    offset: None,
                }),
                end,
            })
        })
}

fn generated_cfi() -> impl Strategy<Value = EpubCfi> {
    prop_oneof![point_cfi(), range_cfi()]
}

fn nonempty_text() -> impl Strategy<Value = String> {
    proptest::collection::vec(any::<char>(), 1..=4)
        .prop_map(|characters| characters.into_iter().collect())
}

fn is_invalid_parse(result: Result<EpubCfi, CfiParseError>) -> bool {
    matches!(result, Err(CfiParseError::Invalid { .. }))
}

fn unsupported_feature(result: Result<EpubCfi, CfiParseError>) -> Option<&'static str> {
    match result {
        Err(CfiParseError::Unsupported { feature, .. }) => Some(feature),
        _ => None,
    }
}

proptest! {
    #[test]
    fn generated_cfi_round_trips(cfi in generated_cfi()) {
        let text = cfi.to_string();
        prop_assert_eq!(EpubCfi::parse(&text), Ok(cfi.clone()));
        prop_assert_eq!(EpubCfi::parse(&text).unwrap().to_string(), text);
    }

    #[test]
    fn assertion_escaping_round_trips(
        id in assertion_text(),
        before in proptest::option::of(assertion_text()),
        after in proptest::option::of(assertion_text()),
    ) {
        prop_assume!(before.is_some() || after.is_some());
        let cfi = EpubCfi::Point(CfiPath {
            package_steps: vec![Step {
                index: 6,
                id_assertion: Some(IdAssertion { id }),
            }],
            content_steps: vec![Step {
                index: 1,
                id_assertion: None,
            }],
            offset: Some(Offset::Character {
                utf16_offset: 0,
                text_assertion: Some(TextAssertion { before, after }),
            }),
        });
        let text = cfi.to_string();
        prop_assert_eq!(EpubCfi::parse(&text), Ok(cfi));
        prop_assert_eq!(EpubCfi::parse(&text).unwrap().to_string(), text);
    }

    #[test]
    fn arbitrary_input_parsing_is_safe_and_canonical(
        body in any::<String>(),
        wrapped in any::<bool>(),
    ) {
        let input = if wrapped {
            format!("epubcfi({body}")
        } else {
            body
        };
        match EpubCfi::parse(&input) {
            Ok(cfi) => {
                let text = cfi.to_string();
                prop_assert!(text.starts_with("epubcfi("));
                prop_assert!(text.ends_with(')'));
                let parsed = EpubCfi::parse(&text).unwrap();
                let reparsed_text = parsed.to_string();
                prop_assert_eq!(parsed, cfi);
                prop_assert_eq!(reparsed_text, text);
            }
            Err(error) => {
                let position = match error {
                    CfiParseError::Invalid { position, .. }
                    | CfiParseError::Unsupported { position, .. } => position,
                };
                prop_assert!(position <= input.len());
            }
        }
    }

    #[test]
    fn strict_boundaries_reject_extra_text(
        cfi in generated_cfi(),
        suffix in nonempty_text(),
    ) {
        let text = cfi.to_string();
        let trailing = format!("{}{}", text, suffix);
        let prefixed = format!("x{}", text);
        prop_assert!(is_invalid_parse(EpubCfi::parse(&trailing)));
        prop_assert!(is_invalid_parse(EpubCfi::parse(&prefixed)));
    }

    #[test]
    fn unsupported_rendered_forms_are_rejected(
        number in any::<u32>(),
        even_step in (1u32..=100).prop_map(|index| 2 * index),
        odd_step in (0u32..=100).prop_map(|index| 2 * index + 1),
        bias in proptest::sample::select(vec!['a', 'b']),
    ) {
        for (input, feature) in [
            (format!("epubcfi(/6/4!/4/2/1~{number})"), "temporal CFI offset"),
            (format!("epubcfi(/6/4!/4/2@{number}:50)"), "spatial CFI offset"),
            (
                format!("epubcfi(/6/4!/4/{even_step}:{number})"),
                "character offset on element step",
            ),
            (
                "epubcfi(/6/4!/4/2!/2:1)".to_owned(),
                "nested CFI indirection",
            ),
            (
                "epubcfi(/6/4!/4/2,/1!/2:0,/3:0)".to_owned(),
                "indirection inside range endpoint",
            ),
            (
                format!("epubcfi(/6/4!/4/2,/1:0[;s={bias}],/{odd_step}:0)"),
                "side bias in range",
            ),
        ] {
            prop_assert_eq!(
                unsupported_feature(EpubCfi::parse(&input)),
                Some(feature),
                "expected unsupported feature for {:?}",
                input
            );
        }
    }
}

#[test]
fn assertion_parameter_errors_report_the_offending_source_position() {
    for (input, needle, reason) in [
        ("epubcfi(/6/4!/4[para;s=x])", "x", "invalid side bias"),
        (
            "epubcfi(/6/4!/4[para;missing])",
            "missing",
            "assertion parameter without '='",
        ),
        (
            "epubcfi(/6/4!/4[para;=a])",
            "=a",
            "empty assertion parameter name",
        ),
        ("epubcfi(/6/4!/4[para;ok=1;s=z])", "z", "invalid side bias"),
    ] {
        assert_eq!(
            EpubCfi::parse(input),
            Err(CfiParseError::Invalid {
                position: input.find(needle).unwrap(),
                reason,
            }),
            "input: {input}"
        );
    }
}

#[test]
fn rejects_zero_step_indices() {
    for input in [
        "epubcfi(/0/2)",
        "epubcfi(/6/0!/2/1:0)",
        "epubcfi(/6/2!/0/1:0)",
        "epubcfi(/6/2!/2/2,/0:0,/1:1)",
    ] {
        let position = input.find("/0").unwrap() + 1;
        assert_eq!(
            EpubCfi::parse(input),
            Err(CfiParseError::Invalid {
                position,
                reason: "CFI step index must be positive",
            }),
            "input: {input}"
        );
    }
}

#[test]
fn rejects_id_assertions_on_character_data_steps() {
    for input in [
        "epubcfi(/6/1[odd]!/2/1:0)",
        "epubcfi(/6/2!/2/2/1[id]:0)",
        "epubcfi(/6/2!/2/2,/1[id]:0,/3:0)",
    ] {
        let position = input.find('[').unwrap();
        assert_eq!(
            EpubCfi::parse(input),
            Err(CfiParseError::Invalid {
                position,
                reason: "ID assertion on character-data step",
            }),
            "input: {input}"
        );
    }
}

#[test]
fn rejects_side_bias_on_step_assertions() {
    for input in [
        "epubcfi(/6/4!/4[para;s=b])",
        "epubcfi(/6/4!/4[;s=a])",
        "epubcfi(/6/4!/4/2/1[;s=b])",
    ] {
        let position = input.find("s=").unwrap();
        assert_eq!(
            EpubCfi::parse(input),
            Err(CfiParseError::Invalid {
                position,
                reason: "side bias requires a character offset",
            }),
            "input: {input}"
        );
    }

    assert!(EpubCfi::parse("epubcfi(/6/4!/4/2/1:7[;s=b])").is_ok());
}

#[test]
fn rejects_steps_after_character_data_steps() {
    for (input, needle) in [
        ("epubcfi(/6/4!/4/2/1/2:0)", "/2:0"),
        ("epubcfi(/6/1/2!/4/2/1:0)", "/2!"),
        ("epubcfi(/6/4!/4/2/1,/2:0,/2:1)", ",/2:0"),
        ("epubcfi(/6/4!/4/2,/1/2:0,/3:0)", "/2:0"),
    ] {
        let found = input.find(needle).unwrap();
        let position = if needle.starts_with(',') {
            found + 1
        } else {
            found
        };
        assert_eq!(
            EpubCfi::parse(input),
            Err(CfiParseError::Invalid {
                position,
                reason: "step after character-data step",
            }),
            "input: {input}"
        );
    }

    assert!(EpubCfi::parse("epubcfi(/6/4!/4/2/1:0)").is_ok());
    assert!(EpubCfi::parse("epubcfi(/6/4!/4/2/1,:0,:1)").is_ok());
    assert!(EpubCfi::parse("epubcfi(/6/4!/4/2,/1:0,/3:0)").is_ok());
}

#[test]
fn construction_rejects_zero_step_indices() {
    assert!(Step::new(0, None).is_err());
    assert!(Step::new(1, None).is_ok());
}

#[test]
fn construction_rejects_id_assertions_on_character_data_steps() {
    let id = || IdAssertion::new("chapter".to_owned()).unwrap();
    assert!(Step::new(4, Some(id())).is_ok());
    assert!(Step::new(3, Some(id())).is_err());
    assert!(Step::new(3, None).is_ok());
}

#[test]
fn construction_rejects_steps_after_character_data_steps() {
    let element = || Step::new(2, None).unwrap();
    let text = || Step::new(1, None).unwrap();
    assert!(CfiPath::new(vec![element()], vec![text()], None).is_ok());
    assert!(CfiPath::new(vec![element()], vec![text(), element()], None).is_err());
    assert!(LocalPath::new(vec![text(), element()], None).is_err());

    let parent = CfiPath::new(vec![element()], vec![text()], None).unwrap();
    let child = LocalPath::new(vec![element()], None).unwrap();
    assert!(CfiRange::new(parent.clone(), child.clone(), child).is_err());
    let start = LocalPath::new(
        Vec::new(),
        Some(Offset::Character {
            utf16_offset: 0,
            text_assertion: None,
        }),
    )
    .unwrap();
    let end = LocalPath::new(
        Vec::new(),
        Some(Offset::Character {
            utf16_offset: 1,
            text_assertion: None,
        }),
    )
    .unwrap();
    assert!(CfiRange::new(parent, start, end).is_ok());
}

#[test]
fn construction_restricts_character_offsets_to_text_steps() {
    let element = || Step::new(2, None).unwrap();
    let text = || Step::new(1, None).unwrap();
    let offset = || {
        Some(Offset::Character {
            utf16_offset: 0,
            text_assertion: None,
        })
    };

    assert!(CfiPath::new(vec![element()], vec![text()], offset()).is_ok());
    assert!(CfiPath::new(vec![element()], vec![element()], offset()).is_err());
    assert!(CfiPath::new(vec![element()], Vec::new(), offset()).is_err());
    assert!(LocalPath::new(vec![element()], offset()).is_err());

    let parent = CfiPath::new(vec![element()], vec![element()], None).unwrap();
    let inherited = LocalPath::new(Vec::new(), offset()).unwrap();
    assert!(CfiRange::new(parent, inherited.clone(), inherited).is_err());

    let text_parent = CfiPath::new(vec![element()], vec![text()], None).unwrap();
    let inherited_offset = LocalPath::new(Vec::new(), offset()).unwrap();
    assert!(CfiRange::new(text_parent, inherited_offset.clone(), inherited_offset).is_ok());
}

#[test]
fn construction_rejects_empty_assertion_values() {
    assert!(IdAssertion::new(String::new()).is_err());
    let assertion = IdAssertion::new("chapter".to_owned()).unwrap();
    assert_eq!(assertion.id(), "chapter");
    assert!(TextAssertion::new(None, None).is_err());
    assert!(TextAssertion::new(Some(String::new()), Some(String::new())).is_err());
    let assertion = TextAssertion::new(Some(String::new()), Some("after".to_owned())).unwrap();
    assert_eq!(assertion.before(), None);
    assert_eq!(assertion.after(), Some("after"));
}

#[test]
fn construction_enforces_path_and_range_shape() {
    let element = || Step::new(2, None).unwrap();
    let text = || Step::new(1, None).unwrap();
    let offset = || Offset::Character {
        utf16_offset: 0,
        text_assertion: None,
    };
    assert!(CfiPath::new(Vec::new(), Vec::new(), None).is_err());

    let parent = CfiPath::new(vec![element()], vec![text()], None).unwrap();
    let empty = LocalPath::new(Vec::new(), None).unwrap();
    let end = LocalPath::new(Vec::new(), Some(offset())).unwrap();
    assert!(CfiRange::new(parent.clone(), empty.clone(), empty.clone()).is_err());
    assert!(CfiRange::new(parent, empty, end).is_ok());

    let offset_parent = CfiPath::new(vec![element()], vec![text()], Some(offset())).unwrap();
    let end = LocalPath::new(Vec::new(), Some(offset())).unwrap();
    assert!(CfiRange::new(offset_parent, end.clone(), end).is_err());
}

fn constructed_content_path() -> impl Strategy<Value = (Vec<Step>, Option<Offset>)> {
    prop_oneof![
        proptest::collection::vec(test_step_strategy(), 0..=3).prop_map(|steps| (steps, None)),
        (
            proptest::collection::vec(test_step_strategy(), 0..=2),
            odd_step_strategy(),
            character_offset(),
        )
            .prop_map(|(mut steps, last, offset)| {
                steps.push(last);
                (steps, Some(offset))
            }),
    ]
}

fn constructed_cfi_path() -> impl Strategy<Value = CfiPath> {
    (
        proptest::collection::vec(test_step_strategy(), 1..=3),
        constructed_content_path(),
    )
        .prop_map(|(package_steps, (content_steps, offset))| {
            CfiPath::new(package_steps, content_steps, offset).unwrap()
        })
}

fn constructed_local_path() -> impl Strategy<Value = LocalPath> {
    prop_oneof![
        proptest::collection::vec(test_step_strategy(), 1..=3)
            .prop_map(|steps| LocalPath::new(steps, None).unwrap()),
        (
            proptest::collection::vec(test_step_strategy(), 0..=2),
            odd_step_strategy(),
            character_offset(),
        )
            .prop_map(|(mut steps, last, offset)| {
                steps.push(last);
                LocalPath::new(steps, Some(offset)).unwrap()
            }),
    ]
}

fn constructed_cfi() -> impl Strategy<Value = EpubCfi> {
    prop_oneof![
        constructed_cfi_path().prop_map(EpubCfi::Point),
        (
            proptest::collection::vec(test_step_strategy(), 1..=3),
            proptest::collection::vec(test_step_strategy(), 0..=3),
            constructed_local_path(),
            constructed_local_path(),
        )
            .prop_map(|(package_steps, content_steps, start, end)| {
                let parent = CfiPath::new(package_steps, content_steps, None).unwrap();
                EpubCfi::Range(CfiRange::new(parent, start, end).unwrap())
            }),
    ]
}

proptest! {
    #[test]
    fn constructed_cfis_format_to_parseable_values(cfi in constructed_cfi()) {
        let text = cfi.to_string();
        let parsed = EpubCfi::parse(&text).unwrap();
        prop_assert_eq!(&parsed, &cfi);
        prop_assert_eq!(parsed.to_string(), text);
    }
}
