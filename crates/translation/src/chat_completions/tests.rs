use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use crate::{TranslationError, TranslationRequest, TranslationService};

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

#[tokio::test]
async fn send_posts_json_with_auth_and_extra_headers() {
    let mut server = mockito::Server::new_async().await;
    let url = format!("{}/v1/chat/completions", server.url())
        .parse()
        .unwrap();
    let mut config = ChatCompletionsConfig::new(url, "custom-model");
    config.api_key = Some("api-secret".to_owned());
    config
        .extra_headers
        .insert("x-extra", HeaderValue::from_static("extra-value"));
    let service = ChatCompletionsService::new(config);
    let body = service.request_body(&sample_request());

    let mock = server
        .mock("POST", "/v1/chat/completions")
        .match_header("authorization", "Bearer api-secret")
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
async fn send_omits_auth_without_a_key_and_lets_explicit_headers_win() {
    let mut server = mockito::Server::new_async().await;
    let url: reqwest::Url = format!("{}/v1/chat/completions", server.url())
        .parse()
        .unwrap();

    let local_config = ChatCompletionsConfig::new(url.clone(), "local-model");
    let local_service = ChatCompletionsService::new(local_config);
    let body = local_service.request_body(&sample_request());
    let no_auth = server
        .mock("POST", "/v1/chat/completions")
        .match_header("authorization", mockito::Matcher::Missing)
        .with_status(200)
        .with_body("{}")
        .create_async()
        .await;
    local_service.send(&body).await.unwrap();
    no_auth.assert_async().await;

    let mut override_config = ChatCompletionsConfig::new(url, "custom-model");
    override_config.api_key = Some("api-secret".to_owned());
    override_config.extra_headers.insert(
        reqwest::header::AUTHORIZATION,
        HeaderValue::from_static("Bearer explicit-secret"),
    );
    let override_service = ChatCompletionsService::new(override_config);
    let explicit_auth = server
        .mock("POST", "/v1/chat/completions")
        .match_header("authorization", "Bearer explicit-secret")
        .with_status(200)
        .with_body("{}")
        .create_async()
        .await;
    override_service
        .send(&override_service.request_body(&sample_request()))
        .await
        .unwrap();
    explicit_auth.assert_async().await;
}

#[tokio::test]
async fn connection_failures_map_to_network_errors() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let url = format!("http://{addr}/v1/chat/completions")
        .parse()
        .unwrap();
    let service = ChatCompletionsService::new(ChatCompletionsConfig::new(url, "custom-model"));
    let body = service.request_body(&sample_request());

    let result = service.send(&body).await;

    assert!(matches!(result, Err(TranslationError::Network)));
}
