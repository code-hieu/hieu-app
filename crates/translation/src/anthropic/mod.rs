use std::fmt;

use reqwest::{Url, header::HeaderMap};
use serde::Serialize;

use crate::http::map_reqwest_error;
use crate::{
    REQUEST_TIMEOUT, TranslationError, TranslationFuture, TranslationRequest, TranslationService,
};

#[cfg(test)]
mod tests;

const DEFAULT_ANTHROPIC_VERSION: &str = "2023-06-01";
const API_KEY_HEADER: &str = "x-api-key";
const ANTHROPIC_VERSION_HEADER: &str = "anthropic-version";

/// Configuration for the Anthropic Messages API.
#[derive(Clone)]
pub struct AnthropicConfig {
    /// Full endpoint URL, typically ending in `/v1/messages`.
    pub endpoint: Url,
    /// Model identifier understood by Anthropic.
    pub model: String,
    /// Optional API key sent in the `x-api-key` header.
    pub api_key: Option<String>,
    /// Additional headers merged into every request.
    pub extra_headers: HeaderMap,
    /// Maximum number of output tokens. Anthropic requires this field.
    pub max_tokens: u32,
    /// Sampling temperature. `None` omits the field from the request.
    pub temperature: Option<f32>,
    /// Value sent in the `anthropic-version` header.
    pub anthropic_version: String,
}

impl AnthropicConfig {
    pub fn new(endpoint: Url, model: impl Into<String>, max_tokens: u32) -> Self {
        Self {
            endpoint,
            model: model.into(),
            api_key: None,
            extra_headers: HeaderMap::new(),
            max_tokens,
            temperature: Some(0.0),
            anthropic_version: DEFAULT_ANTHROPIC_VERSION.to_owned(),
        }
    }
}

impl fmt::Debug for AnthropicConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let api_key = self.api_key.as_ref().map(|_| "[redacted]");
        let header_names: Vec<_> = self.extra_headers.keys().collect();
        f.debug_struct("AnthropicConfig")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("api_key", &api_key)
            .field("extra_headers", &header_names)
            .field("max_tokens", &self.max_tokens)
            .field("temperature", &self.temperature)
            .field("anthropic_version", &self.anthropic_version)
            .finish()
    }
}

#[derive(Serialize)]
struct AnthropicRequestBody {
    model: String,
    max_tokens: u32,
    system: String,
    messages: Vec<AnthropicMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
}

#[derive(Serialize)]
struct AnthropicMessage {
    role: &'static str,
    content: String,
}

/// Service for the Anthropic Messages API.
pub struct AnthropicService {
    client: reqwest::Client,
    config: AnthropicConfig,
}

impl AnthropicService {
    /// Creates a service whose HTTP client times out each request after
    /// [`REQUEST_TIMEOUT`]. Wrap it in [`crate::DeadlineService`] to bound
    /// retries too.
    pub fn new(config: AnthropicConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to build HTTP client");
        Self { client, config }
    }

    pub fn config(&self) -> &AnthropicConfig {
        &self.config
    }

    fn request_body(&self, request: &TranslationRequest) -> AnthropicRequestBody {
        let prompt = request.to_prompt();
        AnthropicRequestBody {
            model: self.config.model.clone(),
            max_tokens: self.config.max_tokens,
            system: prompt.system.to_owned(),
            messages: vec![AnthropicMessage {
                role: "user",
                content: prompt.user,
            }],
            temperature: self.config.temperature,
        }
    }

    async fn send(
        &self,
        body: &AnthropicRequestBody,
    ) -> Result<reqwest::Response, TranslationError> {
        let mut builder = self.client.post(self.config.endpoint.clone()).json(body);
        if let Some(api_key) = self.config.api_key.as_deref()
            && !self.config.extra_headers.contains_key(API_KEY_HEADER)
        {
            builder = builder.header(API_KEY_HEADER, api_key);
        }
        if !self
            .config
            .extra_headers
            .contains_key(ANTHROPIC_VERSION_HEADER)
        {
            builder = builder.header(ANTHROPIC_VERSION_HEADER, &self.config.anthropic_version);
        }
        builder
            .headers(self.config.extra_headers.clone())
            .send()
            .await
            .map_err(map_reqwest_error)
    }
}

impl TranslationService for AnthropicService {
    fn provider(&self) -> &str {
        "anthropic"
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            let body = self.request_body(request);
            let _response = self.send(&body).await?;
            todo!("anthropic response parsing is not implemented yet")
        })
    }
}
