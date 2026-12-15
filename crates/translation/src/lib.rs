use std::{future::Future, pin::Pin, time::Duration};

use document::{LanguageTag, Selection};
use serde::{Deserialize, Serialize};
use tokio::time::timeout;

#[cfg(test)]
mod tests;

mod anthropic;
mod chat_completions;
mod endpoint;
mod error;
mod gemini;
mod http;
mod prompt;
mod response;
mod retry;

pub use anthropic::{AnthropicConfig, AnthropicService};
pub use chat_completions::{ChatCompletionsConfig, ChatCompletionsService};
pub use endpoint::{EndpointTemplate, InvalidEndpointTemplate};
pub use error::{InvalidLanguagePair, ProviderMessage, TranslationError};
pub use gemini::{GeminiConfig, GeminiService};
pub use prompt::{PROMPT_VERSION, Prompt};
pub use retry::{RetryConfig, RetryingService};

mod language_tag {
    use document::LanguageTag;
    use serde::Serializer;

    pub fn serialize<S: Serializer>(tag: &LanguageTag, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(tag.as_str())
    }
}

/// The selected text and surrounding context sent to a translation service.
///
/// `text` is what should be translated. `before` and `after` are only for
/// disambiguating its meaning; they are not part of the translated result.
#[derive(Serialize)]
pub struct TranslationRequest {
    #[serde(with = "language_tag")]
    from_language: LanguageTag,
    #[serde(with = "language_tag")]
    to_language: LanguageTag,
    text: String,
    before: String,
    after: String,
}

impl TranslationRequest {
    pub fn new(
        from_language: LanguageTag,
        to_language: LanguageTag,
        text: String,
        before: String,
        after: String,
    ) -> Result<Self, InvalidLanguagePair> {
        if from_language.as_str() == "und" || to_language.as_str() == "und" {
            return Err(InvalidLanguagePair);
        }
        Ok(Self {
            from_language,
            to_language,
            text,
            before,
            after,
        })
    }

    pub fn from_selection<D: document::Document>(
        selection: &Selection<D>,
        from_language: LanguageTag,
        to_language: LanguageTag,
    ) -> Result<Self, InvalidLanguagePair> {
        Self::new(
            from_language,
            to_language,
            selection.text().to_owned(),
            selection.before().to_owned(),
            selection.after().to_owned(),
        )
    }

    pub fn from_language(&self) -> &LanguageTag {
        &self.from_language
    }

    pub fn to_language(&self) -> &LanguageTag {
        &self.to_language
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn before(&self) -> &str {
        &self.before
    }

    pub fn after(&self) -> &str {
        &self.after
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationResponse {
    pub translation: String,
}

/// The longest provider-suggested delay that a retry will honor.
pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(20);

/// The timeout applied to a single provider request attempt.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The total time allowed for a translation, including retries.
pub const TRANSLATION_DEADLINE: Duration = Duration::from_secs(60);

/// A boxed future returned by [`TranslationService::translate`].
pub type TranslationFuture<'a> =
    Pin<Box<dyn Future<Output = Result<TranslationResponse, TranslationError>> + Send + 'a>>;

/// A provider that translates reader selections.
pub trait TranslationService: Send + Sync {
    /// Stable identifier for the provider implementation.
    fn provider(&self) -> &str;

    /// Model identifier configured for this service.
    fn model(&self) -> &str;

    /// Translates the selected text in `request`.
    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a>;
}

/// Enforces [`TRANSLATION_DEADLINE`] across a service call and its retries.
///
/// Wrap the outermost service so the deadline covers every provider call and
/// retry delay. Expiry drops the inner future, cancelling an in-flight
/// request or sleep.
pub struct DeadlineService<S> {
    inner: S,
    deadline: Duration,
}

impl<S> DeadlineService<S> {
    pub fn new(inner: S) -> Self {
        Self {
            inner,
            deadline: TRANSLATION_DEADLINE,
        }
    }

    pub fn with_deadline(inner: S, deadline: Duration) -> Self {
        Self { inner, deadline }
    }
}

impl<S: TranslationService> TranslationService for DeadlineService<S> {
    fn provider(&self) -> &str {
        self.inner.provider()
    }

    fn model(&self) -> &str {
        self.inner.model()
    }

    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            match timeout(self.deadline, self.inner.translate(request)).await {
                Ok(result) => result,
                Err(_) => Err(TranslationError::Timeout),
            }
        })
    }
}
