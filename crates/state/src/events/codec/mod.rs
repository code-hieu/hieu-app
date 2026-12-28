//! Canonical CBOR encoding and strict decoding for restricted event values.

#[cfg(test)]
mod tests;

use ciborium::Value;
use thiserror::Error;

use super::{EventInteger, EventMap, EventMapError, EventValue};

/// Maximum nesting depth of arrays and maps in an event value.
pub const MAX_EVENT_VALUE_DEPTH: usize = 32;

/// Maximum canonical CBOR size of an encoded event value.
pub const MAX_EVENT_VALUE_BYTES: usize = 16 * 1024 * 1024;

/// Why an event value could not be canonically encoded.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EventCodecError {
    #[error("event value exceeds maximum nesting depth {limit}")]
    DepthLimit { limit: usize },
    #[error("encoded event value exceeds maximum size {limit} bytes")]
    SizeLimit { limit: usize },
    #[error("could not encode event value as CBOR: {0}")]
    Encode(String),
    #[error("could not decode event value from CBOR: {0}")]
    InvalidCbor(String),
    #[error("trailing bytes after event value")]
    TrailingBytes,
    #[error("disallowed CBOR value: {0}")]
    DisallowedValue(&'static str),
    #[error("event integer is outside the supported 64-bit range")]
    IntegerRange,
    #[error("event map keys must be text")]
    NonTextMapKey,
    #[error("duplicate event map key")]
    DuplicateMapKey,
    #[error("event value is not canonically encoded")]
    NonCanonical,
}

/// Encodes a restricted event value as canonical CBOR bytes.
pub fn encode_event_value(value: &EventValue) -> Result<Vec<u8>, EventCodecError> {
    validate_depth(value, 0)?;
    let cbor = to_cbor(value);
    let mut bytes = Vec::new();
    ciborium::into_writer(&cbor, &mut bytes)
        .map_err(|error| EventCodecError::Encode(error.to_string()))?;
    if bytes.len() > MAX_EVENT_VALUE_BYTES {
        return Err(EventCodecError::SizeLimit {
            limit: MAX_EVENT_VALUE_BYTES,
        });
    }
    Ok(bytes)
}

fn validate_depth(value: &EventValue, depth: usize) -> Result<(), EventCodecError> {
    if depth > MAX_EVENT_VALUE_DEPTH {
        return Err(EventCodecError::DepthLimit {
            limit: MAX_EVENT_VALUE_DEPTH,
        });
    }
    match value {
        EventValue::Array(items) => {
            for item in items {
                validate_depth(item, depth + 1)?;
            }
        }
        EventValue::Map(map) => {
            for (_, item) in map.iter() {
                validate_depth(item, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn to_cbor(value: &EventValue) -> Value {
    match value {
        EventValue::Null => Value::Null,
        EventValue::Bool(value) => Value::Bool(*value),
        EventValue::Integer(integer) => Value::Integer(integer_to_cbor(*integer)),
        EventValue::Text(text) => Value::Text(text.clone()),
        EventValue::Bytes(bytes) => Value::Bytes(bytes.clone()),
        EventValue::Array(items) => Value::Array(items.iter().map(to_cbor).collect()),
        EventValue::Map(map) => Value::Map(
            map.iter()
                .map(|(key, value)| (Value::Text(key.to_owned()), to_cbor(value)))
                .collect(),
        ),
    }
}

fn integer_to_cbor(integer: EventInteger) -> ciborium::value::Integer {
    if let Some(value) = integer.as_u64() {
        value.into()
    } else {
        integer
            .as_i64()
            .expect("negative event integers fit in i64")
            .into()
    }
}

/// Decodes canonical CBOR bytes into a restricted event value.
///
/// Rejects trailing data, disallowed CBOR types, duplicate or non-text map keys,
/// and any encoding that does not re-encode to the exact input bytes.
pub fn decode_event_value(bytes: &[u8]) -> Result<EventValue, EventCodecError> {
    if bytes.len() > MAX_EVENT_VALUE_BYTES {
        return Err(EventCodecError::SizeLimit {
            limit: MAX_EVENT_VALUE_BYTES,
        });
    }
    let mut input = bytes;
    let value: Value =
        ciborium::de::from_reader_with_recursion_limit(&mut input, MAX_EVENT_VALUE_DEPTH + 8)
            .map_err(|error| match error {
                ciborium::de::Error::RecursionLimitExceeded => EventCodecError::DepthLimit {
                    limit: MAX_EVENT_VALUE_DEPTH,
                },
                other => EventCodecError::InvalidCbor(other.to_string()),
            })?;
    if !input.is_empty() {
        return Err(EventCodecError::TrailingBytes);
    }

    let value = from_cbor(value, 0)?;
    if encode_event_value(&value)? != bytes {
        return Err(EventCodecError::NonCanonical);
    }
    Ok(value)
}

fn from_cbor(value: Value, depth: usize) -> Result<EventValue, EventCodecError> {
    if depth > MAX_EVENT_VALUE_DEPTH {
        return Err(EventCodecError::DepthLimit {
            limit: MAX_EVENT_VALUE_DEPTH,
        });
    }
    match value {
        Value::Null => Ok(EventValue::Null),
        Value::Bool(value) => Ok(EventValue::Bool(value)),
        Value::Integer(integer) => {
            if let Ok(value) = u64::try_from(integer) {
                Ok(EventValue::Integer(EventInteger::from_u64(value)))
            } else if let Ok(value) = i64::try_from(integer) {
                Ok(EventValue::Integer(EventInteger::from_i64(value)))
            } else {
                Err(EventCodecError::IntegerRange)
            }
        }
        Value::Text(text) => Ok(EventValue::Text(text)),
        Value::Bytes(bytes) => Ok(EventValue::Bytes(bytes)),
        Value::Array(items) => {
            let items = items
                .into_iter()
                .map(|item| from_cbor(item, depth + 1))
                .collect::<Result<_, _>>()?;
            Ok(EventValue::Array(items))
        }
        Value::Map(entries) => {
            let mut values = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                let Value::Text(key) = key else {
                    return Err(EventCodecError::NonTextMapKey);
                };
                values.push((key, from_cbor(value, depth + 1)?));
            }
            let map = EventMap::new(values).map_err(|error| match error {
                EventMapError::DuplicateKey => EventCodecError::DuplicateMapKey,
            })?;
            Ok(EventValue::Map(map))
        }
        Value::Float(_) => Err(EventCodecError::DisallowedValue("float")),
        Value::Tag(_, _) => Err(EventCodecError::DisallowedValue("tag")),
        _ => Err(EventCodecError::DisallowedValue("unsupported CBOR value")),
    }
}
