use std::{future::Future, pin::Pin, time::Duration};

use document::{LanguageTag, Selection};
use serde::{Deserialize, Serialize};
use tokio::time::timeout;

#[cfg(test)]
mod tests;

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

    pub fn as_prompt(&self) -> String {
        todo!()
    }
}

/// A request cannot translate from or into an undetermined language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("translation languages must not be undetermined")]
pub struct InvalidLanguagePair;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationResponse {
    pub translation: String,
}

/// The longest provider-suggested delay that a retry will honor.
pub const MAX_RETRY_AFTER: Duration = Duration::from_secs(20);

/// The total time allowed for a translation, including retries.
pub const TRANSLATION_DEADLINE: Duration = Duration::from_secs(60);

/// The reason a translation could not be produced.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TranslationError {
    /// The provider rejected the request as malformed or unsupported.
    #[error("translation request was rejected")]
    Rejected,
    /// The provider rejected the configured credentials.
    #[error("authentication failed")]
    Authentication,
    /// The provider refused to translate the content.
    #[error("provider blocked the translation")]
    Blocked,
    /// The provider asked the caller to slow down.
    #[error("rate limited")]
    RateLimited { retry_after: Option<Duration> },
    /// The provider is temporarily unable to serve requests.
    #[error("provider is unavailable")]
    Unavailable,
    /// The request exceeded the provider's time limit.
    #[error("request timed out")]
    Timeout,
    /// The connection failed before a response arrived.
    #[error("network failure")]
    Network,
    /// The provider's response was missing or malformed.
    #[error("invalid response from provider")]
    InvalidResponse,
    /// An otherwise unclassified provider error.
    #[error("provider error: {0}")]
    Provider(String),
}

impl TranslationError {
    /// Returns whether retrying the same request may succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Unavailable | Self::Timeout | Self::Network
        )
    }

    /// Returns the provider's suggested delay before retrying, capped at
    /// [`MAX_RETRY_AFTER`].
    ///
    /// `None` means the provider gave no hint, so the caller chooses the
    /// delay. [`TRANSLATION_DEADLINE`] bounds the total time spent across
    /// attempts.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::RateLimited { retry_after } => {
                retry_after.map(|delay| delay.min(MAX_RETRY_AFTER))
            }
            _ => None,
        }
    }
}

/// A boxed future returned by [`TranslationService::translate`].
pub type TranslationFuture<'a> =
    Pin<Box<dyn Future<Output = Result<TranslationResponse, TranslationError>> + Send + 'a>>;

/// A provider that translates reader selections.
pub trait TranslationService: Send + Sync {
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
    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            match timeout(self.deadline, self.inner.translate(request)).await {
                Ok(result) => result,
                Err(_) => Err(TranslationError::Timeout),
            }
        })
    }
}
