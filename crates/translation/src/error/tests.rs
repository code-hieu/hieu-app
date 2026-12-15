use std::time::Duration;

use crate::MAX_RETRY_AFTER;

use super::{ProviderMessage, TranslationError};

#[test]
fn classifies_retryable_errors() {
    for error in [
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3)),
            message: None,
        },
        TranslationError::Unavailable {
            retry_after: None,
            message: None,
        },
        TranslationError::Timeout,
        TranslationError::Network,
    ] {
        assert!(error.is_retryable(), "{error:?} should be retryable");
    }

    for error in [
        TranslationError::Rejected { message: None },
        TranslationError::Authentication { message: None },
        TranslationError::Blocked { message: None },
        TranslationError::InvalidResponse,
        TranslationError::Provider(ProviderMessage::from_sanitized(
            "unexpected status".to_owned(),
        )),
    ] {
        assert!(!error.is_retryable(), "{error:?} should not be retryable");
    }

    assert_eq!(
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3)),
            message: None
        }
        .retry_after(),
        Some(Duration::from_secs(3)),
    );
    assert_eq!(
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3600)),
            message: None
        }
        .retry_after(),
        Some(MAX_RETRY_AFTER),
    );
    assert_eq!(
        TranslationError::Unavailable {
            retry_after: None,
            message: None
        }
        .retry_after(),
        None
    );
    assert_eq!(
        TranslationError::Unavailable {
            retry_after: Some(Duration::from_secs(3600)),
            message: None
        }
        .retry_after(),
        Some(MAX_RETRY_AFTER),
    );
}
