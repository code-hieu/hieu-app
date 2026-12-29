use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use crate::{
    EndpointTemplate, TranslationError, TranslationRequest, TranslationResponse, TranslationService,
};

use super::{AnthropicConfig, AnthropicService, decode_anthropic_error};

fn endpoint() -> EndpointTemplate {
    EndpointTemplate::parse("https://api.anthropic.com/v1/messages").unwrap()
}

fn mock_endpoint(server: &mockito::Server) -> EndpointTemplate {
    EndpointTemplate::parse(&format!("{}/v1/messages", server.url())).unwrap()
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

    assert_eq!(config.endpoint(), &endpoint());
    assert_eq!(config.model(), "claude-test");
    assert_eq!(config.api_key, None);
    assert!(config.extra_headers().is_empty());
    assert_eq!(config.max_tokens(), 2048);
    assert_eq!(config.temperature(), Some(0.0));
    assert_eq!(config.clone().without_temperature().temperature(), None);
    assert_eq!(config.anthropic_version(), "2023-06-01");
}

#[test]
fn debug_redacts_secrets_and_header_values() {
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-secret-header", HeaderValue::from_static("header-secret"));
    let config = AnthropicConfig::new(endpoint(), "model", 256)
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers)
        .with_temperature(0.25);

    assert_eq!(
        config.extra_headers().get("x-secret-header").unwrap(),
        "header-secret"
    );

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
    assert_eq!(service.config().endpoint(), &endpoint());
    assert_eq!(service.config().max_tokens(), 2048);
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
    let config = AnthropicConfig::new(endpoint(), "claude-model", 2048).with_temperature(0.25);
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
    let config = AnthropicConfig::new(endpoint(), "claude-model", 2048).without_temperature();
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
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-extra", HeaderValue::from_static("extra-value"));
    let config = AnthropicConfig::new(mock_endpoint(&server), "claude-model", 2048)
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers);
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
    let url = mock_endpoint(&server);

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

    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-api-key", HeaderValue::from_static("explicit-secret"));
    extra_headers.insert("anthropic-version", HeaderValue::from_static("2024-01-01"));
    let override_config = AnthropicConfig::new(url, "claude-model", 2048)
        .with_api_key("api-secret")
        .with_anthropic_version("2099-01-01")
        .with_extra_headers(extra_headers);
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

#[tokio::test]
async fn resolves_model_placeholders_in_the_endpoint_before_sending() {
    let mut server = mockito::Server::new_async().await;
    let url =
        EndpointTemplate::parse(&format!("{}/v1/models/{{model}}/messages", server.url())).unwrap();
    let service = AnthropicService::new(AnthropicConfig::new(url, "claude-model", 2048));
    let body = service.request_body(&sample_request());
    let mock = server
        .mock("POST", "/v1/models/claude-model/messages")
        .match_body(mockito::Matcher::Json(serde_json::to_value(&body).unwrap()))
        .with_status(200)
        .with_body("{}")
        .expect(1)
        .create_async()
        .await;

    service.send(&body).await.unwrap();

    mock.assert_async().await;
}

async fn error_for(status: usize, headers: &[(&str, &str)], body: &str) -> TranslationError {
    error_for_configured(status, headers, body, None, HeaderMap::new()).await
}

async fn error_for_configured(
    status: usize,
    headers: &[(&str, &str)],
    body: &str,
    api_key: Option<&str>,
    extra_headers: HeaderMap,
) -> TranslationError {
    let mut server = mockito::Server::new_async().await;
    let url = mock_endpoint(&server);
    let mut config =
        AnthropicConfig::new(url, "claude-model", 2048).with_extra_headers(extra_headers);
    if let Some(api_key) = api_key {
        config = config.with_api_key(api_key);
    }
    let service = AnthropicService::new(config);
    let request_body = service.request_body(&sample_request());
    let mut mock = server
        .mock("POST", "/v1/messages")
        .with_status(status)
        .with_body(body);
    for &(name, value) in headers {
        mock = mock.with_header(name, value);
    }
    let mock = mock.create_async().await;

    let response = service.send(&request_body).await.unwrap();
    let error = service.check_status(response).await.unwrap_err();
    mock.assert_async().await;
    error
}

#[tokio::test]
async fn authentication_error_redacts_configured_secrets() {
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert(
        "X-Custom-Auth",
        HeaderValue::from_static("anthropic-header-secret"),
    );
    extra_headers.insert(
        "X-Request-Token",
        HeaderValue::from_static("anthropic-token-secret"),
    );
    extra_headers.insert("X-Title", HeaderValue::from_static("Reader"));

    let error = error_for_configured(
        401,
        &[],
        r#"{"type":"error","error":{"type":"authentication_error","message":"Invalid key anthropic-secret-key, header anthropic-header-secret, token anthropic-token-secret for Reader"}}"#,
        Some("anthropic-secret-key"),
        extra_headers,
    )
    .await;

    assert!(matches!(error, TranslationError::Authentication { .. }));
    assert_eq!(
        error.message(),
        Some("Invalid key [redacted], header [redacted], token [redacted] for Reader")
    );
    let message = error.message().unwrap();
    for secret in [
        "anthropic-secret-key",
        "anthropic-header-secret",
        "anthropic-token-secret",
    ] {
        assert!(!message.contains(secret), "leaked {secret:?}");
    }
}

