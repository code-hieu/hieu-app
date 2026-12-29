use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use crate::{
    EndpointTemplate, TranslationError, TranslationRequest, TranslationResponse, TranslationService,
};

use super::{ChatCompletionsConfig, ChatCompletionsService, decode_chat_completions_error};

fn endpoint() -> EndpointTemplate {
    EndpointTemplate::parse("https://api.openai.com/v1/chat/completions").unwrap()
}

fn mock_endpoint(server: &mockito::Server) -> EndpointTemplate {
    EndpointTemplate::parse(&format!("{}/v1/chat/completions", server.url())).unwrap()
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

    assert_eq!(config.endpoint(), &endpoint());
    assert_eq!(config.model(), "gpt-4o-mini");
    assert_eq!(config.api_key, None);
    assert!(config.extra_headers().is_empty());
    assert_eq!(config.temperature(), Some(0.0));
    assert_eq!(config.without_temperature().temperature(), None);
}

#[test]
fn debug_redacts_secrets_and_header_values() {
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-secret-header", HeaderValue::from_static("header-secret"));
    let config = ChatCompletionsConfig::new(endpoint(), "model")
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers)
        .with_temperature(0.2);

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
    assert_eq!(service.config().endpoint(), &endpoint());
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
    let config = ChatCompletionsConfig::new(endpoint(), "custom-model").with_temperature(0.25);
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
    let config = ChatCompletionsConfig::new(endpoint(), "custom-model").without_temperature();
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
    let mut extra_headers = HeaderMap::new();
    extra_headers.insert("x-extra", HeaderValue::from_static("extra-value"));
    let config = ChatCompletionsConfig::new(mock_endpoint(&server), "custom-model")
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers);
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
    let url = mock_endpoint(&server);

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

    let mut extra_headers = HeaderMap::new();
    extra_headers.insert(
        reqwest::header::AUTHORIZATION,
        HeaderValue::from_static("Bearer explicit-secret"),
    );
    let override_config = ChatCompletionsConfig::new(url, "custom-model")
        .with_api_key("api-secret")
        .with_extra_headers(extra_headers);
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
async fn resolves_model_placeholders_in_the_endpoint_before_sending() {
    let mut server = mockito::Server::new_async().await;
    let url = EndpointTemplate::parse(&format!(
        "{}/v1/models/{{model}}/chat/completions",
        server.url()
    ))
    .unwrap();
    let service = ChatCompletionsService::new(ChatCompletionsConfig::new(url, "custom-model"));
    let body = service.request_body(&sample_request());
    let mock = server
        .mock("POST", "/v1/models/custom-model/chat/completions")
        .match_body(mockito::Matcher::Json(serde_json::to_value(&body).unwrap()))
        .with_status(200)
        .with_body("{}")
        .expect(1)
        .create_async()
        .await;

    service.send(&body).await.unwrap();

    mock.assert_async().await;
}

