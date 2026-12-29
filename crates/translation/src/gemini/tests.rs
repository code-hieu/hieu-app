use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use crate::{
    EndpointTemplate, TranslationError, TranslationRequest, TranslationResponse, TranslationService,
};

use super::{GeminiConfig, GeminiService, decode_gemini_error};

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

fn mock_endpoint(server: &mockito::Server) -> EndpointTemplate {
    EndpointTemplate::parse(&format!(
        "{}/v1beta/models/{{model}}:generateContent",
        server.url()
    ))
    .unwrap()
}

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
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-secret-header", HeaderValue::from_static("header-secret"));
    let config = GeminiConfig::new(endpoint(), "gemini-test")
        .with_api_key("secret")
        .with_extra_headers(extra_headers)
        .with_temperature(0.25)
        .with_max_output_tokens(1024);

    assert_eq!(
        config.extra_headers().get("x-secret-header").unwrap(),
        "header-secret"
    );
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

#[test]
fn request_body_contains_system_contents_and_generation_config() {
    let config = GeminiConfig::new(endpoint(), "gemini-model")
        .with_temperature(0.25)
        .with_max_output_tokens(1024);
    let service = GeminiService::new(config);
    let request = sample_request();
    let prompt = request.to_prompt();
    let body = service.request_body(&request);

    assert_eq!(
        serde_json::to_value(body).unwrap(),
        json!({
            "systemInstruction": {"parts": [{"text": prompt.system}]},
            "contents": [{"role": "user", "parts": [{"text": prompt.user}]}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "temperature": 0.25,
                "maxOutputTokens": 1024,
            },
        }),
    );
}

#[test]
fn request_body_omits_optional_generation_settings() {
    let config = GeminiConfig::new(endpoint(), "gemini-model").without_temperature();
    let service = GeminiService::new(config);
    let body = service.request_body(&sample_request());

    let value = serde_json::to_value(body).unwrap();
    assert_eq!(
        value["generationConfig"],
        json!({"responseMimeType": "application/json"})
    );
    assert_eq!(value["contents"].as_array().unwrap().len(), 1);
    assert_eq!(
        value["systemInstruction"]["parts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn send_posts_json_with_auth_headers_and_resolved_model_path() {
    let mut server = mockito::Server::new_async().await;
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-extra", HeaderValue::from_static("extra-value"));
    let config = GeminiConfig::new(mock_endpoint(&server), "gemini-model")
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers);
    let service = GeminiService::new(config);
    let body = service.request_body(&sample_request());

    let mock = server
        .mock("POST", "/v1beta/models/gemini-model:generateContent")
        .match_header("x-goog-api-key", "api-secret")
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

    let local_config = GeminiConfig::new(url.clone(), "gemini-model");
    let local_service = GeminiService::new(local_config);
    let body = local_service.request_body(&sample_request());
    let no_key = server
        .mock("POST", "/v1beta/models/gemini-model:generateContent")
        .match_header("x-goog-api-key", mockito::Matcher::Missing)
        .with_status(200)
        .with_body("{}")
        .create_async()
        .await;
    local_service.send(&body).await.unwrap();
    no_key.assert_async().await;

    let mut extra_headers = HeaderMap::new();
    extra_headers.insert(
        "x-goog-api-key",
        HeaderValue::from_static("explicit-secret"),
    );
    let override_config = GeminiConfig::new(url, "gemini-model")
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers);
    let override_service = GeminiService::new(override_config);
    let overridden = server
        .mock("POST", "/v1beta/models/gemini-model:generateContent")
        .match_header("x-goog-api-key", "explicit-secret")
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
    let mut config = GeminiConfig::new(url, "gemini-model").with_extra_headers(extra_headers);
    if let Some(api_key) = api_key {
        config = config.with_api_key(api_key);
    }
    let service = GeminiService::new(config);
    let request_body = service.request_body(&sample_request());
    let mut mock = server
        .mock("POST", "/v1beta/models/gemini-model:generateContent")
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
        HeaderValue::from_static("gemini-header-secret"),
    );
    extra_headers.insert(
        "X-Request-Token",
        HeaderValue::from_static("gemini-token-secret"),
    );
    extra_headers.insert("X-Title", HeaderValue::from_static("Reader"));

    let error = error_for_configured(
        401,
        &[],
        r#"{"error":{"code":401,"message":"Invalid key gemini-secret-key, header gemini-header-secret, token gemini-token-secret for Reader","status":"UNAUTHENTICATED"}}"#,
        Some("gemini-secret-key"),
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
        "gemini-secret-key",
        "gemini-header-secret",
        "gemini-token-secret",
    ] {
        assert!(!message.contains(secret), "leaked {secret:?}");
    }
}

async fn parse_for(body: &str) -> Result<TranslationResponse, TranslationError> {
    let mut server = mockito::Server::new_async().await;
    let url = mock_endpoint(&server);
    let service = GeminiService::new(GeminiConfig::new(url, "gemini-model"));
    let request_body = service.request_body(&sample_request());
    let mock = server
        .mock("POST", "/v1beta/models/gemini-model:generateContent")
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
    for status in [400, 404, 422] {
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
            r#"{"error":{"message":123,"code":400},"detail":"detail fallback"}"#,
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
async fn rejected_status_preserves_configuration_error_message() {
    let error = error_for(
        400,
        &[],
        r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[]}}"#,
    )
    .await;
    assert!(matches!(error, TranslationError::Rejected { .. }));
    assert_eq!(
        error.message(),
        Some("API key not valid. Please pass a valid API key.")
    );
}

