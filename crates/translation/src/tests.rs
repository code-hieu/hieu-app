use document::{Document, LanguageTag, Selection, TextOffset, TxtDocument};
use futures_executor::block_on;
use serde::Serialize;
use serde_json::json;
use std::time::Duration;

use super::{
    DeadlineService, InvalidLanguagePair, MAX_RETRY_AFTER, TranslationError, TranslationFuture,
    TranslationRequest, TranslationResponse, TranslationService,
};

fn sample_selection() -> Selection<TxtDocument> {
    let plaintext = "This is a sentence. It's pretty short. And this is more text.";
    let document = TxtDocument::new(plaintext)
        .extract()
        .unwrap()
        .segment(LanguageTag::und());
    let start = plaintext.find("pretty").unwrap();
    document
        .select(
            TextOffset::new(start as u64),
            TextOffset::new((start + "pretty".len()) as u64),
            6,
            0,
            100,
        )
        .unwrap()
}

fn sample_request() -> TranslationRequest {
    TranslationRequest::from_selection(
        &sample_selection(),
        "en".parse().unwrap(),
        "fr-CA".parse().unwrap(),
    )
    .unwrap()
}

#[test]
fn takes_the_languages_selected_text_and_context_from_a_selection() {
    let request = sample_request();

    assert_eq!(request.from_language(), &"en".parse().unwrap());
    assert_eq!(request.to_language(), &"fr-CA".parse().unwrap());
    assert_eq!(request.text(), "pretty");
    assert_eq!(request.before(), "It's ");
    assert_eq!(request.after(), " short.");
}

#[test]
fn serializes_the_languages_selected_text_and_context_as_json() {
    assert_eq!(
        serde_json::to_value(sample_request()).unwrap(),
        json!({
            "from_language": "en",
            "to_language": "fr-CA",
            "text": "pretty",
            "before": "It's ",
            "after": " short.",
        }),
    );
}

#[test]
fn rejects_undetermined_languages() {
    let und = || -> LanguageTag { "und".parse().unwrap() };
    let en = || -> LanguageTag { "en".parse().unwrap() };
    let text = || "pretty".to_owned();
    let before = || "It's ".to_owned();
    let after = || " short.".to_owned();

    assert!(matches!(
        TranslationRequest::new(und(), en(), text(), before(), after()),
        Err(InvalidLanguagePair)
    ));
    assert!(matches!(
        TranslationRequest::new(en(), und(), text(), before(), after()),
        Err(InvalidLanguagePair)
    ));
    assert!(
        TranslationRequest::new(en(), "fr".parse().unwrap(), text(), before(), after()).is_ok()
    );

    assert!(matches!(
        TranslationRequest::from_selection(&sample_selection(), und(), en()),
        Err(InvalidLanguagePair)
    ));
    assert!(matches!(
        TranslationRequest::from_selection(&sample_selection(), en(), und()),
        Err(InvalidLanguagePair)
    ));
}

#[test]
fn language_tags_serialize_as_plain_strings() {
    #[derive(Serialize)]
    struct Tag(#[serde(with = "crate::language_tag")] LanguageTag);

    assert_eq!(
        serde_json::to_value(Tag("fr-CA".parse().unwrap())).unwrap(),
        json!("fr-CA"),
    );
}

struct ReversingService;

impl TranslationService for ReversingService {
    fn translate<'a>(&'a self, request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move {
            Ok(TranslationResponse {
                translation: request.text().chars().rev().collect(),
            })
        })
    }
}

struct UnavailableService;

impl TranslationService for UnavailableService {
    fn translate<'a>(&'a self, _request: &'a TranslationRequest) -> TranslationFuture<'a> {
        Box::pin(async move { Err(TranslationError::Unavailable) })
    }
}

#[test]
fn delegates_translation_to_the_service() {
    let response = block_on(ReversingService.translate(&sample_request())).unwrap();

    assert_eq!(response.translation, "ytterp");
}

#[test]
fn surfaces_service_errors() {
    let result = block_on(UnavailableService.translate(&sample_request()));

    assert!(matches!(result, Err(TranslationError::Unavailable)));
}

#[test]
fn supports_dynamic_dispatch() {
    let service: Box<dyn TranslationService> = Box::new(ReversingService);
    let response = block_on(service.translate(&sample_request())).unwrap();

    assert_eq!(response.translation, "ytterp");
}

#[tokio::test]
async fn deadline_allows_fast_translations() {
    let service = DeadlineService::new(ReversingService);
    let response = service.translate(&sample_request()).await.unwrap();

    assert_eq!(response.translation, "ytterp");
}

#[tokio::test(start_paused = true)]
async fn deadline_cancels_slow_translations() {
    struct SlowService;

    impl TranslationService for SlowService {
        fn translate<'a>(&'a self, _request: &'a TranslationRequest) -> TranslationFuture<'a> {
            Box::pin(async move {
                tokio::time::sleep(Duration::from_secs(3600)).await;
                Ok(TranslationResponse {
                    translation: String::new(),
                })
            })
        }
    }

    let service = DeadlineService::new(SlowService);
    let result = service.translate(&sample_request()).await;

    assert!(matches!(result, Err(TranslationError::Timeout)));
}

#[test]
fn classifies_retryable_errors() {
    for error in [
        TranslationError::RateLimited {
            retry_after: Some(Duration::from_secs(3)),
        },
        TranslationError::Unavailable,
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
    assert_eq!(TranslationError::Unavailable.retry_after(), None);
}
