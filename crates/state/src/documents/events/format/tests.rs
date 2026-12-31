use super::{DocumentFormat, DocumentFormatError};

#[test]
fn document_format_round_trips_wire_strings() {
    for (format, wire) in [(DocumentFormat::Epub, "epub"), (DocumentFormat::Txt, "txt")] {
        assert_eq!(format.as_str(), wire);
        assert_eq!(format.to_string(), wire);
        assert_eq!(wire.parse::<DocumentFormat>().unwrap(), format);
    }
}

#[test]
fn document_format_rejects_unknown_strings() {
    for value in ["", "PDF", "Epub", "TXT", "epub ", "text", "réé"] {
        assert_eq!(
            value.parse::<DocumentFormat>(),
            Err(DocumentFormatError::Unknown),
            "input: {value:?}"
        );
    }
}
