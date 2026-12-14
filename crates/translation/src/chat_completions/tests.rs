use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use crate::{TranslationRequest, TranslationService};

use super::{ChatCompletionsConfig, ChatCompletionsService};

fn endpoint() -> reqwest::Url {
    "https://api.openai.com/v1/chat/completions"
        .parse()
        .unwrap()
}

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
fn new_sets_local_friendly_defaults() {
    let config = ChatCompletionsConfig::new(endpoint(), "gpt-4o-mini");

    assert_eq!(config.endpoint, endpoint());
    assert_eq!(config.model, "gpt-4o-mini");
    assert_eq!(config.api_key, None);
    assert!(config.extra_headers.is_empty());
    assert_eq!(config.temperature, Some(0.0));
}

#[test]
fn debug_redacts_secrets_and_header_values() {
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-secret-header", HeaderValue::from_static("header-secret"));
    let config = ChatCompletionsConfig {
        endpoint: endpoint(),
        model: "model".to_owned(),
        api_key: Some("api-secret".to_owned()),
        extra_headers,
        temperature: Some(0.2),
    };

    let debug = format!("{config:?}");

    assert!(!debug.contains("api-secret"));
    assert!(!debug.contains("header-secret"));
    assert!(debug.contains("[redacted]"));
    assert!(debug.contains("x-secret-header"));
    assert!(debug.contains("model"));
    assert!(debug.contains("0.2"));
}

#[test]
fn debug_shows_none_when_no_api_key_is_configured() {
    let config = ChatCompletionsConfig::new(endpoint(), "model");

    let debug = format!("{config:?}");

    assert!(debug.contains("api_key: None"));
    assert!(!debug.contains("[redacted]"));
}

#[test]
fn service_reports_provider_and_configured_model() {
    let config = ChatCompletionsConfig::new(endpoint(), "custom-model");
    let service = ChatCompletionsService::new(config);

    assert_eq!(service.provider(), "openai-chat-completions");
    assert_eq!(service.model(), "custom-model");
    assert_eq!(service.config().endpoint, endpoint());
}

#[test]
fn service_metadata_is_available_through_dynamic_dispatch() {
    let config = ChatCompletionsConfig::new(endpoint(), "custom-model");
    let service: Box<dyn TranslationService> = Box::new(ChatCompletionsService::new(config));

    assert_eq!(service.provider(), "openai-chat-completions");
    assert_eq!(service.model(), "custom-model");
}

#[test]
fn request_body_contains_model_messages_and_temperature() {
    let mut config = ChatCompletionsConfig::new(endpoint(), "custom-model");
    config.temperature = Some(0.25);
    let service = ChatCompletionsService::new(config);
    let request = sample_request();
    let prompt = request.to_prompt();
    let body = service.request_body(&request);

    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({
            "model": "custom-model",
            "messages": [
                {"role": "system", "content": prompt.system},
                {"role": "user", "content": prompt.user},
            ],
            "temperature": 0.25,
        }),
    );
}

#[test]
fn request_body_omits_temperature_when_not_configured() {
    let mut config = ChatCompletionsConfig::new(endpoint(), "custom-model");
    config.temperature = None;
    let service = ChatCompletionsService::new(config);
    let body = service.request_body(&sample_request());

    let value = serde_json::to_value(body).unwrap();
    assert!(value.get("temperature").is_none());
    assert_eq!(value["model"], "custom-model");
    assert_eq!(value["messages"].as_array().unwrap().len(), 2);
}