async fn parse_for(body: &str) -> Result<TranslationResponse, TranslationError> {
    let mut server = mockito::Server::new_async().await;
    let url = mock_endpoint(&server);
    let service = AnthropicService::new(AnthropicConfig::new(url, "claude-model", 2048));
    let request_body = service.request_body(&sample_request());
    let mock = server
        .mock("POST", "/v1/messages")
        .with_status(200)
        .with_body(body)
        .create_async()
        .await;

    let response = service.send(&request_body).await.unwrap();
    let response = service.check_status(response).await.unwrap();
    let result = service.parse_response(response).await;
    mock.assert_async().await;
    result
}

#[tokio::test]
async fn authentication_and_rejected_statuses_map_to_their_errors() {
    for status in [401, 403] {
        assert_eq!(
            error_for(status, &[], "").await,
            TranslationError::Authentication { message: None }
        );
    }
    for status in [400, 404, 413, 422] {
        assert_eq!(
            error_for(status, &[], "").await,
            TranslationError::Rejected { message: None }
        );
    }
}

#[tokio::test]
async fn typed_decoder_miss_falls_back_to_generic_extraction() {
    for (body, expected) in [
        (r#"{"message":"top-level fallback"}"#, "top-level fallback"),
        (r#"{"detail":"detail fallback"}"#, "detail fallback"),
        (
            r#"{"type":"error","error":{"message":123},"detail":"detail fallback"}"#,
            "detail fallback",
        ),
        ("  legacy provider failure  ", "legacy provider failure"),
    ] {
        let error = error_for(400, &[], body).await;
        assert!(matches!(error, TranslationError::Rejected { .. }), "{body}");
        assert_eq!(error.message(), Some(expected), "{body}");
    }
}

#[tokio::test]
async fn oversized_error_body_is_bounded() {
    let body = "provider failure ".repeat(10_000);
    let error = error_for(503, &[], &body).await;

    assert!(matches!(error, TranslationError::Unavailable { .. }));
    let message = error.message().unwrap();
    assert_eq!(message.chars().count(), 201);
    assert!(message.starts_with("provider failure"));
    assert!(message.ends_with('…'));
    assert!(!message.chars().any(char::is_control));
}

#[tokio::test]
async fn rejected_status_preserves_billing_error_message() {
    let error = error_for(
        400,
        &[],
        r#"{"type":"error","error":{"type":"invalid_request_error","message":"Your credit balance is too low to access the Anthropic API"},"request_id":"req_billing"}"#,
    )
    .await;
    assert!(matches!(error, TranslationError::Rejected { .. }));
    assert_eq!(
        error.message(),
        Some("Your credit balance is too low to access the Anthropic API")
    );
}

#[tokio::test]
async fn rate_limits_use_the_retry_after_header_when_present() {
    assert_eq!(
        error_for(429, &[("retry-after", "7")], "").await,
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(7)),
            message: None
        }
    );
    assert_eq!(
        error_for(429, &[], "").await,
        TranslationError::RateLimited {
            retry_after: None,
            message: None
        }
    );

    let date_header =
        httpdate::fmt_http_date(std::time::SystemTime::now() + Duration::from_secs(60));
    let error = error_for(429, &[("retry-after", &date_header)], "").await;
    assert!(matches!(
        error,
        TranslationError::RateLimited {
            retry_after: Some(delay), message: None } if delay > Duration::from_secs(30) && delay <= Duration::from_secs(60)
    ));
}

#[tokio::test]
async fn server_and_overload_errors_map_to_unavailable_with_retry_after() {
    for status in [500, 503, 529] {
        assert_eq!(
            error_for(status, &[], "").await,
            TranslationError::Unavailable {
                retry_after: None,
                message: None
            }
        );
    }
    assert_eq!(
        error_for(529, &[("retry-after", "12")], "").await,
        TranslationError::Unavailable {
            retry_after: Some(Duration::from_secs(12)),
            message: None
        }
    );
}

#[test]
fn decodes_anthropic_error_messages() {
    assert_eq!(
        decode_anthropic_error(
            r#" { "type": "error", "error": { "type": "invalid_request_error", "message": "credit balance is too low" }, "request_id": "req_123" } "#,
        ),
        Some("credit balance is too low".to_owned()),
    );
    assert_eq!(
        decode_anthropic_error(
            r#"{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}"#
        ),
        Some("Overloaded".to_owned()),
    );

    for body in [
        "",
        "not json",
        "null",
        "{}",
        r#"{"error":{"message":"missing envelope type"}}"#,
        r#"{"type":"message","error":{"message":"wrong envelope type"}}"#,
        r#"{"type":"error"}"#,
        r#"{"type":"error","error":{}}"#,
        r#"{"type":"error","error":{"message":123}}"#,
        r#"{"type":"error","error":"not an object"}"#,
        r#"{"message":"top-level"}"#,
    ] {
        assert_eq!(decode_anthropic_error(body), None, "{body}");
    }
}

