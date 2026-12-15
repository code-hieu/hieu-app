use std::str::FromStr;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::Url;

#[cfg(test)]
mod tests;

const MODEL_PLACEHOLDER: &str = "{model}";
const MODEL_MARKER: &str = "endpointmodelplaceholder";
const MODEL_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// A URL template that may contain `{model}` placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointTemplate(String);

/// The endpoint template is malformed or uses an unsupported placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid endpoint template")]
pub struct InvalidEndpointTemplate;

impl EndpointTemplate {
    /// Parses a URL template. Only `{model}` placeholders are supported.
    pub fn parse(input: &str) -> Result<Self, InvalidEndpointTemplate> {
        if input.is_empty()
            || input.trim() != input
            || input
                .chars()
                .any(|character| character.is_whitespace() || character.is_control())
        {
            return Err(InvalidEndpointTemplate);
        }

        validate_placeholders(input)?;

        let Some((scheme, rest)) = input.split_once("://") else {
            return Err(InvalidEndpointTemplate);
        };
        if scheme.is_empty() || rest.is_empty() || rest.starts_with('/') {
            return Err(InvalidEndpointTemplate);
        }

        let probe = Url::parse(&input.replace(MODEL_PLACEHOLDER, MODEL_MARKER))
            .map_err(|_| InvalidEndpointTemplate)?;
        if !matches!(probe.scheme(), "http" | "https") || probe.host_str().is_none() {
            return Err(InvalidEndpointTemplate);
        }
        if probe
            .host_str()
            .is_some_and(|host| host.contains(MODEL_MARKER))
            || probe.username().contains(MODEL_MARKER)
            || probe
                .password()
                .is_some_and(|password| password.contains(MODEL_MARKER))
        {
            return Err(InvalidEndpointTemplate);
        }

        Ok(Self(input.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Substitutes the percent-encoded model into the template.
    pub fn resolve(&self, model: &str) -> Url {
        let encoded = utf8_percent_encode(model, MODEL_ENCODE_SET).to_string();
        let rendered = self.0.replace(MODEL_PLACEHOLDER, &encoded);
        Url::parse(&rendered).expect("validated endpoint template must resolve")
    }
}

impl FromStr for EndpointTemplate {
    type Err = InvalidEndpointTemplate;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::parse(input)
    }
}

fn validate_placeholders(input: &str) -> Result<(), InvalidEndpointTemplate> {
    let mut rest = input;
    loop {
        let Some(start) = rest.find(['{', '}']) else {
            return Ok(());
        };
        if rest[start..].starts_with('}') {
            return Err(InvalidEndpointTemplate);
        }
        let Some(remaining) = rest[start + 1..].strip_prefix("model}") else {
            return Err(InvalidEndpointTemplate);
        };
        rest = remaining;
    }
}