#[tokio::test]
async fn rate_limits_and_server_errors_preserve_retry_after() {
    assert_eq!(
        error_for(429, &[("retry-after", "7")], "").await,
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(7)),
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
    assert_eq!(
        error_for(503, &[("retry-after", "12")], "").await,
        TranslationError::Unavailable {
            retry_after: Some(Duration::from_secs(12)),
            message: None
        }
    );
    assert_eq!(
        error_for(500, &[], "").await,
        TranslationError::Unavailable {
            retry_after: None,
            message: None
        }
    );
}

#[test]
fn decodes_gemini_error_messages() {
    assert_eq!(
        decode_gemini_error(
            r#" { "error": { "code": 404, "message": "models/gemini is not found", "status": "NOT_FOUND", "details": [{"@type": "type.googleapis.com/google.rpc.ErrorInfo"}] } } "#,
        ),
        Some("models/gemini is not found".to_owned()),
    );
    assert_eq!(
        decode_gemini_error(
            r#"{"error":{"message":"API key not valid","status":"INVALID_ARGUMENT"}}"#
        ),
        Some("API key not valid".to_owned()),
    );

    for body in [
        "",
        "not json",
        "null",
        "{}",
        r#"{"error":null}"#,
        r#"{"error":{}}"#,
        r#"{"error":{"message":123}}"#,
        r#"{"error":"not an object"}"#,
        r#"{"message":"top-level"}"#,
    ] {
        assert_eq!(decode_gemini_error(body), None, "{body}");
    }
}

#[tokio::test]
async fn other_errors_use_sanitized_and_truncated_provider_messages() {
    let error = error_for(
        418,
        &[],
        r#"{"error":{"code":418,"message":"  explicit provider message  ","status":"TEAPOT"}}"#,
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
async fn parses_text_parts_and_skips_thought_parts() {
    let body = json!({
        "promptFeedback": {"blockReason": "BLOCK_REASON_UNSPECIFIED"},
        "candidates": [{
            "content": {
                "role": "model",
                "parts": [
                    {"text": "ignored reasoning", "thought": true},
                    {"text": "{\"translation\":"},
                    {"text": "\"très joli 🌸\"}"},
                ],
            },
            "finishReason": "STOP",
        }],
    });
    let response = parse_for(&body.to_string()).await.unwrap();

    assert_eq!(response.translation, "très joli 🌸");
}

#[tokio::test]
async fn translates_end_to_end_through_the_service() {
    let mut server = mockito::Server::new_async().await;
    let config = GeminiConfig::new(mock_endpoint(&server), "gemini-model").with_api_key("secret");
    let service = GeminiService::new(config);
    let mock = server
        .mock("POST", "/v1beta/models/gemini-model:generateContent")
        .match_header("x-goog-api-key", "secret")
        .with_status(200)
        .with_body(
            json!({
                "candidates": [{
                    "content": {
                        "role": "model",
                        "parts": [{"text": "{\"translation\":\"joli\"}"}],
                    },
                    "finishReason": "STOP",
                }],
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
async fn blocked_prompts_and_safety_finish_reasons_map_to_blocked() {
    for body in [
        r#"{"promptFeedback":{"blockReason":"SAFETY"}}"#,
        r#"{"candidates":[{"finishReason":"SAFETY"}]}"#,
        r#"{"candidates":[{"finishReason":"RECITATION"}]}"#,
        r#"{"candidates":[{"finishReason":"BLOCKLIST"}]}"#,
        r#"{"candidates":[{"finishReason":"PROHIBITED_CONTENT"}]}"#,
        r#"{"candidates":[{"finishReason":"SPII"}]}"#,
        r#"{"candidates":[{"finishReason":"IMAGE_SAFETY"}]}"#,
        r#"{"candidates":[{"content":{"parts":[{"text":"{\"translation\":\"no\"}"}]},"finishReason":"SAFETY"}]}"#,
    ] {
        assert_eq!(
            parse_for(body).await,
            Err(TranslationError::Blocked { message: None }),
            "body: {body}"
        );
    }
}

#[tokio::test]
async fn malformed_and_truncated_responses_map_to_invalid_response() {
    let cases = [
        "not json",
        "{}",
        r#"{"candidates":[]}"#,
        r#"{"candidates":[{"finishReason":"MAX_TOKENS","content":{"parts":[{"text":"{\"translation\":\"joli\"}"}]}}]}"#,
        r#"{"candidates":[{"finishReason":"MALFORMED_FUNCTION_CALL"}]}"#,
        r#"{"candidates":[{"finishReason":"OTHER"}]}"#,
        r#"{"candidates":[{"finishReason":"STOP"}]}"#,
        r#"{"candidates":[{"finishReason":"STOP","content":{"parts":[]}}]}"#,
        r#"{"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":null}]}}]}"#,
        r#"{"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"not json"}]}}]}"#,
        r#"{"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"{\"translation\":\"   \"}"}]}}]}"#,
        r#"{"candidates":"oops"}"#,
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
async fn connection_failures_map_to_network_errors() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        drop(stream);
    });
    let url = EndpointTemplate::parse(&format!(
        "http://{addr}/v1beta/models/{{model}}:generateContent"
    ))
    .unwrap();
    let service = GeminiService::new(GeminiConfig::new(url, "gemini-model"));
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
    let url = EndpointTemplate::parse(&format!(
        "http://{addr}/v1beta/models/{{model}}:generateContent"
    ))
    .unwrap();
    let config = GeminiConfig::new(url, "gemini-model");
    let body = GeminiService::new(config.clone()).request_body(&sample_request());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(50))
        .build()
        .unwrap();
    let service = GeminiService { client, config };

    let result = service.send(&body).await;

    assert!(matches!(result, Err(TranslationError::Timeout)));
    server.join().unwrap();
}
