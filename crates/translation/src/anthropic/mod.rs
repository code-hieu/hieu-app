use std::fmt;

use reqwest::{Url, header::HeaderMap};

use crate::{REQUEST_TIMEOUT, TranslationFuture, TranslationRequest, TranslationService};

#[cfg(test)]
mod tests;

const DEFAULT_ANTHROPIC_VERSION: &str = "2023-06-01";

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
}

impl TranslationService for AnthropicService {
    fn provider(&self) -> &str {
        "anthropic"
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    fn translate<'a>(&'a self, _request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            let _ = &self.client;
            todo!("anthropic translation is not implemented yet")
        })
    }
}
