use std::fmt;

const MAX_PROVIDER_MESSAGE_CHARS: usize = 200;
const COMMON_SECRET_MARKERS: &[&str] = &[
    "Bearer ", "bearer ", "Basic ", "basic ", "AKIA", "ASIA", "sk-", "AIza",
];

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

        let mut text = raw.to_owned();
        for secret in secrets {
            text = text.replace(secret, "[redacted]");
        }
        text = redact_common_tokens(&text);
        text = strip_ansi_escapes(&text);

        let mut cleaned = String::with_capacity(text.len());
        let mut pending_space = false;
        for character in text.chars() {
            if character.is_whitespace() {
                pending_space = !cleaned.is_empty();
            } else if character.is_control() || is_format_control(character) {
                continue;
            } else {
                if pending_space {
                    cleaned.push(' ');
                    pending_space = false;
                }
                cleaned.push(character);
            }
        }

        let mut characters = cleaned.chars();
        let mut truncated: String = characters
            .by_ref()
            .take(MAX_PROVIDER_MESSAGE_CHARS)
            .collect();
        if characters.next().is_some() {
            truncated.push('…');
        }
        Self(truncated)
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

fn redact_common_tokens(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((position, marker_len)) = find_next_secret_marker(rest) {
        output.push_str(&rest[..position]);
        let after_marker = &rest[position + marker_len..];
        let token_len = after_marker
            .char_indices()
            .take_while(|&(_, character)| {
                !character.is_whitespace()
                    && !matches!(character, '"' | '\'' | ',' | ';' | ')' | ']' | '}')
            })
            .map(|(index, character)| index + character.len_utf8())
            .last()
            .unwrap_or(0);
        output.push_str("[redacted]");
        rest = &after_marker[token_len..];
    }
    output.push_str(rest);
    output
}

fn find_next_secret_marker(text: &str) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for marker in COMMON_SECRET_MARKERS {
        if let Some(position) = find_valid_marker(text, marker)
            && best.is_none_or(|(best_position, _)| position < best_position)
        {
            best = Some((position, marker.len()));
        }
    }
    best
}

fn find_valid_marker(text: &str, marker: &str) -> Option<usize> {
    let mut search_start = 0;
    while let Some(relative) = text[search_start..].find(marker) {
        let position = search_start + relative;
        let boundary = text[..position]
            .chars()
            .next_back()
            .is_none_or(|character| {
                !character.is_alphanumeric() && character != '_' && character != '-'
            });
        if boundary {
            return Some(position);
        }
        search_start = position + marker.len();
    }
    None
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

fn is_format_control(character: char) -> bool {
    matches!(
        character,
        '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
    )
}
