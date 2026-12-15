use reqwest::header::{HeaderMap, HeaderValue};

use crate::{EndpointTemplate, TranslationService};

use super::{GeminiConfig, GeminiService};

fn endpoint() -> EndpointTemplate {
    EndpointTemplate::parse(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent",
    )
    .unwrap()
}

#[test]
fn new_sets_gemini_defaults() {
    let config = GeminiConfig::new(endpoint(), "gemini-test");

    assert_eq!(config.endpoint(), &endpoint());
    assert_eq!(config.model(), "gemini-test");
    assert_eq!(config.api_key, None);
    assert!(config.extra_headers().is_empty());
    assert_eq!(config.max_output_tokens(), None);
    assert_eq!(config.temperature(), Some(0.0));
}

#[test]
fn builders_set_generation_options() {
    let config = GeminiConfig::new(endpoint(), "gemini-test")
        .with_api_key("secret")
        .with_temperature(0.25)
        .with_max_output_tokens(1024);

    assert_eq!(config.temperature(), Some(0.25));
    assert_eq!(config.max_output_tokens(), Some(1024));
}

#[test]
fn without_temperature_omits_temperature() {
    let config = GeminiConfig::new(endpoint(), "gemini-test").without_temperature();

    assert_eq!(config.temperature(), None);
}

#[test]
fn debug_redacts_secrets_and_header_values() {
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-secret-header", HeaderValue::from_static("header-secret"));
    let config = GeminiConfig::new(endpoint(), "model")
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers)
        .with_temperature(0.25)
        .with_max_output_tokens(512);

    let debug = format!("{config:?}");

    assert!(!debug.contains("api-secret"));
    assert!(!debug.contains("header-secret"));
    assert!(debug.contains("[redacted]"));
    assert!(debug.contains("x-secret-header"));
    assert!(debug.contains("model"));
    assert!(debug.contains("0.25"));
    assert!(debug.contains("512"));
}

#[test]
fn debug_shows_none_when_no_api_key_is_configured() {
    let config = GeminiConfig::new(endpoint(), "model");

    let debug = format!("{config:?}");

    assert!(debug.contains("api_key: None"));
    assert!(!debug.contains("[redacted]"));
}

#[test]
fn service_reports_provider_and_configured_model() {
    let config = GeminiConfig::new(endpoint(), "gemini-model");
    let service = GeminiService::new(config);

    assert_eq!(service.provider(), "gemini");
    assert_eq!(service.model(), "gemini-model");
    assert_eq!(service.config().endpoint(), &endpoint());
}

#[test]
fn service_metadata_is_available_through_dynamic_dispatch() {
    let config = GeminiConfig::new(endpoint(), "gemini-model");
    let service: Box<dyn TranslationService> = Box::new(GeminiService::new(config));

    assert_eq!(service.provider(), "gemini");
    assert_eq!(service.model(), "gemini-model");
}
