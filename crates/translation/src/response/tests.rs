use proptest::prelude::*;
use serde_json::json;

use crate::TranslationError;

use super::{parse_translation_json, strip_markdown_fence};

#[test]
fn parses_unfenced_json_with_unicode_and_whitespace() {
    let response = parse_translation_json("{\n  \"translation\": \"très joli 🌸\"\n}").unwrap();

    assert_eq!(response.translation, "très joli 🌸");
}

#[test]
fn strips_markdown_fences_around_the_translated_json() {
    for content in [
        "```json\n{\"translation\":\"joli\"}\n```",
        "```\n{\"translation\":\"joli\"}\n```",
        "  ```JSON\n  {\"translation\":\"joli\"}\n  ```  ",
        "```json {\"translation\":\"joli\"}```",
        "```{\"translation\":\"joli\"}```",
        "  ``` {\"translation\":\"joli\"} ```  ",
        "```json {\n  \"translation\": \"joli\"\n}```",
        "``` {\n  \"translation\": \"joli\"\n}```",
        "```{\n  \"translation\": \"joli\"\n}```",
        "```json{\"translation\":\"joli\"}```",
        "```{\"translation\": \"joli\"}```",
        "{\"translation\": \"joli\"}",
    ] {
        let response = parse_translation_json(content).unwrap();
        assert_eq!(response.translation, "joli", "content: {content:?}");
    }
}

#[test]
fn empty_translations_are_invalid_responses() {
    for translation in ["", "   ", "\n\t"] {
        let content = json!({"translation": translation}).to_string();
        assert_eq!(
            parse_translation_json(&content),
            Err(TranslationError::InvalidResponse),
            "translation: {translation:?}",
        );
    }
}

#[test]
fn malformed_or_unclosed_fences_are_invalid_responses() {
    for content in [
        "```json\n{\"translation\":\"joli\"}",
        "```json\nnot json\n```",
        "```",
        "{\"translation\":\"joli\"}\n```",
        "not json",
        "{\"translation\":1}",
        "{\"translation\":\"ok\",\"extra\":true}",
        "{\"wrong\":\"ok\"}",
    ] {
        assert_eq!(
            parse_translation_json(content),
            Err(TranslationError::InvalidResponse),
            "content: {content:?}",
        );
    }
}

fn arbitrary_content() -> impl Strategy<Value = String> {
    let chunk = prop_oneof![
        any::<char>().prop_map(|character| character.to_string()),
        proptest::sample::select(vec![
            "```",
            "json",
            "JSON",
            "{",
            "}",
            "\"translation\"",
            ":",
            "\"x\"",
            "\\",
            "\n",
            " ",
        ])
        .prop_map(str::to_owned),
    ];
    proptest::collection::vec(chunk, 0..40).prop_map(|chunks| chunks.concat())
}

proptest! {
    #[test]
    fn accepted_fence_wrappers_preserve_the_response(
        tail in any::<String>(),
        label in prop::option::of(proptest::sample::select(vec![
            "json", "JSON", "json5", "foo-bar", "text_1", "json+ld",
        ])),
        multiline in any::<bool>(),
        content_on_opening_line in any::<bool>(),
        outer_leading in proptest::sample::select(vec!["", " ", "\n", "\t "]),
        outer_trailing in proptest::sample::select(vec!["", " ", "\n", " \n"]),
        inner_leading in proptest::sample::select(vec!["", " ", "\n", "\n  "]),
        inner_trailing in proptest::sample::select(vec!["", " ", "\n", "\n  "]),
    ) {
        let translation = format!("x{tail}");
        let json = json!({"translation": translation}).to_string();
        let inner = format!("{inner_leading}{json}{inner_trailing}");
        let label = label.unwrap_or("");
        let opening = match (multiline, content_on_opening_line) {
            (true, false) => format!("```{label}\n{inner}"),
            (true, true) if label.is_empty() => format!("``` {inner}"),
            (true, true) | (false, _) if !label.is_empty() => format!("```{label} {inner}"),
            (true, true) | (false, _) => format!("```{inner}"),
        };
        let content = format!("{outer_leading}{opening}```{outer_trailing}");

        let parsed = parse_translation_json(&content).unwrap();

        prop_assert_eq!(parsed.translation, translation, "content: {:?}", content);
    }

    #[test]
    fn unfenced_text_is_not_modified(content in any::<String>()) {
        let trimmed = content.trim();
        let fenced = trimmed.starts_with("```") && trimmed.ends_with("```");
        if !fenced {
            prop_assert_eq!(strip_markdown_fence(&content), trimmed);
        }
    }

    #[test]
    fn one_sided_and_malformed_fences_are_invalid_responses(
        tail in any::<String>(),
        kind in 0usize..8,
    ) {
        let translation = format!("x{tail}");
        let json = json!({"translation": translation}).to_string();
        let content = match kind {
            0 => format!("```json\n{json}"),
            1 => format!("```\n{json}"),
            2 => format!("{json}\n```"),
            3 => format!("``{json}``"),
            4 => format!("```json\n{json}\n``"),
            5 => format!("```123\n{json}\n```"),
            6 => format!("```bad!label\n{json}\n```"),
            _ => format!("```{{not a label}}\n{json}\n```"),
        };

        prop_assert_eq!(
            parse_translation_json(&content),
            Err(TranslationError::InvalidResponse),
            "content: {:?}", content,
        );
    }

    #[test]
    fn arbitrary_content_never_panics_and_preserves_the_error_contract(
        content in arbitrary_content(),
    ) {
        match parse_translation_json(&content) {
            Ok(response) => prop_assert!(
                !response.translation.trim().is_empty(),
                "accepted an empty translation for content: {:?}", content,
            ),
            Err(error) => prop_assert_eq!(
                error,
                TranslationError::InvalidResponse,
                "unexpected error for content: {:?}", content,
            ),
        }
    }

    #[test]
    fn only_plausible_labels_are_stripped(
        prefix in prop_oneof![
            arbitrary_content(),
            proptest::sample::select(vec![
                "json", "JSON", "json5", "foo-bar", "text_1", "json+ld",
                "123", "bad!label", "{\"x\":",
            ])
            .prop_map(str::to_owned),
        ],
        tail in any::<String>(),
    ) {
        fn plausible_label(label: &str) -> bool {
            label.starts_with(|character: char| character.is_ascii_alphabetic())
                && label.chars().all(|character| {
                    character.is_ascii_alphanumeric()
                        || matches!(character, '-' | '_' | '+')
                })
        }

        let translation = format!("x{tail}");
        let json = json!({"translation": translation}).to_string();
        let content = format!("```{prefix} {json}\n```");
        let trimmed = prefix.trim();
        let expected_ok = trimmed.is_empty() || plausible_label(trimmed);

        match parse_translation_json(&content) {
            Ok(response) => {
                prop_assert!(expected_ok, "accepted malformed label {:?}", prefix);
                prop_assert_eq!(response.translation, translation);
            }
            Err(error) => {
                prop_assert_eq!(error, TranslationError::InvalidResponse);
                prop_assert!(!expected_ok, "rejected plausible label {:?}", prefix);
            }
        }
    }
}
