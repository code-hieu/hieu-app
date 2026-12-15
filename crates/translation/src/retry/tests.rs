use std::{
    collections::VecDeque,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use crate::{
    DeadlineService, MAX_RETRY_AFTER, TranslationError, TranslationFuture, TranslationRequest,
    TranslationResponse, TranslationService,
};

use super::{RetryConfig, RetryingService};

struct ScriptedService {
    results: Mutex<VecDeque<Result<TranslationResponse, TranslationError>>>,
    calls: AtomicUsize,
}

impl ScriptedService {
    fn new(
        results: impl IntoIterator<Item = Result<TranslationResponse, TranslationError>>,
    ) -> Self {
        Self {
            results: Mutex::new(results.into_iter().collect()),
            calls: AtomicUsize::new(0),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl TranslationService for ScriptedService {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn translate<'a>(&'a self, _request: &'a TranslationRequest) -> TranslationFuture<'a> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let result = self
            .results
            .lock()
            .unwrap()
            .pop_front()
            .expect("scripted service ran out of responses");
        Box::pin(async move { result })
    }
}

fn request() -> TranslationRequest {
    TranslationRequest::new(
        "en".parse().unwrap(),
        "fr".parse().unwrap(),
        "pretty".to_owned(),
        String::new(),
        String::new(),
    )
    .unwrap()
}

fn ok() -> Result<TranslationResponse, TranslationError> {
    Ok(TranslationResponse {
        translation: "joli".to_owned(),
    })
}

fn unavailable() -> Result<TranslationResponse, TranslationError> {
    Err(TranslationError::Unavailable {
        retry_after: None,
        message: None,
    })
}

#[tokio::test(start_paused = true)]
async fn returns_success_without_retrying() {
    let inner = ScriptedService::new([ok()]);
    let service = RetryingService::new(inner);
    let started = tokio::time::Instant::now();

    let response = service.translate(&request()).await.unwrap();

    assert_eq!(response.translation, "joli");
    assert_eq!(service.inner.calls(), 1);
    assert_eq!(started.elapsed(), Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn retries_retryable_errors_with_exponential_backoff() {
    let inner = ScriptedService::new([unavailable(), Err(TranslationError::Network), ok()]);
    let service = RetryingService::new(inner);
    let started = tokio::time::Instant::now();

    let response = service.translate(&request()).await.unwrap();

    assert_eq!(response.translation, "joli");
    assert_eq!(service.inner.calls(), 3);
    assert_eq!(started.elapsed(), Duration::from_millis(1_500));
}

#[tokio::test(start_paused = true)]
async fn stops_after_the_configured_attempt_limit() {
    let inner = ScriptedService::new([unavailable(), unavailable(), unavailable(), ok()]);
    let service = RetryingService::new(inner);

    let result = service.translate(&request()).await;

    assert_eq!(
        result,
        Err(TranslationError::Unavailable {
            retry_after: None,
            message: None
        })
    );
    assert_eq!(service.inner.calls(), 3);
}

#[tokio::test(start_paused = true)]
async fn does_not_retry_non_retryable_errors() {
    let inner = ScriptedService::new([
        Err(TranslationError::Authentication { message: None }),
        ok(),
    ]);
    let service = RetryingService::new(inner);

    let result = service.translate(&request()).await;

    assert_eq!(
        result,
        Err(TranslationError::Authentication { message: None })
    );
    assert_eq!(service.inner.calls(), 1);
}

#[tokio::test(start_paused = true)]
async fn honors_provider_retry_after_over_backoff_and_clamps_it() {
    let inner = ScriptedService::new([
        Err(TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(5)),
            message: None,
        }),
        Err(TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3600)),
            message: None,
        }),
        ok(),
    ]);
    let config = RetryConfig {
        max_attempts: 3,
        base_delay: Duration::from_millis(500),
        max_delay: Duration::from_secs(20),
    };
    let service = RetryingService::with_config(inner, config);
    let started = tokio::time::Instant::now();

    service.translate(&request()).await.unwrap();

    assert_eq!(service.inner.calls(), 3);
    assert_eq!(started.elapsed(), Duration::from_secs(5) + MAX_RETRY_AFTER);
}

#[tokio::test(start_paused = true)]
async fn stops_before_sleeping_past_the_translation_deadline() {
    let inner = ScriptedService::new([
        Err(TranslationError::RateLimited {
            retry_after: None,
            message: None,
        }),
        Err(TranslationError::RateLimited {
            retry_after: None,
            message: None,
        }),
        Err(TranslationError::RateLimited {
            retry_after: None,
            message: None,
        }),
        ok(),
    ]);
    let config = RetryConfig {
        max_attempts: 5,
        base_delay: Duration::from_secs(20),
        max_delay: Duration::from_secs(20),
    };
    let service = RetryingService::with_config(inner, config);
    let started = tokio::time::Instant::now();

    let result = service.translate(&request()).await;

    assert_eq!(
        result,
        Err(TranslationError::RateLimited {
            retry_after: None,
            message: None
        })
    );
    assert_eq!(service.inner.calls(), 3);
    assert_eq!(started.elapsed(), Duration::from_secs(40));
}

#[tokio::test(start_paused = true)]
async fn outer_deadline_cancels_a_retry_sleep() {
    let inner = ScriptedService::new([Err(TranslationError::RateLimited {
        retry_after: Some(Duration::from_secs(20)),
        message: None,
    })]);
    let retrying = RetryingService::with_config(
        inner,
        RetryConfig {
            max_attempts: 3,
            base_delay: Duration::from_millis(500),
            max_delay: MAX_RETRY_AFTER,
        },
    );
    let service = DeadlineService::with_deadline(retrying, Duration::from_secs(10));
    let started = tokio::time::Instant::now();

    let result = service.translate(&request()).await;

    assert_eq!(result, Err(TranslationError::Timeout));
    assert_eq!(service.inner.inner.calls(), 1);
    assert_eq!(started.elapsed(), Duration::from_secs(10));
}

#[test]
fn delegates_provider_metadata() {
    let service = RetryingService::new(ScriptedService::new([]));

    assert_eq!(service.provider(), "scripted");
    assert_eq!(service.model(), "scripted-1");
}
