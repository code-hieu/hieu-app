#[cfg(test)]
mod tests;

use std::{fmt, str::FromStr};

use thiserror::Error;

/// Supported document formats for `document.created` schema version 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentFormat {
    Epub,
    Txt,
}

impl DocumentFormat {
    /// Returns the stable wire identifier for this format.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Txt => "txt",
        }
    }
}

impl FromStr for DocumentFormat {
    type Err = DocumentFormatError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "epub" => Ok(Self::Epub),
            "txt" => Ok(Self::Txt),
            _ => Err(DocumentFormatError::Unknown),
        }
    }
}

impl fmt::Display for DocumentFormat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Why a document format string is not supported by schema version 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DocumentFormatError {
    #[error("unknown document format")]
    Unknown,
}
