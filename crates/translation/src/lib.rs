use document::{LanguageTag, Selection};
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

mod language_tag {
    use document::LanguageTag;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(tag: &LanguageTag, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(tag.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<LanguageTag, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// The selected text and surrounding context sent to a translation service.
///
/// `text` is what should be translated. `before` and `after` are only for
/// disambiguating its meaning; they are not part of the translated result.
#[derive(Serialize, Deserialize)]
pub struct TranslationRequest {
    #[serde(with = "language_tag")]
    pub from_language: LanguageTag,
    #[serde(with = "language_tag")]
    pub to_language: LanguageTag,
    pub text: String,
    pub before: String,
    pub after: String,
}

impl TranslationRequest {
    pub fn from_selection<D: document::Document>(
        selection: &Selection<D>,
        from_language: LanguageTag,
        to_language: LanguageTag,
    ) -> Self {
        Self {
            from_language,
            to_language,
            text: selection.text().to_owned(),
            before: selection.before().to_owned(),
            after: selection.after().to_owned(),
        }
    }

    pub fn as_prompt(&self) -> String {
        todo!()
    }
}

#[derive(Serialize, Deserialize)]
pub struct TranslationResponse {
    pub translation: String,
}