#[tokio::test]
async fn connection_failures_map_to_network_errors() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        drop(stream);
    });
    let url = EndpointTemplate::parse(&format!("http://{addr}/v1/chat/completions")).unwrap();
    let service = ChatCompletionsService::new(ChatCompletionsConfig::new(url, "custom-model"));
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
    let url = EndpointTemplate::parse(&format!("http://{addr}/v1/chat/completions")).unwrap();
    let config = ChatCompletionsConfig::new(url, "custom-model");
    let body = ChatCompletionsService::new(config.clone()).request_body(&sample_request());
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(50))
        .build()
        .unwrap();
    let service = ChatCompletionsService { client, config };

    let result = service.send(&body).await;

    assert!(matches!(result, Err(TranslationError::Timeout)));
    server.join().unwrap();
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
        ChatCompletionsConfig::new(url, "custom-model").with_extra_headers(extra_headers);
    if let Some(api_key) = api_key {
        config = config.with_api_key(api_key);
    }
    let service = ChatCompletionsService::new(config);
    let request_body = service.request_body(&sample_request());
    let mut mock = server
        .mock("POST", "/v1/chat/completions")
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
        HeaderValue::from_static("chat-header-secret"),
    );
    extra_headers.insert(
        "X-Request-Token",
        HeaderValue::from_static("chat-token-secret"),
    );
    extra_headers.insert(
        "HTTP-Referer",
        HeaderValue::from_static("https://reader.example"),
    );

    let error = error_for_configured(
        401,
        &[],
        r#"{"error":{"message":"Invalid key chat-secret-key, header chat-header-secret, token chat-token-secret at https://reader.example","type":"authentication_error"}}"#,
        Some("chat-secret-key"),
        extra_headers,
    )
    .await;

    assert!(matches!(error, TranslationError::Authentication { .. }));
    assert_eq!(
        error.message(),
        Some(
            "Invalid key [redacted], header [redacted], token [redacted] at https://reader.example"
        )
    );
    let message = error.message().unwrap();
    for secret in ["chat-secret-key", "chat-header-secret", "chat-token-secret"] {
        assert!(!message.contains(secret), "leaked {secret:?}");
    }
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
            r#"{"error":{"message":123},"detail":"detail fallback"}"#,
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
        r#"{"error":{"message":"The model `missing-model` does not exist","type":"invalid_request_error","param":null,"code":"model_not_found"}}"#,
    )
    .await;
    assert!(matches!(error, TranslationError::Rejected { .. }));
    assert_eq!(
        error.message(),
        Some("The model `missing-model` does not exist")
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
    assert_eq!(
        error_for(429, &[("retry-after", "not seconds")], "").await,
        TranslationError::RateLimited {
            retry_after: None,
            message: None
        }
    );
}

#[tokio::test]
async fn rate_limits_accept_http_date_retry_after_headers() {
    let live_header =
        httpdate::fmt_http_date(std::time::SystemTime::now() + Duration::from_secs(60));
    let error = error_for(429, &[("retry-after", &live_header)], "").await;
    assert!(matches!(
        error,
        TranslationError::RateLimited {
            retry_after: Some(delay), message: None } if delay > Duration::from_secs(30) && delay <= Duration::from_secs(60)
    ));
}

#[tokio::test]
async fn server_errors_map_to_unavailable_with_retry_after_when_present() {
    for status in [500, 502, 599] {
        assert_eq!(
            error_for(status, &[], "").await,
            TranslationError::Unavailable {
                retry_after: None,
                message: None
            }
        );
    }
    assert_eq!(
        error_for(503, &[("retry-after", "12")], "").await,
        TranslationError::Unavailable {
            retry_after: Some(Duration::from_secs(12)),
            message: None
        }
    );
    assert_eq!(
        error_for(503, &[("retry-after", "invalid")], "").await,
        TranslationError::Unavailable {
            retry_after: None,
            message: None
        }
    );
}

