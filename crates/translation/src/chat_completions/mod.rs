use std::fmt;

use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};

use crate::endpoint::EndpointTemplate;
use crate::http::{
    decode_provider_message, fallback_provider_message, map_reqwest_error, read_error_body,
    retry_after, sensitive_values,
};
use crate::response::parse_translation_json;
use crate::{
    REQUEST_TIMEOUT, TranslationError, TranslationFuture, TranslationRequest, TranslationResponse,
    TranslationService,
};

#[cfg(test)]
mod tests;

/// Configuration for an OpenAI-compatible chat-completions endpoint.
#[derive(Clone)]
pub struct ChatCompletionsConfig {
    endpoint: EndpointTemplate,
    model: String,
    api_key: Option<String>,
    extra_headers: HeaderMap,
    temperature: Option<f32>,
}

impl ChatCompletionsConfig {
    pub fn new(endpoint: EndpointTemplate, model: impl Into<String>) -> Self {
        Self {
            endpoint,
            model: model.into(),
            api_key: None,
            extra_headers: HeaderMap::new(),
            temperature: Some(0.0),
        }
    }

    pub fn with_api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    pub fn with_extra_headers(mut self, extra_headers: HeaderMap) -> Self {
        self.extra_headers = extra_headers;
        self
    }

    pub fn with_temperature(mut self, temperature: f32) -> Self {
        self.temperature = Some(temperature);
        self
    }

    pub fn without_temperature(mut self) -> Self {
        self.temperature = None;
        self
    }

    pub fn endpoint(&self) -> &EndpointTemplate {
        &self.endpoint
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    pub fn extra_headers(&self) -> &HeaderMap {
        &self.extra_headers
    }

    pub(crate) fn sensitive_values(&self) -> Vec<&str> {
        sensitive_values(self.api_key.as_deref(), &self.extra_headers)
    }

    pub fn temperature(&self) -> Option<f32> {
        self.temperature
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

#[derive(Deserialize)]
struct ChatCompletionsErrorEnvelope {
    #[serde(default)]
    error: Option<ChatCompletionsError>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ChatCompletionsError {
    Object(ChatCompletionsErrorDetails),
    Message(String),
}

#[derive(Deserialize)]
struct ChatCompletionsErrorDetails {
    #[serde(default)]
    message: Option<String>,
}

fn decode_chat_completions_error(body: &str) -> Option<String> {
    let envelope: ChatCompletionsErrorEnvelope = serde_json::from_str(body).ok()?;
    match envelope.error? {
        ChatCompletionsError::Object(details) => details.message,
        ChatCompletionsError::Message(message) => Some(message),
    }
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
        let endpoint = self.config.endpoint.resolve(&self.config.model);
        let mut builder = self.client.post(endpoint).json(body);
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

        let retry_after = retry_after(&response);
        let body = read_error_body(response).await;
        let secrets = self.config.sensitive_values();
        let message = decode_provider_message(
            &body.body,
            body.content_type.as_deref(),
            decode_chat_completions_error(&body.body),
            &secrets,
        );
        let error = match body.status.as_u16() {
            401 | 403 => TranslationError::Authentication { message },
            400 | 404 | 422 => TranslationError::Rejected { message },
            429 => TranslationError::RateLimited {
                retry_after,
                message,
            },
            500..=599 => TranslationError::Unavailable {
                retry_after,
                message,
            },
            _ => TranslationError::Provider(
                message.unwrap_or_else(|| fallback_provider_message(body.status)),
            ),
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
            return Err(TranslationError::Blocked { message: None });
        }
        let content = choice
            .message
            .content
            .ok_or(TranslationError::InvalidResponse)?;
        parse_translation_json(&content)
    }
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
