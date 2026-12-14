use std::time::Duration;

use tokio::time::{Instant, sleep};

use crate::{
    MAX_RETRY_AFTER, TRANSLATION_DEADLINE, TranslationError, TranslationFuture, TranslationRequest,
    TranslationService,
};

#[cfg(test)]
mod tests;

/// Retry limits and backoff settings for [`RetryingService`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryConfig {
    /// Total attempts, including the initial attempt. Values below 1 behave as 1.
    pub max_attempts: u32,
    /// Delay before the first retry. Doubles after each subsequent failure.
    pub base_delay: Duration,
    /// Upper bound for exponential backoff, before any provider hint is applied.
    pub max_delay: Duration,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay: Duration::from_millis(500),
            max_delay: MAX_RETRY_AFTER,
        }
    }
}

/// Retries transient translation failures from an inner service.
///
/// Wrap this inside [`crate::DeadlineService`] so the deadline covers both
/// attempts and retry delays.
pub struct RetryingService<S> {
    inner: S,
    config: RetryConfig,
}

impl<S> RetryingService<S> {
    pub fn new(inner: S) -> Self {
        Self::with_config(inner, RetryConfig::default())
    }

    pub fn with_config(inner: S, config: RetryConfig) -> Self {
        Self { inner, config }
    }
}

impl<S: TranslationService> TranslationService for RetryingService<S> {
    fn provider(&self) -> &str {
        self.inner.provider()
    }

    fn model(&self) -> &str {
        self.inner.model()
    }

    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            let started = Instant::now();
            let mut attempt = 1;

            loop {
                match self.inner.translate(request).await {
                    Ok(response) => return Ok(response),
                    Err(error) => {
                        if !error.is_retryable() || attempt >= self.config.max_attempts.max(1) {
                            return Err(error);
                        }

                        let delay = self.retry_delay(&error, attempt);
                        if started.elapsed() + delay >= TRANSLATION_DEADLINE {
                            return Err(error);
                        }
                        sleep(delay).await;
                        attempt += 1;
                    }
                }
            }
        })
    }
}

impl<S> RetryingService<S> {
    fn retry_delay(&self, error: &TranslationError, attempt: u32) -> Duration {
        let multiplier = 1u32 << attempt.saturating_sub(1).min(31);
        let backoff = self
            .config
            .base_delay
            .saturating_mul(multiplier)
            .min(self.config.max_delay);
        let hint = error.retry_after().unwrap_or(Duration::ZERO);
        backoff.max(hint)
    }
}
