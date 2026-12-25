//! Restricted, canonical event values.

mod value;

pub use value::{EventInteger, EventMap, EventMapError, EventValue};

#[cfg(test)]
mod tests;
