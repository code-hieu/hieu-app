use std::{fmt, time::Duration};

use crate::MAX_RETRY_AFTER;

#[cfg(test)]
mod tests;

/// A request cannot translate from or into an undetermined language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("translation languages must not be undetermined")]
pub struct InvalidLanguagePair;

/// A sanitized, untrusted-provider message intended for plain-text display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderMessage(String);

impl ProviderMessage {
    pub(crate) fn from_sanitized(message: String) -> Self {
        Self(message)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for ProviderMessage {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProviderMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The reason a translation could not be produced.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum TranslationError {
    /// The provider rejected the request as malformed or unsupported.
    #[error("translation request was rejected")]
    Rejected { message: Option<ProviderMessage> },
    /// The provider rejected the configured credentials.
    #[error("authentication failed")]
    Authentication { message: Option<ProviderMessage> },
    /// The provider refused to translate the content.
    #[error("provider blocked the translation")]
    Blocked { message: Option<ProviderMessage> },
    /// The provider asked the caller to slow down.
    #[error("rate limited")]
    RateLimited {
        retry_after: Option<Duration>,
        message: Option<ProviderMessage>,
    },
    /// The provider is temporarily unable to serve requests.
    #[error("provider is unavailable")]
    Unavailable {
        retry_after: Option<Duration>,
        message: Option<ProviderMessage>,
    },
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
    Provider(ProviderMessage),
}

impl TranslationError {
    /// Returns whether retrying the same request may succeed.
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. } | Self::Unavailable { .. } | Self::Timeout | Self::Network
        )
    }

    /// Returns a sanitized provider-supplied message, if one is available.
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Rejected { message }
            | Self::Authentication { message }
            | Self::Blocked { message }
            | Self::RateLimited { message, .. }
            | Self::Unavailable { message, .. } => message.as_ref().map(ProviderMessage::as_str),
            Self::Provider(message) => Some(message.as_str()),
            Self::Timeout | Self::Network | Self::InvalidResponse => None,
        }
    }

    /// Returns the provider's suggested delay before retrying, capped at
    /// [`MAX_RETRY_AFTER`].
    ///
    /// `None` means the provider gave no hint, so the caller chooses the
    /// delay. [`crate::TRANSLATION_DEADLINE`] bounds the total time spent
    /// across attempts.
    pub fn retry_after(&self) -> Option<Duration> {
        let retry_after = match self {
            Self::RateLimited { retry_after, .. } | Self::Unavailable { retry_after, .. } => {
                *retry_after
            }
            _ => None,
        };
        retry_after.map(|delay| delay.min(MAX_RETRY_AFTER))
    }
}