#[test]
fn decodes_chat_completions_error_messages() {
    assert_eq!(
        decode_chat_completions_error(
            r#" { "error": { "message": "model not found", "type": "invalid_request_error", "param": null, "code": "model_not_found" } } "#,
        ),
        Some("model not found".to_owned()),
    );
    assert_eq!(
        decode_chat_completions_error(r#"{"error":"model not found"}"#),
        Some("model not found".to_owned()),
    );

    for body in [
        "",
        "not json",
        "null",
        "{}",
        r#"{"error":null}"#,
        r#"{"error":{}}"#,
        r#"{"error":{"message":123}}"#,
        r#"{"error":[]}"#,
        r#"{"message":"top-level"}"#,
    ] {
        assert_eq!(decode_chat_completions_error(body), None, "{body}");
    }
}

#[tokio::test]
async fn other_errors_use_sanitized_and_truncated_provider_messages() {
    for (body, expected) in [
        (
            r#"{"error":{"message":"  explicit provider message  ","type":"token"}}"#,
            "explicit provider message",
        ),
        ("  plain text error  ", "plain text error"),
        ("   ", "HTTP 418"),
    ] {
        let error = error_for(418, &[], body).await;
        assert!(matches!(error, TranslationError::Provider(_)));
        assert_eq!(error.message(), Some(expected));
    }

    let long_body = "x".repeat(250);
    let TranslationError::Provider(message) = error_for(418, &[], &long_body).await else {
        panic!("expected a provider error");
    };
    assert_eq!(message.as_str().chars().count(), 201);
    assert!(message.as_str().ends_with('…'));
    assert!(message.as_str().starts_with(&"x".repeat(200)));
}

#[tokio::test]
async fn successful_statuses_pass_through() {
    let mut server = mockito::Server::new_async().await;
    let url = mock_endpoint(&server);
    let service = ChatCompletionsService::new(ChatCompletionsConfig::new(url, "custom-model"));
    let request_body = service.request_body(&sample_request());
    let mock = server
        .mock("POST", "/v1/chat/completions")
        .with_status(200)
        .with_body("ok")
        .create_async()
        .await;

    let response = service.send(&request_body).await.unwrap();
    let response = service.check_status(response).await.unwrap();

    assert_eq!(response.status(), reqwest::StatusCode::OK);
    mock.assert_async().await;
}

async fn parse_for(body: &str) -> Result<TranslationResponse, TranslationError> {
    let mut server = mockito::Server::new_async().await;
    let url = mock_endpoint(&server);
    let service = ChatCompletionsService::new(ChatCompletionsConfig::new(url, "custom-model"));
    let request_body = service.request_body(&sample_request());
    let mock = server
        .mock("POST", "/v1/chat/completions")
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
async fn parses_chat_completion_content_into_a_translation_response() {
    let body = json!({
        "choices": [{
            "message": {"role": "assistant", "content": "{\"translation\":\"très joli 🌸\"}"},
            "finish_reason": "stop",
        }],
        "usage": {"total_tokens": 42},
    });
    let response = parse_for(&body.to_string()).await.unwrap();

    assert_eq!(response.translation, "très joli 🌸");
}

#[tokio::test]
async fn translates_end_to_end_through_the_service() {
    let mut server = mockito::Server::new_async().await;
    let config =
        ChatCompletionsConfig::new(mock_endpoint(&server), "custom-model").with_api_key("secret");
    let service = ChatCompletionsService::new(config);
    let mock = server
        .mock("POST", "/v1/chat/completions")
        .match_header("authorization", "Bearer secret")
        .with_status(200)
        .with_body(
            json!({
                "choices": [{
                    "message": {"content": "{\"translation\":\"joli\"}"},
                    "finish_reason": "stop",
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
async fn malformed_provider_responses_map_to_invalid_response() {
    let cases = [
        "not json",
        "{}",
        r#"{"choices":[]}"#,
        r#"{"choices":[{"message":{"content":null}}]}"#,
        r#"{"choices":[{"message":{"content":"not json"}}]}"#,
        r#"{"choices":[{"message":{"content":"{\"translation\":1}"}}]}"#,
        r#"{"choices":[{"message":{"content":"{\"translation\":\"ok\",\"extra\":true}"}}]}"#,
        r#"{"choices":[{"message":{"content":"{\"wrong\":\"ok\"}"}}]}"#,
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
async fn content_filters_and_refusals_map_to_blocked() {
    for body in [
        r#"{"choices":[{"message":{"content":null},"finish_reason":"content_filter"}]}"#,
        r#"{"choices":[{"message":{"content":null,"refusal":"I can't help with that."},"finish_reason":"stop"}]}"#,
    ] {
        assert_eq!(
            parse_for(body).await,
            Err(TranslationError::Blocked { message: None })
        );
    }
}
