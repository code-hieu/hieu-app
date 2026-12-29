use icu_properties::{CodePointMapData, props::GeneralCategory};
use proptest::prelude::*;

use super::{MAX_PROVIDER_MESSAGE_CHARS, ProviderMessage};

const REDACTION_MARKER: &str = "[redacted]";

fn secret_char() -> impl Strategy<Value = char> {
    prop_oneof![
        proptest::char::range('a', 'z'),
        proptest::char::range('A', 'Z'),
        proptest::char::range('0', '9'),
        proptest::sample::select(vec!['_', '-', 'é', '字', '😀']),
    ]
}

fn secret() -> impl Strategy<Value = String> {
    proptest::collection::vec(secret_char(), 1..=12)
        .prop_map(|chars| chars.into_iter().collect::<String>())
        .prop_filter(
            "secret must not occur inside the redaction marker",
            |secret| !REDACTION_MARKER.contains(secret.as_str()),
        )
}

fn separator() -> impl Strategy<Value = String> {
    proptest::sample::select(vec![
        "",
        " ",
        "\n",
        "\t",
        "\r\n",
        "\0",
        "\u{1b}[31m",
        "\u{1b}]0;title\u{07}",
        "\u{1b}",
        "\u{200b}",
        "\u{200c}",
        "\u{200d}",
        "\u{202e}",
        "\u{2066}",
        "\u{feff}",
        "\u{00ad}",
        "\u{e0020}",
    ])
    .prop_map(str::to_owned)
}

fn wrapper() -> impl Strategy<Value = String> {
    proptest::sample::select(vec![
        "",
        "Bearer ",
        "Authorization: Bearer ",
        "sk-",
        "x-api-key: ",
    ])
    .prop_map(str::to_owned)
}

fn noise() -> impl Strategy<Value = String> {
    proptest::collection::vec(
        prop_oneof![
            proptest::char::range('a', 'z'),
            proptest::sample::select(vec![
                ' ', '\t', '\n', '\u{1b}', '\u{200b}', '\u{202e}', '<', '>', '"', '\'', ']',
            ]),
        ],
        0..=8,
    )
    .prop_map(|chars| chars.into_iter().collect::<String>())
}

#[test]
fn redacts_common_secret_markers_and_exposes_sanitized_text() {
    let message = ProviderMessage::sanitize("Bearer abc123", &[]);
    assert_eq!(message.as_str(), "[redacted]");
    assert_eq!(AsRef::<str>::as_ref(&message), "[redacted]");
    assert_eq!(format!("{message}"), "[redacted]");
}

#[test]
fn common_secret_markers_respect_word_boundaries_and_delimiters() {
    let cases = [
        ("fooBearer abc123", "fooBearer abc123"),
        ("a_Bearer abc123", "a_Bearer abc123"),
        ("a-Bearer abc123", "a-Bearer abc123"),
        ("Bearer abc123,rest", "[redacted],rest"),
        ("sk-abc'def", "[redacted]'def"),
        ("Bearer abc123;rest", "[redacted];rest"),
        ("Bearer abc123)rest", "[redacted])rest"),
    ];
    for (raw, expected) in cases {
        assert_eq!(
            ProviderMessage::sanitize(raw, &[]).as_str(),
            expected,
            "raw: {raw}"
        );
    }
}

#[test]
fn strips_osc_ansi_escapes_with_bel_and_st_terminators() {
    for raw in [
        "\u{1b}]0;title\u{07}error",
        "\u{1b}]0;title\u{1b}\\error",
        "\u{1b}]0;a\\\\b\u{07}error",
        "\u{1b}]0;unterminated",
    ] {
        let expected = if raw.contains("error") { "error" } else { "" };
        assert_eq!(
            ProviderMessage::sanitize(raw, &[]).as_str(),
            expected,
            "raw: {raw:?}"
        );
    }
}

proptest! {
    #[test]
    fn sanitized_output_is_bounded(
        raw in any::<String>(),
        secret in secret(),
        separator in separator(),
        split_percent in 0usize..=100,
        repeats in 1usize..=40,
    ) {
        let secret_chars: Vec<char> = secret.chars().collect();
        let split = secret_chars.len() * split_percent / 100;
        let first: String = secret_chars[..split].iter().collect();
        let second: String = secret_chars[split..].iter().collect();
        let input = format!(
            "{}{} {}{}{raw}",
            secret.repeat(repeats),
            first,
            separator,
            second
        );

        let sanitized = ProviderMessage::sanitize(&input, &[secret.as_str()]);
        let output = sanitized.as_str();
        let len = output.chars().count();
        prop_assert!(len <= MAX_PROVIDER_MESSAGE_CHARS + 1);
        if len > MAX_PROVIDER_MESSAGE_CHARS {
            prop_assert_eq!(output.chars().last(), Some('…'));
        }
    }

    #[test]
    fn sanitized_output_is_display_safe(raw in any::<String>()) {
        let sanitized = ProviderMessage::sanitize(&raw, &[]);
        let output = sanitized.as_str();
        let general_category = CodePointMapData::<GeneralCategory>::new();
        for character in output.chars() {
            if character.is_whitespace() {
                prop_assert_eq!(character, ' ');
            } else {
                prop_assert!(!character.is_control());
                prop_assert_ne!(general_category.get(character), GeneralCategory::Format);
            }
        }
        prop_assert_eq!(output.trim(), output);
        prop_assert!(!output.contains("  "));
    }

    #[test]
    fn sanitized_output_redacts_configured_secrets(
        secret in secret(),
        wrapper in wrapper(),
        separator in separator(),
        prefix in noise(),
        suffix in noise(),
        split_percent in 0usize..=100,
    ) {
        let secret_chars: Vec<char> = secret.chars().collect();
        let split = secret_chars.len() * split_percent / 100;
        let first: String = secret_chars[..split].iter().collect();
        let second: String = secret_chars[split..].iter().collect();
        let raw = format!("{prefix}{wrapper}{secret} {suffix}{first}{separator}{second}");

        let sanitized = ProviderMessage::sanitize(&raw, &[secret.as_str()]);
        prop_assert!(
            !sanitized.as_str().contains(secret.as_str()),
            "secret {:?} leaked in {:?} from raw {:?}",
            secret,
            sanitized.as_str(),
            raw
        );
    }

    #[test]
    fn sanitization_is_idempotent(
        raw in any::<String>(),
        secrets in proptest::collection::vec(secret(), 0..=3),
    ) {
        let secrets: Vec<&str> = secrets.iter().map(String::as_str).collect();
        let once = ProviderMessage::sanitize(&raw, &secrets);
        let twice = ProviderMessage::sanitize(once.as_str(), &secrets);
        prop_assert_eq!(twice.as_str(), once.as_str());
    }
}
