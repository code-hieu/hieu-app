use std::env;

use document::{Document, LanguageTag, PieceId, TextOffset, TxtDocument};
use translation::{
    AnthropicConfig, AnthropicService, DeadlineService, EndpointTemplate, TranslationRequest,
    TranslationService,
};

fn nonempty_env(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn selection_request() -> TranslationRequest {
    let plaintext = "She said good morning. Then she left the room.";
    let document = TxtDocument::new(plaintext)
        .extract()
        .unwrap()
        .segment(Some("en".parse::<LanguageTag>().unwrap()));
    let start = plaintext.find("good morning").unwrap();
    let end = start + "good morning".len();
    let selection = document
        .select(
            PieceId::new(0),
            TextOffset::new(start as u64),
            TextOffset::new(end as u64),
            100,
            1,
            200,
        )
        .expect("the sample phrase should be selectable");

    TranslationRequest::from_selection(&selection, "en".parse().unwrap(), "fr".parse().unwrap())
        .unwrap()
}

#[tokio::test]
#[ignore = "requires a live Anthropic provider; set ANTHROPIC_API_KEY and ANTHROPIC_MODEL"]
async fn translates_a_short_phrase_against_a_live_provider() {
    let api_key = nonempty_env("ANTHROPIC_API_KEY");
    let model = nonempty_env("ANTHROPIC_MODEL");
    assert!(
        api_key.is_some() && model.is_some(),
        "live smoke test is not configured: set ANTHROPIC_API_KEY and ANTHROPIC_MODEL \
         (optionally ANTHROPIC_URL)"
    );

    let endpoint = EndpointTemplate::parse(
        &nonempty_env("ANTHROPIC_URL")
            .unwrap_or_else(|| "https://api.anthropic.com/v1/messages".to_owned()),
    )
    .expect("ANTHROPIC_URL must be a valid endpoint template");
    let mut config = AnthropicConfig::new(endpoint, model.unwrap(), 1024);
    if let Some(api_key) = api_key {
        config = config.with_api_key(api_key);
    }

    let service = DeadlineService::new(AnthropicService::new(config));
    let request = selection_request();

    let response = service
        .translate(&request)
        .await
        .expect("live translation request failed");

    assert!(!response.translation.trim().is_empty());
    assert!(
        response.translation.to_lowercase().contains("bonjour"),
        "expected a French greeting for \"good morning\", got: {:?}",
        response.translation,
    );
}
