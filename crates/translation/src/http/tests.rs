use std::time::{Duration, UNIX_EPOCH};

use proptest::prelude::*;
use reqwest::header::{HeaderMap, HeaderValue};
use serde_json::json;

use super::{
    MAX_ERROR_BODY_BYTES, extract_generic_error_message, parse_retry_after, read_error_body,
    sensitive_values,
};

#[test]
fn parses_retry_after_seconds_and_invalid_values() {
    let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);

    assert_eq!(parse_retry_after("7", now), Some(Duration::from_secs(7)));
    assert_eq!(parse_retry_after(" 7 ", now), Some(Duration::from_secs(7)));
    assert_eq!(parse_retry_after("invalid", now), None);
    assert_eq!(parse_retry_after("", now), None);
}

#[test]
fn parses_retry_after_http_dates_relative_to_now() {
    let now = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let future = httpdate::fmt_http_date(now + Duration::from_secs(12));
    let past = httpdate::fmt_http_date(now - Duration::from_secs(5));

    assert_eq!(
        parse_retry_after(&future, now),
        Some(Duration::from_secs(12))
    );
    assert_eq!(parse_retry_after(&past, now), Some(Duration::ZERO));
}

#[tokio::test]
async fn reads_error_bodies_up_to_the_byte_limit() {
    let mut server = mockito::Server::new_async().await;
    let body = "x".repeat(MAX_ERROR_BODY_BYTES + 1024);
    let mock = server
        .mock("GET", "/error")
        .with_status(502)
        .with_header("content-type", "application/json; charset=utf-8")
        .with_body(body)
        .create_async()
        .await;

    let response = reqwest::Client::new()
        .get(format!("{}/error", server.url()))
        .send()
        .await
        .unwrap();
    let error_body = read_error_body(response).await;

    assert_eq!(error_body.status, reqwest::StatusCode::BAD_GATEWAY);
    assert_eq!(
        error_body.content_type.as_deref(),
        Some("application/json; charset=utf-8")
    );
    assert_eq!(error_body.body.len(), MAX_ERROR_BODY_BYTES);
    assert!(error_body.body.bytes().all(|byte| byte == b'x'));
    mock.assert_async().await;
}

#[tokio::test]
async fn reads_error_bodies_above_mutated_byte_limit_constants() {
    let mut server = mockito::Server::new_async().await;
    let body = "x".repeat(4 * 1024);
    let mock = server
        .mock("GET", "/error")
        .with_status(502)
        .with_body(&body)
        .create_async()
        .await;

    let response = reqwest::Client::new()
        .get(format!("{}/error", server.url()))
        .send()
        .await
        .unwrap();
    let error_body = read_error_body(response).await;

    assert_eq!(error_body.body, body);
    mock.assert_async().await;
}

#[test]
fn collects_configured_sensitive_values() {
    let mut headers = HeaderMap::new();
    headers.insert(
        "Authorization",
        HeaderValue::from_static("Bearer header-token"),
    );
    headers.insert(
        "Proxy-Authorization",
        HeaderValue::from_static("Basic proxy-secret"),
    );
    headers.insert("X-API-Key", HeaderValue::from_static("x-api-key-secret"));
    headers.insert(
        "X-Goog-Api-Key",
        HeaderValue::from_static("goog-key-secret"),
    );
    headers.insert(
        "X-Custom-Auth",
        HeaderValue::from_static("custom-auth-secret"),
    );
    headers.insert(
        "X-Session-Token",
        HeaderValue::from_static("session-token-secret"),
    );
    headers.insert("X-Client-Secret", HeaderValue::from_static("client-secret"));
    headers.insert(
        "X-Credential-Id",
        HeaderValue::from_static("credential-secret"),
    );
    headers.insert("X-Binary-Key", HeaderValue::from_bytes(&[0xff]).unwrap());
    headers.insert(
        "HTTP-Referer",
        HeaderValue::from_static("https://example.com"),
    );
    headers.insert("X-Title", HeaderValue::from_static("Hieu"));
    headers.insert("OpenAI-Organization", HeaderValue::from_static("org-123"));

    let values = sensitive_values(Some("configured-api-key"), &headers);
    for expected in [
        "configured-api-key",
        "Bearer header-token",
        "Basic proxy-secret",
        "x-api-key-secret",
        "goog-key-secret",
        "custom-auth-secret",
        "session-token-secret",
        "client-secret",
        "credential-secret",
    ] {
        assert!(values.contains(&expected), "missing {expected:?}");
    }
    for omitted in ["https://example.com", "Hieu", "org-123"] {
        assert!(!values.contains(&omitted), "unexpected {omitted:?}");
    }
    assert_eq!(values.len(), 9);
    assert_eq!(sensitive_values(None, &headers).len(), 8);
}

