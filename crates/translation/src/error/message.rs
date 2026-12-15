use std::fmt;

use icu_properties::{CodePointMapData, props::GeneralCategory};

#[cfg(test)]
mod tests;

const MAX_PROVIDER_MESSAGE_CHARS: usize = 200;
const REDACTION_MARKER: &str = "[redacted]";
const COMMON_SECRET_MARKERS: &[&str] = &[
    "Bearer ", "bearer ", "Basic ", "basic ", "AKIA", "ASIA", "sk-", "AIza",
];

enum Piece<'a> {
    Text(&'a str),
    Redacted,
}

/// A sanitized, untrusted-provider message intended for plain-text display only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderMessage(String);

impl ProviderMessage {
    /// Sanitizes provider error text before wrapping it for display.
    pub(crate) fn sanitize(raw: &str, secrets: &[&str]) -> Self {
        let mut secrets: Vec<&str> = secrets
            .iter()
            .copied()
            .filter(|secret| !secret.is_empty())
            .collect();
        secrets.sort_unstable_by_key(|secret| std::cmp::Reverse(secret.len()));

        let text = strip_ansi_escapes(raw);
        let general_category = CodePointMapData::<GeneralCategory>::new();
        let mut cleaned = String::with_capacity(text.len());
        let mut pending_space = false;
        for character in text.chars() {
            if character.is_whitespace() {
                pending_space = !cleaned.is_empty();
            } else if character.is_control()
                || general_category.get(character) == GeneralCategory::Format
            {
                continue;
            } else {
                if pending_space {
                    cleaned.push(' ');
                    pending_space = false;
                }
                cleaned.push(character);
            }
        }

        let pieces = redact_pieces(&cleaned, &secrets);
        Self(render_bounded(&pieces))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for ProviderMessage {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for ProviderMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

fn redact_pieces<'a>(text: &'a str, secrets: &[&str]) -> Vec<Piece<'a>> {
    let mut pieces = Vec::new();
    let mut text_start = 0;
    let mut position = 0;
    while position < text.len() {
        let rest = &text[position..];
        let secret_match = secrets
            .iter()
            .find_map(|secret| rest.starts_with(secret).then_some(secret.len()));
        let common_token_match = common_token_match(text, position);
        let matched = match (secret_match, common_token_match) {
            (Some(secret), Some(common)) => Some(secret.max(common)),
            (Some(secret), None) => Some(secret),
            (None, Some(common)) => Some(common),
            (None, None) => None,
        };

        if let Some(matched) = matched {
            if text_start < position {
                pieces.push(Piece::Text(&text[text_start..position]));
            }
            pieces.push(Piece::Redacted);
            position += matched;
            text_start = position;
        } else {
            let character = rest.chars().next().expect("position is inside text");
            position += character.len_utf8();
        }
    }
    if text_start < text.len() {
        pieces.push(Piece::Text(&text[text_start..]));
    }
    pieces
}

fn common_token_match(text: &str, position: usize) -> Option<usize> {
    let boundary = text[..position]
        .chars()
        .next_back()
        .is_none_or(|character| {
            !character.is_alphanumeric() && character != '_' && character != '-'
        });
    if !boundary {
        return None;
    }

    let rest = &text[position..];
    let marker_len = COMMON_SECRET_MARKERS
        .iter()
        .filter(|marker| rest.starts_with(**marker))
        .map(|marker| marker.len())
        .max()?;
    let after_marker = &rest[marker_len..];
    let token_len = after_marker
        .char_indices()
        .take_while(|&(_, character)| {
            !character.is_whitespace()
                && !matches!(character, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
        })
        .map(|(index, character)| index + character.len_utf8())
        .last()
        .unwrap_or(0);
    Some(marker_len + token_len)
}

fn render_bounded(pieces: &[Piece<'_>]) -> String {
    let marker_chars = REDACTION_MARKER.chars().count();
    let mut output = String::with_capacity(MAX_PROVIDER_MESSAGE_CHARS + 1);
    let mut output_chars = 0;
    let mut truncated = false;

    'pieces: for piece in pieces {
        match piece {
            Piece::Text(text) => {
                for character in text.chars() {
                    if output_chars == MAX_PROVIDER_MESSAGE_CHARS {
                        truncated = true;
                        break 'pieces;
                    }
                    output.push(character);
                    output_chars += 1;
                }
            }
            Piece::Redacted => {
                if output_chars + marker_chars > MAX_PROVIDER_MESSAGE_CHARS {
                    truncated = true;
                    break 'pieces;
                }
                output.push_str(REDACTION_MARKER);
                output_chars += marker_chars;
            }
        }
    }

    if truncated {
        output.push('…');
    }
    output
}

fn strip_ansi_escapes(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if character != '\u{1b}' {
            output.push(character);
            continue;
        }
        match characters.peek().copied() {
            Some('[') => {
                characters.next();
                for next in characters.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            Some(']') => {
                characters.next();
                while let Some(next) = characters.next() {
                    if next == '\u{07}' {
                        break;
                    }
                    if next == '\u{1b}' && characters.peek() == Some(&'\\') {
                        characters.next();
                        break;
                    }
                }
            }
            Some(_) => {
                characters.next();
            }
            None => {}
        }
    }
    output
}
