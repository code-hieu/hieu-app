use std::env;

use document::{Document, LanguageTag, TextOffset, TxtDocument};
use translation::{
    AnthropicConfig, AnthropicService, DeadlineService, TranslationRequest, TranslationService,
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
        .segment("en".parse::<LanguageTag>().unwrap());
    let start = plaintext.find("good morning").unwrap();
    let end = start + "good morning".len();
    let selection = document
        .select(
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

    let endpoint = nonempty_env("ANTHROPIC_URL")
        .unwrap_or_else(|| "https://api.anthropic.com/v1/messages".to_owned())
        .parse()
        .expect("ANTHROPIC_URL must be a valid URL");
    let mut config = AnthropicConfig::new(endpoint, model.unwrap(), 1024);
    config.api_key = api_key;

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
