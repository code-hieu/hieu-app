use std::time::{Duration, SystemTime};

use reqwest::{StatusCode, header::RETRY_AFTER};

use crate::TranslationError;

#[cfg(test)]
mod tests;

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

/// Extracts and truncates an error message from a provider error response body.
pub(crate) fn provider_error_message(status: StatusCode, body: &str) -> String {
    let message = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            value
                .get("error")?
                .get("message")?
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.to_owned());
    let message = message.trim();
    if message.is_empty() {
        return format!("HTTP {}", status.as_u16());
    }

    const MAX_CHARS: usize = 200;
    let mut chars = message.chars();
    let mut truncated: String = chars.by_ref().take(MAX_CHARS).collect();
    if chars.next().is_some() {
        truncated.push('…');
    }
    truncated
}
