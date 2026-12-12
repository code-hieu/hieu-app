use document::{Document, LanguageTag, Selection, TextOffset, TxtDocument};
use serde::Serialize;
use serde_json::json;

use super::{InvalidLanguagePair, TranslationRequest};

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