proptest! {
    #[test]
    fn extracts_known_json_error_shapes(message in any::<String>()) {
        let bodies = [
            json!({"error": {"message": message.clone()}}),
            json!({"error": message.clone()}),
            json!({"message": message.clone()}),
            json!({"detail": message.clone()}),
        ];
        for body in bodies {
            let body = format!(" \n\t{}\r\n", body);
            prop_assert_eq!(
                extract_generic_error_message(&body, None),
                Some(message.clone()),
            );
        }
    }

    #[test]
    fn prefers_structured_message_fields(
        error_message in any::<String>(),
        error_type in any::<String>(),
        error_string in any::<String>(),
        top_message in any::<String>(),
        detail in any::<String>(),
    ) {
        let nested = json!({
            "error": {"message": error_message.clone(), "type": error_type},
            "message": top_message.clone(),
            "detail": detail.clone(),
        });
        prop_assert_eq!(
            extract_generic_error_message(&nested.to_string(), None),
            Some(error_message),
        );

        let string_error = json!({
            "error": error_string.clone(),
            "message": top_message.clone(),
            "detail": detail,
        });
        prop_assert_eq!(
            extract_generic_error_message(&string_error.to_string(), None),
            Some(error_string),
        );

        let top_level = json!({
            "error": {"type": error_type},
            "message": top_message.clone(),
        });
        prop_assert_eq!(
            extract_generic_error_message(&top_level.to_string(), None),
            Some(top_message),
        );
    }

    #[test]
    fn ignores_unrecognized_json_shapes(
        text in any::<String>(),
        number in any::<i64>(),
    ) {
        let bodies = [
            json!(text.clone()),
            json!([text.clone()]),
            json!({"unexpected": text.clone(), "code": number}),
            json!({"error": {"message": number, "type": text.clone()}}),
            json!({"error": [], "message": number, "detail": number}),
        ];
        for body in bodies {
            prop_assert_eq!(
                extract_generic_error_message(&body.to_string(), Some("application/json")),
                None,
            );
        }
    }

    #[test]
    fn extracts_trimmed_plain_text_without_markup(
        text in any::<String>(),
        leading in proptest::sample::select(vec!["", " ", "\n\t"]),
        trailing in proptest::sample::select(vec!["", " ", "\r\n"]),
        content_type in proptest::sample::select(vec![
            None,
            Some("text/plain"),
            Some("text/plain; charset=utf-8"),
        ]),
    ) {
        let body = format!("{leading}plain: {text}{trailing}");
        if text.contains('\0') {
            prop_assert_eq!(extract_generic_error_message(&body, content_type), None);
        } else {
            prop_assert_eq!(
                extract_generic_error_message(&body, content_type),
                Some(body.trim().to_owned()),
            );
        }
    }

    #[test]
    fn rejects_markup_binary_and_blank_bodies(
        text in any::<String>(),
        blank in proptest::collection::vec(
            proptest::sample::select(vec![" ", "\t", "\n", "\r", "\u{3000}", "\u{00a0}"]),
            0..=16,
        ).prop_map(|parts| parts.concat()),
    ) {
        let plain = format!("plain {text}");
        for content_type in [
            "text/html",
            "TEXT/HTML; charset=utf-8",
            "application/xhtml+xml",
            "application/xml",
            "text/xml",
        ] {
            prop_assert_eq!(
                extract_generic_error_message(&plain, Some(content_type)),
                None,
            );
        }
        prop_assert_eq!(
            extract_generic_error_message(&format!("<{text}"), None),
            None,
        );
        prop_assert_eq!(
            extract_generic_error_message(&format!("plain\0{text}"), Some("text/plain")),
            None,
        );
        prop_assert_eq!(extract_generic_error_message(&blank, None), None);
        prop_assert_eq!(
            extract_generic_error_message(&blank, Some("text/plain")),
            None,
        );
    }
}
