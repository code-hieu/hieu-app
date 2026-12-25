use ciborium::Value;
use thiserror::Error;

use super::{EventInteger, EventValue};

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
