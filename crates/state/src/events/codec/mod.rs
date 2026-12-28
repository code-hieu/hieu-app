//! Event value and envelope wire codecs.

#[cfg(test)]
mod tests;

mod envelope;
mod values;

pub use envelope::{
    DecodedEvent, EncodedEvent, EventDecodeError, TypedDecodeError, decode_event, decode_payload,
    encode_event, encode_event_body,
};
pub use values::{
    EventCodecError, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, decode_event_value,
    encode_event_value,
};
