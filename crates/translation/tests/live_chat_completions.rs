use std::env;

use document::{Document, LanguageTag, PieceId, TextOffset, TxtDocument};
use translation::{
    ChatCompletionsConfig, ChatCompletionsService, DeadlineService, EndpointTemplate,
    TranslationRequest, TranslationService,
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
#[ignore = "requires a live provider; set CHAT_COMPLETIONS_API_KEY or OPENAI_API_KEY"]
async fn translates_a_short_phrase_against_a_live_provider() {
    let configured_url = nonempty_env("CHAT_COMPLETIONS_URL");
    let api_key =
        nonempty_env("CHAT_COMPLETIONS_API_KEY").or_else(|| nonempty_env("OPENAI_API_KEY"));

    assert!(
        configured_url.is_some() || api_key.is_some(),
        "live smoke test is not configured: set CHAT_COMPLETIONS_API_KEY or OPENAI_API_KEY \
         (optionally CHAT_COMPLETIONS_URL and CHAT_COMPLETIONS_MODEL)"
    );

    let endpoint = EndpointTemplate::parse(
        &configured_url.unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".to_owned()),
    )
    .expect("CHAT_COMPLETIONS_URL must be a valid endpoint template");
    let model = nonempty_env("CHAT_COMPLETIONS_MODEL").unwrap_or_else(|| "gpt-4o-mini".to_owned());
    let mut config = ChatCompletionsConfig::new(endpoint, model);
    if let Some(api_key) = api_key {
        config = config.with_api_key(api_key);
    }

    let service = DeadlineService::new(ChatCompletionsService::new(config));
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
