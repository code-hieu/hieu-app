use std::time::Duration;

use crate::MAX_RETRY_AFTER;

#[cfg(test)]
mod tests;

/// A request cannot translate from or into an undetermined language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("translation languages must not be undetermined")]
pub struct InvalidLanguagePair;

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
    Unavailable { retry_after: Option<Duration> },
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
            Self::RateLimited { .. } | Self::Unavailable { .. } | Self::Timeout | Self::Network
        )
    }

    /// Returns the provider's suggested delay before retrying, capped at
    /// [`MAX_RETRY_AFTER`].
    ///
    /// `None` means the provider gave no hint, so the caller chooses the
    /// delay. [`crate::TRANSLATION_DEADLINE`] bounds the total time spent
    /// across attempts.
    pub fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::RateLimited { retry_after } | Self::Unavailable { retry_after } => {
                retry_after.map(|delay| delay.min(MAX_RETRY_AFTER))
            }
            _ => None,
        }
    }
}
