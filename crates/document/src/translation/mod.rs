use serde::Serialize;

use crate::{Document, LanguageTag, selection::Selection};

#[cfg(test)]
mod tests;

/// The selected text and surrounding context sent to a translation service.
///
/// `text` is what should be translated. `before` and `after` are only for
/// disambiguating its meaning; they are not part of the translated result.
#[derive(Serialize)]
pub struct TranslationRequest {
    pub from_language: LanguageTag,
    pub to_language: LanguageTag,
    pub text: String,
    pub before: String,
    pub after: String,
}

impl TranslationRequest {
    pub fn from_selection<D: Document>(
        selection: &Selection<D>,
        from_language: LanguageTag,
        to_language: LanguageTag,
    ) -> Self {
        Self {
            from_language,
            to_language,
            text: selection.text.clone(),
            before: selection.before.clone(),
            after: selection.after.clone(),
        }
    }
}
