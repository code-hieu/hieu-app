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

    pub(crate) fn sensitive_values(&self) -> Vec<&str> {
        sensitive_values(self.api_key.as_deref(), &self.extra_headers)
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

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiResponse {
    #[serde(default)]
    prompt_feedback: Option<PromptFeedback>,
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PromptFeedback {
    #[serde(default)]
    block_reason: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiCandidate {
    #[serde(default)]
    content: Option<GeminiResponseContent>,
    #[serde(default)]
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct GeminiResponseContent {
    #[serde(default)]
    parts: Vec<GeminiResponsePart>,
}

#[derive(Deserialize)]
struct GeminiResponsePart {
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    thought: Option<bool>,
}

#[derive(Deserialize)]
struct GeminiErrorEnvelope {
    #[serde(default)]
    error: Option<GeminiErrorDetails>,
}

#[derive(Deserialize)]
struct GeminiErrorDetails {
    #[serde(default)]
    message: Option<String>,
}

fn decode_gemini_error(body: &str) -> Option<String> {
    let envelope: GeminiErrorEnvelope = serde_json::from_str(body).ok()?;
    envelope.error?.message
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
            decode_gemini_error(&body.body),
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
        let response: GeminiResponse =
            serde_json::from_str(&body).map_err(|_| TranslationError::InvalidResponse)?;

        if let Some(reason) = response
            .prompt_feedback
            .as_ref()
            .and_then(|feedback| feedback.block_reason.as_deref())
            && !reason.is_empty()
            && reason != "BLOCK_REASON_UNSPECIFIED"
        {
            return Err(TranslationError::Blocked { message: None });
        }

        let candidate = response
            .candidates
            .into_iter()
            .next()
            .ok_or(TranslationError::InvalidResponse)?;
        match candidate.finish_reason.as_deref() {
            Some("MAX_TOKENS" | "MALFORMED_FUNCTION_CALL" | "OTHER") => {
                return Err(TranslationError::InvalidResponse);
            }
            Some(
                "SAFETY" | "RECITATION" | "BLOCKLIST" | "PROHIBITED_CONTENT" | "SPII"
                | "IMAGE_SAFETY",
            ) => return Err(TranslationError::Blocked { message: None }),
            _ => {}
        }

        let content = candidate.content.ok_or(TranslationError::InvalidResponse)?;
        let text = content
            .parts
            .into_iter()
            .filter(|part| part.thought != Some(true))
            .filter_map(|part| part.text)
            .collect::<String>();
        parse_translation_json(&text)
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
            let response = self.send(&body).await?;
            let response = self.check_status(response).await?;
            self.parse_response(response).await
        })
    }
}
