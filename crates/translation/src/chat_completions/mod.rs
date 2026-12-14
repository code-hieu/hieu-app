use std::fmt;

use reqwest::{Url, header::HeaderMap};
use serde::Serialize;

use crate::{TranslationError, TranslationFuture, TranslationRequest, TranslationService};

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

/// Service for endpoints exposing OpenAI-compatible chat completions.
pub struct ChatCompletionsService {
    client: reqwest::Client,
    config: ChatCompletionsConfig,
}

impl ChatCompletionsService {
    pub fn new(config: ChatCompletionsConfig) -> Self {
        Self {
            client: reqwest::Client::new(),
            config,
        }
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
            .map_err(|error| {
                if error.is_timeout() {
                    TranslationError::Timeout
                } else {
                    TranslationError::Network
                }
            })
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
            let _response = self.send(&body).await?;
            todo!("chat completions response handling is not implemented yet")
        })
    }
}
