//! Local log positions and ordered stored-event records.

#[cfg(test)]
mod tests;

use crate::StoredEvent;

/// Largest position representable in persistent storage.
const MAX_POSITION: u64 = i64::MAX as u64;

/// Local insertion position of an event in this store's log.
///
/// Positions are local-only and never encoded into events or synchronized.
/// Zero represents a cursor before all events; stored events start at one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LogPosition(u64);

impl LogPosition {
    /// The cursor position before any events have been processed.
    pub const fn zero() -> Self {
        Self(0)
    }

    /// Creates a position, rejecting values above `i64::MAX`.
    pub const fn new(value: u64) -> Option<Self> {
        if value > MAX_POSITION {
            None
        } else {
            Some(Self(value))
        }
    }

    /// The first stored event position, one.
    pub const fn first() -> Self {
        Self(1)
    }

    /// Returns the numeric position.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns the next position, or `None` on overflow.
    pub const fn next(self) -> Option<Self> {
        match self.0.checked_add(1) {
            Some(value) if value <= MAX_POSITION => Some(Self(value)),
            _ => None,
        }
    }
}

/// A stored event paired with its local insertion position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedEvent {
    position: LogPosition,
    event: StoredEvent,
}

impl LoggedEvent {
    /// Pairs a stored event with its local insertion position.
    pub const fn new(position: LogPosition, event: StoredEvent) -> Self {
        Self { position, event }
    }

    /// The event's local insertion position.
    pub const fn position(&self) -> LogPosition {
        self.position
    }

    /// The stored immutable event.
    pub const fn event(&self) -> &StoredEvent {
        &self.event
    }

    /// Consumes the logged event and returns the stored event.
    pub fn into_event(self) -> StoredEvent {
        self.event
    }
}
