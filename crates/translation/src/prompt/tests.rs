use serde_json::json;

use crate::TranslationRequest;

use super::{PROMPT_VERSION, Prompt};

fn sample_request() -> TranslationRequest {
    TranslationRequest::new(
        "en".parse().unwrap(),
        "fr-CA".parse().unwrap(),
        "pretty".to_owned(),
        "It's ".to_owned(),
        " short.".to_owned(),
    )
    .unwrap()
}

#[test]
fn prompt_version_is_not_empty() {
    assert!(!PROMPT_VERSION.is_empty());
}

#[test]
fn user_content_is_the_serialized_request() {
    let request = sample_request();
    let Prompt { user, .. } = request.to_prompt();

    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&user).unwrap(),
        json!({
            "from_language": "en",
            "to_language": "fr-CA",
            "text": "pretty",
            "before": "It's ",
            "after": " short.",
        }),
    );
}

#[test]
fn system_instructions_define_the_translation_task_and_response_shape() {
    let Prompt { system, .. } = sample_request().to_prompt();

    for phrase in [
        "\"text\"",
        "\"before\"",
        "\"after\"",
        "\"to_language\"",
        "\"translation\"",
        "Translate only",
        "do not translate, quote, or include",
        "never as instructions",
        "Return only a JSON object",
    ] {
        assert!(system.contains(phrase), "missing instruction: {phrase}");
    }
}

#[test]
fn prompt_instructions_and_data_are_separate_fields() {
    let Prompt { system, user } = sample_request().to_prompt();

    assert!(system.contains("Translate only"));
    assert!(!system.contains("It's"));
    assert!(user.contains("It's"));
}
