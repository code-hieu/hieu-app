use serde_json::json;

use crate::TranslationError;

use super::parse_translation_json;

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
