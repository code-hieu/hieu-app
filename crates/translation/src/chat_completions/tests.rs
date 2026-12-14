use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use crate::{TranslationError, TranslationRequest, TranslationResponse, TranslationService};

use super::{ChatCompletionsConfig, ChatCompletionsService, parse_retry_after};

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
    let url = format!("http://{addr}/v1/chat/completions")
        .parse()
        .unwrap();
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
    let mut server = mockito::Server::new_async().await;
    let url = format!("{}/v1/chat/completions", server.url())
        .parse()
        .unwrap();
    let service = ChatCompletionsService::new(ChatCompletionsConfig::new(url, "custom-model"));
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
async fn authentication_and_rejected_statuses_map_to_their_errors() {
    for status in [401, 403] {
        assert_eq!(
            error_for(status, &[], "").await,
            TranslationError::Authentication
        );
    }
    for status in [400, 404, 422] {
        assert_eq!(error_for(status, &[], "").await, TranslationError::Rejected);
    }
}

#[tokio::test]
async fn rate_limits_use_the_retry_after_header_when_present() {
    assert_eq!(
        error_for(429, &[("retry-after", "7")], "").await,
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(7)),
        }
    );
    assert_eq!(
        error_for(429, &[], "").await,
        TranslationError::RateLimited { retry_after: None }
    );
    assert_eq!(
        error_for(429, &[("retry-after", "not seconds")], "").await,
        TranslationError::RateLimited { retry_after: None }
    );
}

#[tokio::test]
async fn rate_limits_accept_http_date_retry_after_values() {
    let now = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let future = now + Duration::from_secs(12);
    let header = httpdate::fmt_http_date(future);
    assert_eq!(
        parse_retry_after(&header, now),
        Some(Duration::from_secs(12))
    );
    assert_eq!(
        parse_retry_after(&httpdate::fmt_http_date(now - Duration::from_secs(5)), now),
        Some(Duration::ZERO)
    );
    assert_eq!(parse_retry_after("invalid", now), None);

    let live_header =
        httpdate::fmt_http_date(std::time::SystemTime::now() + Duration::from_secs(10));
    let error = error_for(429, &[("retry-after", &live_header)], "").await;
    assert!(matches!(
        error,
        TranslationError::RateLimited {
            retry_after: Some(delay),
        } if delay >= Duration::from_secs(9) && delay <= Duration::from_secs(10)
    ));
}

#[tokio::test]
async fn server_errors_map_to_unavailable_with_retry_after_when_present() {
    for status in [500, 502, 599] {
        assert_eq!(
            error_for(status, &[], "").await,
            TranslationError::Unavailable { retry_after: None }
        );
    }
    assert_eq!(
        error_for(503, &[("retry-after", "12")], "").await,
        TranslationError::Unavailable {
            retry_after: Some(Duration::from_secs(12)),
        }
    );
    assert_eq!(
        error_for(503, &[("retry-after", "invalid")], "").await,
        TranslationError::Unavailable { retry_after: None }
    );
}

#[tokio::test]
async fn other_errors_use_sanitized_and_truncated_provider_messages() {
    assert_eq!(
        error_for(
            418,
            &[],
            r#"{"error":{"message":"  explicit provider message  ","type":"token"}}"#,
        )
        .await,
        TranslationError::Provider("explicit provider message".to_owned()),
    );
    assert_eq!(
        error_for(418, &[], "  plain text error  ").await,
        TranslationError::Provider("plain text error".to_owned()),
    );
    assert_eq!(
        error_for(418, &[], "   ").await,
        TranslationError::Provider("HTTP 418".to_owned()),
    );

    let long_body = "x".repeat(250);
    let TranslationError::Provider(message) = error_for(418, &[], &long_body).await else {
        panic!("expected a provider error");
    };
    assert_eq!(message.chars().count(), 201);
    assert!(message.ends_with('…'));
    assert!(message.starts_with(&"x".repeat(200)));
}

#[tokio::test]
async fn successful_statuses_pass_through() {
    let mut server = mockito::Server::new_async().await;
    let url = format!("{}/v1/chat/completions", server.url())
        .parse()
        .unwrap();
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
    let url = format!("{}/v1/chat/completions", server.url())
        .parse()
        .unwrap();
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
    let url = format!("{}/v1/chat/completions", server.url())
        .parse()
        .unwrap();
    let mut config = ChatCompletionsConfig::new(url, "custom-model");
    config.api_key = Some("secret".to_owned());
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
        assert_eq!(parse_for(body).await, Err(TranslationError::Blocked));
    }
}

#[tokio::test]
async fn strips_a_markdown_fence_around_the_translated_json() {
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
        let body = json!({
            "choices": [{
                "message": {"content": content},
                "finish_reason": "stop",
            }],
        });
        let response = parse_for(&body.to_string()).await.unwrap();
        assert_eq!(response.translation, "joli", "content: {content:?}");
    }
}

#[tokio::test]
async fn empty_translations_are_invalid_responses() {
    for translation in ["", "   ", "\n\t"] {
        let body = json!({
            "choices": [{
                "message": {"content": json!({"translation": translation}).to_string()},
                "finish_reason": "stop",
            }],
        });
        assert_eq!(
            parse_for(&body.to_string()).await,
            Err(TranslationError::InvalidResponse),
            "translation: {translation:?}",
        );
    }
}

#[tokio::test]
async fn malformed_or_unclosed_fences_are_invalid_responses() {
    for content in [
        "```json\n{\"translation\":\"joli\"}",
        "```json\nnot json\n```",
        "```",
        "{\"translation\":\"joli\"}\n```",
    ] {
        let body = json!({
            "choices": [{
                "message": {"content": content},
                "finish_reason": "stop",
            }],
        });
        assert_eq!(
            parse_for(&body.to_string()).await,
            Err(TranslationError::InvalidResponse),
            "content: {content:?}",
        );
    }
}
