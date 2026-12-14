use std::time::Duration;

use crate::MAX_RETRY_AFTER;

use super::TranslationError;

#[test]
fn classifies_retryable_errors() {
    for error in [
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3)),
        },
        TranslationError::Unavailable { retry_after: None },
        TranslationError::Timeout,
        TranslationError::Network,
    ] {
        assert!(error.is_retryable(), "{error:?} should be retryable");
    }

    for error in [
        TranslationError::Rejected,
        TranslationError::Authentication,
        TranslationError::Blocked,
        TranslationError::InvalidResponse,
        TranslationError::Provider("unexpected status".to_owned()),
    ] {
        assert!(!error.is_retryable(), "{error:?} should not be retryable");
    }

    assert_eq!(
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3)),
        }
        .retry_after(),
        Some(Duration::from_secs(3)),
    );
    assert_eq!(
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3600)),
        }
        .retry_after(),
        Some(MAX_RETRY_AFTER),
    );
    assert_eq!(
        TranslationError::Unavailable { retry_after: None }.retry_after(),
        None
    );
    assert_eq!(
        TranslationError::Unavailable {
            retry_after: Some(Duration::from_secs(3600)),
        }
        .retry_after(),
        Some(MAX_RETRY_AFTER),
    );
}
