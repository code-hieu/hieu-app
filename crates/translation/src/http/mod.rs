use std::time::{Duration, SystemTime};

use reqwest::header::RETRY_AFTER;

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
