use std::{future::Future, pin::Pin};

use document::{LanguageTag, Selection};
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

mod language_tag {
    use document::LanguageTag;
    use serde::Serializer;

    pub fn serialize<S: Serializer>(tag: &LanguageTag, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(tag.as_str())
    }
}

/// The selected text and surrounding context sent to a translation service.
///
/// `text` is what should be translated. `before` and `after` are only for
/// disambiguating its meaning; they are not part of the translated result.
#[derive(Serialize)]
pub struct TranslationRequest {
    #[serde(with = "language_tag")]
    from_language: LanguageTag,
    #[serde(with = "language_tag")]
    to_language: LanguageTag,
    text: String,
    before: String,
    after: String,
}

impl TranslationRequest {
    pub fn new(
        from_language: LanguageTag,
        to_language: LanguageTag,
        text: String,
        before: String,
        after: String,
    ) -> Result<Self, InvalidLanguagePair> {
        if from_language.as_str() == "und" || to_language.as_str() == "und" {
            return Err(InvalidLanguagePair);
        }
        Ok(Self {
            from_language,
            to_language,
            text,
            before,
            after,
        })
    }

    pub fn from_selection<D: document::Document>(
        selection: &Selection<D>,
        from_language: LanguageTag,
        to_language: LanguageTag,
    ) -> Result<Self, InvalidLanguagePair> {
        Self::new(
            from_language,
            to_language,
            selection.text().to_owned(),
            selection.before().to_owned(),
            selection.after().to_owned(),
        )
    }

    pub fn from_language(&self) -> &LanguageTag {
        &self.from_language
    }

    pub fn to_language(&self) -> &LanguageTag {
        &self.to_language
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn before(&self) -> &str {
        &self.before
    }

    pub fn after(&self) -> &str {
        &self.after
    }

    pub fn as_prompt(&self) -> String {
        todo!()
    }
}

/// A request cannot translate from or into an undetermined language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("translation languages must not be undetermined")]
pub struct InvalidLanguagePair;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationResponse {
    pub translation: String,
}

/// A boxed future returned by [`TranslationService::translate`].
pub type TranslationFuture<'a, E> =
    Pin<Box<dyn Future<Output = Result<TranslationResponse, E>> + Send + 'a>>;

/// A provider that translates reader selections.
pub trait TranslationService: Send + Sync {
    /// The error returned when a translation cannot be produced.
    type Error;

    /// Translates the selected text in `request`.
    fn translate<'a>(
        &'a self,
        request: &'a TranslationRequest,
    ) -> TranslationFuture<'a, Self::Error>;
}
