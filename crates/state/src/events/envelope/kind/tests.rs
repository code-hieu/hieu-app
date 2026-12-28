use crate::{EventType, EventTypeError, MAX_EVENT_TYPE_LEN, SchemaVersion};

#[test]
fn schema_versions_must_be_positive() {
    assert_eq!(SchemaVersion::new(0), None);
    assert_eq!(SchemaVersion::new(1).unwrap().get(), 1);
    assert_eq!(SchemaVersion::new(u16::MAX).unwrap().get(), u16::MAX);
}

#[test]
fn event_type_accepts_only_stable_wire_identifiers() {
    for valid in [
        "created",
        "document.created",
        "state_v2.document_created",
        "a.b.c",
    ] {
        let event_type = EventType::new(valid).unwrap();
        assert_eq!(event_type.as_str(), valid);
        assert_eq!(event_type.to_string(), valid);
        assert_eq!(valid.parse::<EventType>().unwrap(), event_type);
    }

    for (invalid, expected) in [
        ("", EventTypeError::Empty),
        ("document..created", EventTypeError::InvalidSegment),
        (".document", EventTypeError::InvalidSegment),
        ("document.", EventTypeError::InvalidSegment),
        ("Document.created", EventTypeError::InvalidSegment),
        ("document-created", EventTypeError::InvalidSegment),
        ("document.1created", EventTypeError::InvalidSegment),
        ("document.créé", EventTypeError::InvalidSegment),
    ] {
        assert_eq!(EventType::new(invalid), Err(expected), "input: {invalid:?}");
    }

    let too_long = "a".repeat(MAX_EVENT_TYPE_LEN + 1);
    assert_eq!(
        EventType::new(&too_long),
        Err(EventTypeError::TooLong {
            limit: MAX_EVENT_TYPE_LEN
        })
    );
    assert!(EventType::new(&"a".repeat(MAX_EVENT_TYPE_LEN)).is_ok());
}

#[test]
fn unknown_valid_event_types_are_preserved_verbatim() {
    let future = EventType::new("future_kind.new_event").unwrap();
    assert_eq!(future.as_str(), "future_kind.new_event");
}
