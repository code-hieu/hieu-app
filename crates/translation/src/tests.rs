use document::{Document, LanguageTag, Selection, TextOffset, TxtDocument};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::TranslationRequest;

fn sample_selection() -> Selection<TxtDocument> {
    let plaintext = "This is a sentence. It's pretty short. And this is more text.";
    let document = TxtDocument::new(plaintext).extract().unwrap().segment(None);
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
}

#[test]
fn takes_the_languages_selected_text_and_context_from_a_selection() {
    let request = sample_request();

    assert_eq!(request.from_language, "en".parse().unwrap());
    assert_eq!(request.to_language, "fr-CA".parse().unwrap());
    assert_eq!(request.text, "pretty");
    assert_eq!(request.before, "It's ");
    assert_eq!(request.after, " short.");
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
fn deserializes_language_tags_as_validated_plain_strings() {
    let request: TranslationRequest = serde_json::from_value(json!({
        "from_language": "FR-ca",
        "to_language": "ja",
        "text": "pretty",
        "before": "It's ",
        "after": " short.",
    }))
    .unwrap();
    assert_eq!(request.from_language, "fr-CA".parse().unwrap());
    assert_eq!(request.to_language, "ja".parse().unwrap());

    assert!(
        serde_json::from_value::<TranslationRequest>(json!({
            "from_language": "not a tag",
            "to_language": "ja",
            "text": "pretty",
            "before": "It's ",
            "after": " short.",
        }))
        .is_err()
    );
}

#[test]
fn language_tags_serialize_as_plain_strings() {
    #[derive(Deserialize, Serialize)]
    struct Tag(#[serde(with = "crate::language_tag")] LanguageTag);

    assert_eq!(
        serde_json::to_value(Tag("fr-CA".parse().unwrap())).unwrap(),
        json!("fr-CA"),
    );
    let tag: Tag = serde_json::from_value(json!("FR-ca")).unwrap();
    assert_eq!(tag.0, "fr-CA".parse().unwrap());
}
