use std::time::{Duration, SystemTime};

use reqwest::{
    StatusCode,
    header::{CONTENT_TYPE, RETRY_AFTER},
};

use crate::{ProviderMessage, TranslationError};

#[cfg(test)]
mod tests;

const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;

pub(crate) struct ErrorResponseBody {
    pub(crate) status: StatusCode,
    pub(crate) content_type: Option<String>,
    pub(crate) body: String,
}

/// Maps transport failures to the shared timeout or network error.
pub(crate) fn map_reqwest_error(error: reqwest::Error) -> TranslationError {
    if error.is_timeout() {
        TranslationError::Timeout
    } else {
        TranslationError::Network
    }
}

/// Reads `Retry-After` as seconds or an HTTP-date relative to now.
pub(crate) fn retry_after(response: &reqwest::Response) -> Option<Duration> {
    let value = response.headers().get(RETRY_AFTER)?.to_str().ok()?;
    parse_retry_after(value, SystemTime::now())
}

/// Parses a `Retry-After` value against the supplied current time.
pub(crate) fn parse_retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let date = httpdate::parse_http_date(value).ok()?;
    Some(date.duration_since(now).unwrap_or(Duration::ZERO))
}

/// Reads a bounded error response body without consuming unbounded data.
pub(crate) async fn read_error_body(mut response: reqwest::Response) -> ErrorResponseBody {
    let status = response.status();
    let content_type = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let mut bytes = Vec::new();
    while bytes.len() < MAX_ERROR_BODY_BYTES {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                let remaining = MAX_ERROR_BODY_BYTES - bytes.len();
                let take = chunk.len().min(remaining);
                bytes.extend_from_slice(&chunk[..take]);
                if take < chunk.len() || bytes.len() >= MAX_ERROR_BODY_BYTES {
                    break;
                }
            }
            Ok(None) | Err(_) => break,
        }
    }
    ErrorResponseBody {
        status,
        content_type,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

/// Extracts a message from common JSON error shapes or a plain-text body.
pub(crate) fn extract_generic_error_message(
    body: &str,
    content_type: Option<&str>,
) -> Option<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        return json_error_message(&value).map(str::to_owned);
    }

    if is_markup_content_type(content_type) || trimmed.starts_with('<') || trimmed.contains('\0') {
        return None;
    }
    Some(trimmed.to_owned())
}

fn json_error_message(value: &serde_json::Value) -> Option<&str> {
    if let Some(error) = value.get("error") {
        if let Some(message) = error.get("message").and_then(serde_json::Value::as_str) {
            return Some(message);
        }
        if let Some(message) = error.as_str() {
            return Some(message);
        }
    }
    for key in ["message", "detail"] {
        if let Some(message) = value.get(key).and_then(serde_json::Value::as_str) {
            return Some(message);
        }
    }
    None
}

fn is_markup_content_type(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|value| {
        let value = value.to_ascii_lowercase();
        value.starts_with("text/html")
            || value.starts_with("application/xhtml")
            || value.contains("xml")
    })
}

/// Decodes an optional provider-specific message, falls back to common shapes,
/// and sanitizes the result.
pub(crate) fn decode_provider_message(
    body: &str,
    content_type: Option<&str>,
    decoded: Option<String>,
    secrets: &[&str],
) -> Option<ProviderMessage> {
    let raw = decoded.or_else(|| extract_generic_error_message(body, content_type))?;
    let message = ProviderMessage::sanitize(&raw, secrets);
    (!message.as_str().is_empty()).then_some(message)
}

/// Returns the fallback message for an unclassified unsuccessful response.
pub(crate) fn fallback_provider_message(status: StatusCode) -> ProviderMessage {
    ProviderMessage::sanitize(&format!("HTTP {}", status.as_u16()), &[])
}

/// Collects configured values that must be redacted from provider messages.
pub(crate) fn sensitive_values<'a>(
    api_key: Option<&'a str>,
    extra_headers: &'a reqwest::header::HeaderMap,
) -> Vec<&'a str> {
    let mut values = Vec::new();
    if let Some(api_key) = api_key {
        values.push(api_key);
    }
    for (name, value) in extra_headers {
        let name = name.as_str();
        let sensitive = ["auth", "key", "token", "secret", "credential"]
            .iter()
            .any(|part| name.contains(part));
        if sensitive && let Ok(value) = value.to_str() {
            values.push(value);
        }
    }
    values
}
