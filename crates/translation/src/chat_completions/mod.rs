use std::fmt;

use reqwest::{Url, header::HeaderMap};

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
