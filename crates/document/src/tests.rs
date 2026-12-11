use serde_json::json;

use super::LanguageTag;

#[test]
fn language_tags_serialize_as_plain_strings() {
    let tag: LanguageTag = "fr-CA".parse().unwrap();

    assert_eq!(serde_json::to_value(tag).unwrap(), json!("fr-CA"));
}

#[test]
fn language_tag_deserialization_validates_and_normalizes() {
    let tag: LanguageTag = serde_json::from_value(json!("FR-ca")).unwrap();
    assert_eq!(tag, "fr-CA".parse().unwrap());

    assert!(serde_json::from_value::<LanguageTag>(json!("not a tag")).is_err());
    assert!(serde_json::from_value::<LanguageTag>(json!(7)).is_err());
}
