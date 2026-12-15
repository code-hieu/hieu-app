use crate::{TranslationError, TranslationResponse};

#[cfg(test)]
mod tests;

/// Parses provider model content into a non-empty translation response.
///
/// Accepts an optional surrounding Markdown fence and rejects empty results.
pub(crate) fn parse_translation_json(
    content: &str,
) -> Result<TranslationResponse, TranslationError> {
    let content = strip_markdown_fence(content);
    let response: TranslationResponse =
        serde_json::from_str(content).map_err(|_| TranslationError::InvalidResponse)?;
    if response.translation.trim().is_empty() {
        return Err(TranslationError::InvalidResponse);
    }
    Ok(response)
}

fn strip_markdown_fence(content: &str) -> &str {
    let trimmed = content.trim();
    let Some(rest) = trimmed.strip_prefix("```") else {
        return trimmed;
    };
    let Some(rest) = rest.trim_end().strip_suffix("```") else {
        return trimmed;
    };
    let rest = rest.trim();
    if rest.starts_with('{') {
        return rest;
    }
    if let Some((label, body)) = rest.split_once(char::is_whitespace)
        && is_fence_label(label)
    {
        return body.trim();
    }
    if let Some(brace) = rest.find('{')
        && is_fence_label(&rest[..brace])
    {
        return &rest[brace..];
    }
    rest
}

fn is_fence_label(label: &str) -> bool {
    label.starts_with(|character: char| character.is_ascii_alphabetic())
        && label.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '+')
        })
}
