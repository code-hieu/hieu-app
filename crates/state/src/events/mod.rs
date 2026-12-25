//! Restricted, canonical event values.

mod codec;
mod counters;
mod value;

pub use codec::{
    EventCodecError, MAX_EVENT_VALUE_BYTES, MAX_EVENT_VALUE_DEPTH, decode_event_value,
    encode_event_value,
};
pub use counters::{ActorSeq, LamportCounter};
pub use value::{EventInteger, EventMap, EventMapError, EventValue};

#[cfg(test)]
mod tests;
