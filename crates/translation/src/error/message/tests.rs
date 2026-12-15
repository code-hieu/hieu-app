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
}