#[tokio::test]
async fn other_errors_use_sanitized_and_truncated_provider_messages() {
    let error = error_for(
        418,
        &[],
        r#"{"type":"error","error":{"type":"teapot","message":"  explicit provider message  "}}"#,
    )
    .await;
    assert!(matches!(error, TranslationError::Provider(_)));
    assert_eq!(error.message(), Some("explicit provider message"));
    let long_body = "x".repeat(250);
    let TranslationError::Provider(message) = error_for(418, &[], &long_body).await else {
        panic!("expected a provider error");
    };
    assert_eq!(message.as_str().chars().count(), 201);
    assert!(message.as_str().ends_with('…'));
}

#[tokio::test]
async fn parses_text_blocks_into_a_translation_response() {
    let body = json!({
        "id": "msg_1",
        "type": "message",
        "role": "assistant",
        "content": [
            {"type": "thinking", "thinking": "reasoning"},
            {"type": "text", "text": "{\"translation\":"},
            {"type": "text", "text": "\"très joli 🌸\"}"},
        ],
        "stop_reason": "end_turn",
        "usage": {"input_tokens": 10, "output_tokens": 5},
    });
    let response = parse_for(&body.to_string()).await.unwrap();

    assert_eq!(response.translation, "très joli 🌸");
}

#[tokio::test]
async fn connection_failures_map_to_network_errors() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        drop(stream);
    });
    let url = EndpointTemplate::parse(&format!("http://{addr}/v1/messages")).unwrap();
    let service = AnthropicService::new(AnthropicConfig::new(url, "claude-model", 2048));
    let body = service.request_body(&sample_request());

    let result = service.send(&body).await;

    assert!(matches!(result, Err(TranslationError::Network)));
    server.join().unwrap();
}

#[tokio::test]
async fn request_timeouts_map_to_timeout_errors() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::io::Write::write_all(
            &mut stream,
            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}",
        );
    });
    let url = EndpointTemplate::parse(&format!("http://{addr}/v1/messages")).unwrap();
    let config = AnthropicConfig::new(url, "claude-model", 2048);
    let body = AnthropicService::new(config.clone()).request_body(&sample_request());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(50))
        .build()
        .unwrap();
    let service = AnthropicService { client, config };

    let result = service.send(&body).await;

    assert!(matches!(result, Err(TranslationError::Timeout)));
    server.join().unwrap();
}

#[tokio::test]
async fn translates_end_to_end_through_the_service() {
    let mut server = mockito::Server::new_async().await;
    let config =
        AnthropicConfig::new(mock_endpoint(&server), "claude-model", 2048).with_api_key("secret");
    let service = AnthropicService::new(config);
    let mock = server
        .mock("POST", "/v1/messages")
        .match_header("x-api-key", "secret")
        .with_status(200)
        .with_body(
            json!({
                "content": [{"type": "text", "text": "{\"translation\":\"joli\"}"}],
                "stop_reason": "end_turn",
            })
            .to_string(),
        )
        .create_async()
        .await;

    let response = service.translate(&sample_request()).await.unwrap();

    assert_eq!(response.translation, "joli");
    mock.assert_async().await;
}

#[tokio::test]
async fn malformed_provider_responses_map_to_invalid_response() {
    let cases = [
        "not json",
        "{}",
        r#"{"content":[],"stop_reason":"end_turn"}"#,
        r#"{"content":[{"type":"thinking","thinking":"x"}],"stop_reason":"end_turn"}"#,
        r#"{"content":[{"type":"text","text":"not json"}],"stop_reason":"end_turn"}"#,
        r#"{"content":[{"type":"text","text":null}],"stop_reason":"end_turn"}"#,
        r#"{"content":[{"type":"text","text":"{\"translation\":\"   \"}"}],"stop_reason":"end_turn"}"#,
        r#"{"content":[{"type":"text","text":"{\"wrong\":\"ok\"}"}],"stop_reason":"end_turn"}"#,
        r#"{"content":"oops","stop_reason":"end_turn"}"#,
        r#"{"content":[{"type":"text","text":"{\"translation\":\"trunc"}],"stop_reason":"max_tokens"}"#,
    ];
    for body in cases {
        assert_eq!(
            parse_for(body).await,
            Err(TranslationError::InvalidResponse),
            "body: {body}",
        );
    }
}

#[tokio::test]
async fn refusals_map_to_blocked() {
    for body in [
        r#"{"content":[],"stop_reason":"refusal"}"#,
        r#"{"content":[{"type":"text","text":"{\"translation\":\"no\"}"}],"stop_reason":"refusal"}"#,
    ] {
        assert_eq!(
            parse_for(body).await,
            Err(TranslationError::Blocked { message: None })
        );
    }
}
