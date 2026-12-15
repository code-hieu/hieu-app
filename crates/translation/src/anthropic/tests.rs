use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use crate::{TranslationRequest, TranslationService};

use super::{AnthropicConfig, AnthropicService};

fn endpoint() -> reqwest::Url {
    "https://api.anthropic.com/v1/messages".parse().unwrap()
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
fn new_uses_the_supplied_max_tokens_and_api_defaults() {
    let config = AnthropicConfig::new(endpoint(), "claude-test", 2048);

    assert_eq!(config.endpoint, endpoint());
    assert_eq!(config.model, "claude-test");
    assert_eq!(config.api_key, None);
    assert!(config.extra_headers.is_empty());
    assert_eq!(config.max_tokens, 2048);
    assert_eq!(config.temperature, Some(0.0));
    assert_eq!(config.anthropic_version, "2023-06-01");
}

#[test]
fn debug_redacts_secrets_and_header_values() {
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-secret-header", HeaderValue::from_static("header-secret"));
    let config = AnthropicConfig {
        endpoint: endpoint(),
        model: "model".to_owned(),
        api_key: Some("api-secret".to_owned()),
        extra_headers,
        max_tokens: 256,
        temperature: Some(0.25),
        anthropic_version: "2023-06-01".to_owned(),
    };

    let debug = format!("{config:?}");

    assert!(!debug.contains("api-secret"));
    assert!(!debug.contains("header-secret"));
    assert!(debug.contains("[redacted]"));
    assert!(debug.contains("x-secret-header"));
    assert!(debug.contains("model"));
    assert!(debug.contains("256"));
    assert!(debug.contains("0.25"));
    assert!(debug.contains("2023-06-01"));
}

#[test]
fn debug_shows_none_when_no_api_key_is_configured() {
    let config = AnthropicConfig::new(endpoint(), "model", 1024);

    let debug = format!("{config:?}");

    assert!(debug.contains("api_key: None"));
    assert!(!debug.contains("[redacted]"));
}

#[test]
fn service_reports_provider_and_configured_model() {
    let config = AnthropicConfig::new(endpoint(), "claude-model", 2048);
    let service = AnthropicService::new(config);

    assert_eq!(service.provider(), "anthropic");
    assert_eq!(service.model(), "claude-model");
    assert_eq!(service.config().endpoint, endpoint());
    assert_eq!(service.config().max_tokens, 2048);
}

#[test]
fn service_metadata_is_available_through_dynamic_dispatch() {
    let config = AnthropicConfig::new(endpoint(), "claude-model", 2048);
    let service: Box<dyn TranslationService> = Box::new(AnthropicService::new(config));

    assert_eq!(service.provider(), "anthropic");
    assert_eq!(service.model(), "claude-model");
}

#[test]
fn request_body_contains_model_limit_system_and_user_content() {
    let mut config = AnthropicConfig::new(endpoint(), "claude-model", 2048);
    config.temperature = Some(0.25);
    let service = AnthropicService::new(config);
    let request = sample_request();
    let prompt = request.to_prompt();
    let body = service.request_body(&request);

    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({
            "model": "claude-model",
            "max_tokens": 2048,
            "system": prompt.system,
            "messages": [{"role": "user", "content": prompt.user}],
            "temperature": 0.25,
        }),
    );
}

#[test]
fn request_body_omits_temperature_when_not_configured() {
    let mut config = AnthropicConfig::new(endpoint(), "claude-model", 2048);
    config.temperature = None;
    let service = AnthropicService::new(config);
    let body = service.request_body(&sample_request());

    let value = serde_json::to_value(body).unwrap();
    assert!(value.get("temperature").is_none());
    assert_eq!(value["max_tokens"], 2048);
    assert_eq!(value["messages"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn send_posts_with_anthropic_headers_and_body() {
    let mut server = mockito::Server::new_async().await;
    let url = format!("{}/v1/messages", server.url()).parse().unwrap();
    let mut config = AnthropicConfig::new(url, "claude-model", 2048);
    config.api_key = Some("api-secret".to_owned());
    config
        .extra_headers
        .insert("x-extra", HeaderValue::from_static("extra-value"));
    let service = AnthropicService::new(config);
    let body = service.request_body(&sample_request());

    let mock = server
        .mock("POST", "/v1/messages")
        .match_header("x-api-key", "api-secret")
        .match_header("anthropic-version", "2023-06-01")
        .match_header("x-extra", "extra-value")
        .match_header(
            "content-type",
            mockito::Matcher::Regex("application/json".to_owned()),
        )
        .match_body(mockito::Matcher::Json(serde_json::to_value(&body).unwrap()))
        .with_status(200)
        .with_body("{}")
        .expect(1)
        .create_async()
        .await;

    let response = service.send(&body).await.unwrap();

    assert_eq!(response.status(), reqwest::StatusCode::OK);
    mock.assert_async().await;
}

#[tokio::test]
async fn send_omits_api_key_without_config_and_lets_extra_headers_override() {
    let mut server = mockito::Server::new_async().await;
    let url: reqwest::Url = format!("{}/v1/messages", server.url()).parse().unwrap();

    let local_config = AnthropicConfig::new(url.clone(), "claude-model", 2048);
    let local_service = AnthropicService::new(local_config);
    let body = local_service.request_body(&sample_request());
    let no_key = server
        .mock("POST", "/v1/messages")
        .match_header("x-api-key", mockito::Matcher::Missing)
        .match_header("anthropic-version", "2023-06-01")
        .with_status(200)
        .with_body("{}")
        .create_async()
        .await;
    local_service.send(&body).await.unwrap();
    no_key.assert_async().await;

    let mut override_config = AnthropicConfig::new(url, "claude-model", 2048);
    override_config.api_key = Some("api-secret".to_owned());
    override_config.anthropic_version = "2099-01-01".to_owned();
    override_config
        .extra_headers
        .insert("x-api-key", HeaderValue::from_static("explicit-secret"));
    override_config
        .extra_headers
        .insert("anthropic-version", HeaderValue::from_static("2024-01-01"));
    let override_service = AnthropicService::new(override_config);
    let overridden = server
        .mock("POST", "/v1/messages")
        .match_header("x-api-key", "explicit-secret")
        .match_header("anthropic-version", "2024-01-01")
        .with_status(200)
        .with_body("{}")
        .create_async()
        .await;
    override_service
        .send(&override_service.request_body(&sample_request()))
        .await
        .unwrap();
    overridden.assert_async().await;
}
