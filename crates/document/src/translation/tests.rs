use serde_json::json;

use crate::{Document, TextOffset, selection::Selection, txt::TxtDocument};

use super::TranslationRequest;

fn sample_selection() -> Selection<TxtDocument> {
    let plaintext = "This is a sentence. It's pretty short. And this is more text.";
    let document = TxtDocument::new(plaintext).extract().unwrap().segment(None);
    let start = plaintext.find("pretty").unwrap();
    document
        .select(
            TextOffset(start as u64),
            TextOffset((start + "pretty".len()) as u64),
            6,
            0,
            100,
        )
        .unwrap()
}

#[test]
fn takes_the_selected_text_and_context_from_a_selection() {
    let request = TranslationRequest::from_selection(&sample_selection());

    assert_eq!(request.text, "pretty");
    assert_eq!(request.before, "It's ");
    assert_eq!(request.after, " short.");
}

#[test]
fn serializes_the_selected_text_and_context_as_json() {
    let request = TranslationRequest::from_selection(&sample_selection());

    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        json!({
            "text": "pretty",
            "before": "It's ",
            "after": " short.",
        }),
    );
}
