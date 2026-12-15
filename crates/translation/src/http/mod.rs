use std::time::{Duration, SystemTime};

use reqwest::{
    StatusCode,
    header::{CONTENT_TYPE, RETRY_AFTER},
};

use crate::{ProviderMessage, TranslationError};

#[cfg(test)]
mod tests;

const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;
const MAX_PROVIDER_MESSAGE_CHARS: usize = 200;
const COMMON_SECRET_MARKERS: &[&str] = &[
    "Bearer ", "bearer ", "Basic ", "basic ", "AKIA", "ASIA", "sk-", "AIza",
];

#[allow(dead_code)] // Used once adapters read error bodies for all statuses.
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
#[allow(dead_code)] // Used once adapters read error bodies for all statuses.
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
    let message = sanitize_provider_message(&raw, secrets);
    (!message.as_str().is_empty()).then_some(message)
}

/// Sanitizes provider error text for plain-text display.
pub(crate) fn sanitize_provider_message(raw: &str, secrets: &[&str]) -> ProviderMessage {
    let mut secrets: Vec<&str> = secrets
        .iter()
        .copied()
        .filter(|secret| secret.chars().count() >= 4)
        .collect();
    secrets.sort_unstable_by_key(|secret| std::cmp::Reverse(secret.len()));

    let mut text = raw.to_owned();
    for secret in secrets {
        text = text.replace(secret, "[redacted]");
    }
    text = redact_common_tokens(&text);
    text = strip_ansi_escapes(&text);

    let mut cleaned = String::with_capacity(text.len());
    let mut pending_space = false;
    for character in text.chars() {
        if character.is_whitespace() {
            pending_space = !cleaned.is_empty();
        } else if character.is_control() || is_format_control(character) {
            continue;
        } else {
            if pending_space {
                cleaned.push(' ');
                pending_space = false;
            }
            cleaned.push(character);
        }
    }

    let mut characters = cleaned.chars();
    let mut truncated: String = characters
        .by_ref()
        .take(MAX_PROVIDER_MESSAGE_CHARS)
        .collect();
    if characters.next().is_some() {
        truncated.push('…');
    }
    ProviderMessage::from_sanitized(truncated)
}

/// Compatibility helper for statuses without typed provider decoding yet.
pub(crate) fn provider_error_message(status: StatusCode, body: &str) -> ProviderMessage {
    decode_provider_message(body, None, None, &[])
        .unwrap_or_else(|| ProviderMessage::from_sanitized(format!("HTTP {}", status.as_u16())))
}

fn redact_common_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((position, marker_len)) = find_next_secret_marker(rest) {
        output.push_str(&rest[..position]);
        let after_marker = &rest[position + marker_len..];
        let token_len = after_marker
            .char_indices()
            .take_while(|&(_, character)| {
                !character.is_whitespace()
                    && !matches!(character, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
            })
            .map(|(index, character)| index + character.len_utf8())
            .last()
            .unwrap_or(0);
        output.push_str("[redacted]");
        rest = &after_marker[token_len..];
    }
    output.push_str(rest);
    output
}

fn find_next_secret_marker(text: &str) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for marker in COMMON_SECRET_MARKERS {
        if let Some(position) = find_valid_marker(text, marker)
            && best.is_none_or(|(best_position, _)| position < best_position)
        {
            best = Some((position, marker.len()));
        }
    }
    best
}

fn find_valid_marker(text: &str, marker: &str) -> Option<usize> {
    let mut search_start = 0;
    while let Some(relative) = text[search_start..].find(marker) {
        let position = search_start + relative;
        let boundary = text[..position]
            .chars()
            .next_back()
            .is_none_or(|character| {
                !character.is_alphanumeric() && character != '_' && character != '-'
            });
        if boundary {
            return Some(position);
        }
        search_start = position + marker.len();
    }
    None
}

fn strip_ansi_escapes(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            output.push(character);
            continue;
        }
        match characters.peek().copied() {
            Some('[') => {
                characters.next();
                for next in characters.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                characters.next();
                while let Some(next) = characters.next() {
                    if next == '\u{07}' {
                        break;
                    }
                    if next == '\u{1b}' && characters.peek() == Some(&'\\') {
                        characters.next();
                        break;
                    }
                }
            }
            Some(_) => {
                characters.next();
            }
            None => {}
        }
    }
    output
}

fn is_format_control(character: char) -> bool {
    matches!(
        character,
        '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
    )
}
