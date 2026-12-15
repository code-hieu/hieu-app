use std::fmt;

use reqwest::header::HeaderMap;
use serde::Serialize;

use crate::endpoint::EndpointTemplate;
use crate::http::map_reqwest_error;
use crate::{
    REQUEST_TIMEOUT, TranslationError, TranslationFuture, TranslationRequest, TranslationService,
};

const API_KEY_HEADER: &str = "x-goog-api-key";

#[cfg(test)]
mod tests;

/// Configuration for Google's Gemini generateContent API.
#[derive(Clone)]
pub struct GeminiConfig {
    endpoint: EndpointTemplate,
    model: String,
    api_key: Option<String>,
    extra_headers: HeaderMap,
    max_output_tokens: Option<u32>,
    temperature: Option<f32>,
}

impl GeminiConfig {
    pub fn new(endpoint: EndpointTemplate, model: impl Into<String>) -> Self {
        Self {
            endpoint,
            model: model.into(),
            api_key: None,
            extra_headers: HeaderMap::new(),
            max_output_tokens: None,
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

    pub fn with_max_output_tokens(mut self, max_output_tokens: u32) -> Self {
        self.max_output_tokens = Some(max_output_tokens);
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

    pub fn max_output_tokens(&self) -> Option<u32> {
        self.max_output_tokens
    }

    pub fn temperature(&self) -> Option<f32> {
        self.temperature
    }
}

impl fmt::Debug for GeminiConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let api_key = self.api_key.as_ref().map(|_| "[redacted]");
        let header_names: Vec<_> = self.extra_headers.keys().collect();
        f.debug_struct("GeminiConfig")
            .field("endpoint", &self.endpoint)
            .field("model", &self.model)
            .field("api_key", &api_key)
            .field("extra_headers", &header_names)
            .field("max_output_tokens", &self.max_output_tokens)
            .field("temperature", &self.temperature)
            .finish()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GeminiRequestBody {
    system_instruction: GeminiContent,
    contents: Vec<GeminiContent>,
    generation_config: GenerationConfig,
}

#[derive(Serialize)]
struct GeminiContent {
    #[serde(skip_serializing_if = "Option::is_none")]
    role: Option<&'static str>,
    parts: Vec<GeminiPart>,
}

#[derive(Serialize)]
struct GeminiPart {
    text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GenerationConfig {
    response_mime_type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    temperature: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_output_tokens: Option<u32>,
}

/// Service for Google's Gemini generateContent API.
pub struct GeminiService {
    client: reqwest::Client,
    config: GeminiConfig,
}

impl GeminiService {
    /// Creates a service whose HTTP client times out each request after
    /// [`REQUEST_TIMEOUT`]. Wrap it in [`crate::DeadlineService`] to bound
    /// retries too.
    pub fn new(config: GeminiConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("failed to build HTTP client");
        Self { client, config }
    }

    pub fn config(&self) -> &GeminiConfig {
        &self.config
    }

    fn request_body(&self, request: &TranslationRequest) -> GeminiRequestBody {
        let prompt = request.to_prompt();
        GeminiRequestBody {
            system_instruction: GeminiContent {
                role: None,
                parts: vec![GeminiPart {
                    text: prompt.system.to_owned(),
                }],
            },
            contents: vec![GeminiContent {
                role: Some("user"),
                parts: vec![GeminiPart { text: prompt.user }],
            }],
            generation_config: GenerationConfig {
                response_mime_type: "application/json",
                temperature: self.config.temperature,
                max_output_tokens: self.config.max_output_tokens,
            },
        }
    }

    async fn send(&self, body: &GeminiRequestBody) -> Result<reqwest::Response, TranslationError> {
        let endpoint = self.config.endpoint.resolve(&self.config.model);
        let mut builder = self.client.post(endpoint).json(body);
        if let Some(api_key) = self.config.api_key.as_deref()
            && !self.config.extra_headers.contains_key(API_KEY_HEADER)
        {
            builder = builder.header(API_KEY_HEADER, api_key);
        }
        builder
            .headers(self.config.extra_headers.clone())
            .send()
            .await
            .map_err(map_reqwest_error)
    }
}

impl TranslationService for GeminiService {
    fn provider(&self) -> &str {
        "gemini"
    }

    fn model(&self) -> &str {
        &self.config.model
    }

    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            let body = self.request_body(request);
            let _response = self.send(&body).await?;
            todo!("gemini response parsing is not implemented yet")
        })
    }
}
