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

const DEFAULT_ANTHROPIC_VERSION: &str = "2023-06-01";
const API_KEY_HEADER: &str = "x-api-key";
const ANTHROPIC_VERSION_HEADER: &str = "anthropic-version";

/// Configuration for the Anthropic Messages API.
#[derive(Clone)]
pub struct AnthropicConfig {
    endpoint: EndpointTemplate,
    model: String,
    api_key: Option<String>,
    extra_headers: HeaderMap,
    max_tokens: u32,
    temperature: Option<f32>,
    anthropic_version: String,
}

impl AnthropicConfig {
    pub fn new(endpoint: EndpointTemplate, model: impl Into<String>, max_tokens: u32) -> Self {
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

    pub fn with_anthropic_version(mut self, anthropic_version: impl Into<String>) -> Self {
        self.anthropic_version = anthropic_version.into();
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

    pub fn max_tokens(&self) -> u32 {
        self.max_tokens
    }

    pub fn temperature(&self) -> Option<f32> {
        self.temperature
    }

    pub fn anthropic_version(&self) -> &str {
        &self.anthropic_version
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

#[derive(Deserialize)]
struct AnthropicResponse {
    #[serde(default)]
    content: Vec<AnthropicContentBlock>,
    #[serde(default)]
    stop_reason: Option<String>,
}

#[derive(Deserialize)]
struct AnthropicContentBlock {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
struct AnthropicErrorEnvelope {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    error: Option<AnthropicErrorDetails>,
}

#[derive(Deserialize)]
struct AnthropicErrorDetails {
    #[serde(default)]
    message: Option<String>,
}

fn decode_anthropic_error(body: &str) -> Option<String> {
    let envelope: AnthropicErrorEnvelope = serde_json::from_str(body).ok()?;
    if envelope.kind != "error" {
        return None;
    }
    envelope.error?.message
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
        let endpoint = self.config.endpoint.resolve(&self.config.model);
        let mut builder = self.client.post(endpoint).json(body);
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
            decode_anthropic_error(&body.body),
            &secrets,
        );
        let error = match body.status.as_u16() {
            401 | 403 => TranslationError::Authentication { message },
            400 | 404 | 413 | 422 => TranslationError::Rejected { message },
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
        let response: AnthropicResponse =
            serde_json::from_str(&body).map_err(|_| TranslationError::InvalidResponse)?;
        if matches!(
            response.stop_reason.as_deref(),
            Some("refusal" | "content_filter")
        ) {
            return Err(TranslationError::Blocked { message: None });
        }
        let text = response
            .content
            .into_iter()
            .filter(|block| block.kind == "text")
            .filter_map(|block| block.text)
            .collect::<String>();
        parse_translation_json(&text)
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
            let response = self.send(&body).await?;
            let response = self.check_status(response).await?;
            self.parse_response(response).await
        })
    }
}
