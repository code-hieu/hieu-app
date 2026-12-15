use icu_properties::{CodePointMapData, props::GeneralCategory};
use proptest::prelude::*;

use super::{MAX_PROVIDER_MESSAGE_CHARS, ProviderMessage};

proptest! {
    #[test]
    fn sanitized_output_is_bounded(raw in any::<String>()) {
        let sanitized = ProviderMessage::sanitize(&raw, &[]);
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
}
