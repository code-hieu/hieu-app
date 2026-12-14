use std::{
    fmt,
    time::{Duration, SystemTime},
};

use reqwest::{
    StatusCode, Url,
    header::{HeaderMap, RETRY_AFTER},
};
use serde::{Deserialize, Serialize};

use crate::{
    REQUEST_TIMEOUT, TranslationError, TranslationFuture, TranslationRequest, TranslationResponse,
    TranslationService,
};

#[cfg(test)]
mod tests;

/// Configuration for an OpenAI-compatible chat-completions endpoint.
#[derive(Clone)]
pub struct ChatCompletionsConfig {
    /// Full endpoint URL, including `/chat/completions`.
    pub endpoint: Url,
    /// Model identifier understood by the endpoint.
    pub model: String,
    /// Optional bearer token. `None` sends no `Authorization` header.
    pub api_key: Option<String>,
    /// Additional headers merged into every request.
    pub extra_headers: HeaderMap,
    /// Sampling temperature. `None` omits the field from the request.
    pub temperature: Option<f32>,
}

impl ChatCompletionsConfig {
    pub fn new(endpoint: Url, model: impl Into<String>) -> Self {
        Self {
            endpoint,
            model: model.into(),
            api_key: None,
            extra_headers: HeaderMap::new(),
            temperature: Some(0.0),
        }
    }
}

impl fmt::Debug for ChatCompletionsConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let api_key = self.api_key.as_ref().map(|_| "[redacted]");
        let header_names: Vec<_> = self.extra_headers.keys().collect();
        f.debug_struct("ChatCompletionsConfig")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("api_key", &api_key)
            .field("extra_headers", &header_names)
            .field("temperature", &self.temperature)
            .finish()
    }
}

#[derive(Serialize)]
struct ChatCompletionsBody {
    model: String,
    messages: Vec<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
}

#[derive(Serialize)]
struct ChatMessage {
    role: &'static str,
    content: String,
}

#[derive(Deserialize)]
struct ChatCompletionsResponse {
    choices: Vec<CompletionChoice>,
}

#[derive(Deserialize)]
struct CompletionChoice {
    message: CompletionMessage,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct CompletionMessage {
    content: Option<String>,
    #[serde(default)]
    refusal: Option<String>,
}

/// Service for endpoints exposing OpenAI-compatible chat completions.
pub struct ChatCompletionsService {
    client: reqwest::Client,
    config: ChatCompletionsConfig,
}

impl ChatCompletionsService {
    /// Creates a service whose HTTP client times out each request after
    /// [`REQUEST_TIMEOUT`]. Wrap it in [`crate::DeadlineService`] to bound
    /// retries too.
    pub fn new(config: ChatCompletionsConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to build HTTP client");
        Self { client, config }
    }

    pub fn config(&self) -> &ChatCompletionsConfig {
        &self.config
    }

    fn request_body(&self, request: &TranslationRequest) -> ChatCompletionsBody {
        let prompt = request.to_prompt();
        ChatCompletionsBody {
            model: self.config.model.clone(),
            messages: vec![
                ChatMessage {
                    role: "system",
                    content: prompt.system.to_owned(),
                },
                ChatMessage {
                    role: "user",
                    content: prompt.user,
                },
            ],
            temperature: self.config.temperature,
        }
    }

    async fn send(
        &self,
        body: &ChatCompletionsBody,
    ) -> Result<reqwest::Response, TranslationError> {
        let mut builder = self.client.post(self.config.endpoint.clone()).json(body);
        if let Some(api_key) = self.config.api_key.as_deref()
            && !self
                .config
                .extra_headers
                .contains_key(reqwest::header::AUTHORIZATION)
        {
            builder = builder.bearer_auth(api_key);
        }
        builder
            .headers(self.config.extra_headers.clone())
            .send()
            .await
            .map_err(map_reqwest_error)
    }

    async fn check_status(
        &self,
        response: reqwest::Response,
    ) -> Result<reqwest::Response, TranslationError> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }

        let error = match status.as_u16() {
            401 | 403 => TranslationError::Authentication,
            400 | 404 | 422 => TranslationError::Rejected,
            429 => TranslationError::RateLimited {
                retry_after: retry_after(&response),
            },
            500..=599 => TranslationError::Unavailable {
                retry_after: retry_after(&response),
            },
            _ => {
                let body = response.text().await.unwrap_or_default();
                TranslationError::Provider(provider_message(status, &body))
            }
        };
        Err(error)
    }

    async fn parse_response(
        &self,
        response: reqwest::Response,
    ) -> Result<TranslationResponse, TranslationError> {
        let body = response.text().await.map_err(map_reqwest_error)?;
        let response: ChatCompletionsResponse =
            serde_json::from_str(&body).map_err(|_| TranslationError::InvalidResponse)?;
        let choice = response
            .choices
            .into_iter()
            .next()
            .ok_or(TranslationError::InvalidResponse)?;
        let filtered = choice.finish_reason.as_deref() == Some("content_filter")
            || choice
                .message
                .refusal
                .as_deref()
                .is_some_and(|refusal| !refusal.trim().is_empty());
        if filtered {
            return Err(TranslationError::Blocked);
        }
        let content = choice
            .message
            .content
            .ok_or(TranslationError::InvalidResponse)?;
        let content = strip_markdown_fence(&content);
        let response: TranslationResponse =
            serde_json::from_str(content).map_err(|_| TranslationError::InvalidResponse)?;
        if response.translation.trim().is_empty() {
            return Err(TranslationError::InvalidResponse);
        }
        Ok(response)
    }
}

fn strip_markdown_fence(content: &str) -> &str {
    let trimmed = content.trim();
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    let Some(rest) = rest.trim_end().strip_suffix("```") else {
        return trimmed;
    };
    let rest = rest.trim();
    if rest.starts_with('{') {
        return rest;
    }
    if let Some((label, body)) = rest.split_once(char::is_whitespace)
        && is_fence_label(label)
    {
        return body.trim();
    }
    if let Some(brace) = rest.find('{')
        && is_fence_label(&rest[..brace])
    {
        return &rest[brace..];
    }
    rest
}

fn is_fence_label(label: &str) -> bool {
    label.starts_with(|character: char| character.is_ascii_alphabetic())
        && label.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '+')
        })
}

fn map_reqwest_error(error: reqwest::Error) -> TranslationError {
    if error.is_timeout() {
        TranslationError::Timeout
    } else {
        TranslationError::Network
    }
}

fn retry_after(response: &reqwest::Response) -> Option<Duration> {
    let value = response.headers().get(RETRY_AFTER)?.to_str().ok()?;
    parse_retry_after(value, SystemTime::now())
}

fn parse_retry_after(value: &str, now: SystemTime) -> Option<Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<u64>() {
        return Some(Duration::from_secs(seconds));
    }
    let date = httpdate::parse_http_date(value).ok()?;
    Some(date.duration_since(now).unwrap_or(Duration::ZERO))
}

fn provider_message(status: StatusCode, body: &str) -> String {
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

impl TranslationService for ChatCompletionsService {
    fn provider(&self) -> &str {
        "openai-chat-completions"
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            let body = self.request_body(request);
            let response = self.send(&body).await?;
            let response = self.check_status(response).await?;
            self.parse_response(response).await
        })
    }
}
