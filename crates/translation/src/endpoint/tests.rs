use std::str::FromStr;

use reqwest::Url;

use super::{EndpointTemplate, InvalidEndpointTemplate};

fn template(input: &str) -> EndpointTemplate {
    EndpointTemplate::parse(input).unwrap()
}

#[test]
fn resolves_templates_without_a_placeholder_unchanged() {
    let endpoint = template("https://api.openai.com/v1/chat/completions");

    assert_eq!(
        endpoint.resolve("gpt-4o-mini"),
        Url::parse("https://api.openai.com/v1/chat/completions").unwrap()
    );
    assert_eq!(
        endpoint.resolve("a completely different model"),
        Url::parse("https://api.openai.com/v1/chat/completions").unwrap()
    );
}

#[test]
fn resolves_model_placeholders_in_paths_queries_and_fragments() {
    let endpoint = template("https://example.com:8443/v1/{model}/messages?model={model}#{model}");

    let resolved = endpoint.resolve("my-model");

    assert_eq!(resolved.path(), "/v1/my-model/messages");
    assert_eq!(resolved.port(), Some(8443));
    assert_eq!(resolved.query(), Some("model=my-model"));
    assert_eq!(resolved.fragment(), Some("my-model"));
}

#[test]
fn percent_encodes_model_values_on_substitution() {
    let endpoint = template("https://example.com/v1/{model}/messages?model={model}");
    let model = "a b/c?d&e#f%g";

    let resolved = endpoint.resolve(model);

    assert_eq!(resolved.path(), "/v1/a%20b%2Fc%3Fd%26e%23f%25g/messages");
    assert_eq!(resolved.query(), Some("model=a%20b%2Fc%3Fd%26e%23f%25g"));
}

#[test]
fn preserves_unreserved_model_characters() {
    let endpoint = template("https://example.com/models/{model}:generateContent");

    let resolved = endpoint.resolve("deepseek-v4.1_flash~1214");

    assert_eq!(
        resolved.as_str(),
        "https://example.com/models/deepseek-v4.1_flash~1214:generateContent"
    );
}

#[test]
fn already_encoded_braces_are_literal_text() {
    let endpoint = template("https://example.com/v1/%7Bmodel%7D/{model}");

    let resolved = endpoint.resolve("chosen");

    assert_eq!(
        resolved.as_str(),
        "https://example.com/v1/%7Bmodel%7D/chosen"
    );
}

#[test]
fn from_str_matches_parse_and_as_str_returns_the_template() {
    let input = "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent";
    let endpoint = EndpointTemplate::from_str(input).unwrap();

    assert_eq!(endpoint, EndpointTemplate::parse(input).unwrap());
    assert_eq!(endpoint.as_str(), input);
}

#[test]
fn accepts_http_and_https_but_rejects_other_schemes() {
    assert!(EndpointTemplate::parse("http://localhost:11434/v1/chat/completions").is_ok());
    assert!(EndpointTemplate::parse("https://example.com/v1").is_ok());

    for invalid in [
        "ftp://example.com/v1",
        "file:///tmp/endpoint",
        "example.com/v1",
        "/v1/messages",
        "https:///v1/messages",
    ] {
        assert_eq!(
            EndpointTemplate::parse(invalid),
            Err(InvalidEndpointTemplate),
            "input: {invalid:?}",
        );
    }
}

#[test]
fn rejects_malformed_and_unknown_placeholders() {
    for invalid in [
        "",
        " https://example.com/v1",
        "https://example.com/v1 ",
        "https://example.com/v1/{api_key}",
        "https://example.com/v1/{model",
        "https://example.com/v1/model}",
        "https://example.com/v1/{model}}",
        "https://example.com/v1/{{model}}",
        "https://example.com/v1/{}",
        "https://example.com/v1/{Model}",
        "https://example.com/v1/{model} {model}",
        "https://example.com/v1/{model}\n",
    ] {
        assert_eq!(
            EndpointTemplate::parse(invalid),
            Err(InvalidEndpointTemplate),
            "input: {invalid:?}",
        );
    }
}

#[test]
fn rejects_placeholders_in_the_authority() {
    for invalid in [
        "https://{model}.example.com/v1",
        "https://user:{model}@example.com/v1",
        "https://example.com:{model}/v1",
    ] {
        assert_eq!(
            EndpointTemplate::parse(invalid),
            Err(InvalidEndpointTemplate),
            "input: {invalid:?}",
        );
    }
}
