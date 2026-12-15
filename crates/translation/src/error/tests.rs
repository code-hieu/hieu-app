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
        TranslationError::Provider(ProviderMessage::sanitize("unexpected status", &[])),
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

#[test]
fn provider_message_is_sanitized_at_construction() {
    let message = ProviderMessage::sanitize(
        " \u{1b}[31mDenied\u{1b}[0m\n\tfor custom-secret\u{202e} ",
        &["custom-secret"],
    );
    let error = TranslationError::Rejected {
        message: Some(message),
    };
    assert_eq!(error.message(), Some("Denied for [redacted]"));

    let short = ProviderMessage::sanitize("bad key: abc", &["", "abc"]);
    assert_eq!(short.as_str(), "bad key: [redacted]");

    let format = ProviderMessage::sanitize("a\u{00ad}\u{200c}b\u{e0020}c", &[]);
    assert_eq!(format.as_str(), "abc");

    let no_rescan = ProviderMessage::sanitize("redact", &["red", "act"]);
    assert_eq!(no_rescan.as_str(), "[redacted][redacted]");

    let prefix = "x".repeat(195);
    let atomic_marker = ProviderMessage::sanitize(&format!("{prefix}secret"), &["secret"]);
    assert_eq!(atomic_marker.as_str(), format!("{prefix}…"));

    let fitting_prefix = "x".repeat(190);
    let fitting_marker = ProviderMessage::sanitize(&format!("{fitting_prefix}secret"), &["secret"]);
    assert_eq!(
        fitting_marker.as_str(),
        format!("{fitting_prefix}[redacted]")
    );
}
