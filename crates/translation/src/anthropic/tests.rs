use reqwest::header::{HeaderMap, HeaderValue};

use crate::TranslationService;

use super::{AnthropicConfig, AnthropicService};

fn endpoint() -> reqwest::Url {
    "https://api.anthropic.com/v1/messages".parse().unwrap()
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
