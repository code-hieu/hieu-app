//! Replica identities for locally authored events.
//!
//! An actor ID identifies one writable local library store's event stream. It is
//! generated once when that store is initialized, before its first local event,
//! and remains unchanged across restarts and upgrades.
//!
//! A restored backup or cloned store that may coexist with another writable copy
//! gets a new actor ID before it writes. Moving a store while no writable copy
//! remains may retain its actor. Syncing and peer transfers do not create actors.

use std::fmt;

use uuid::Uuid;

#[cfg(test)]
mod tests;

/// Random UUID identifying one writable local library store's event stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActorId(Uuid);

impl ActorId {
    /// Generates a new random actor ID for a newly initialized writable store.
    pub fn generate() -> Self {
        Self(Uuid::new_v4())
    }

    /// Wraps a stored UUID when reopening an existing store.
    pub const fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    /// Returns the underlying UUID for storage or protocol encoding.
    pub const fn as_uuid(self) -> Uuid {
        self.0
    }
}

impl fmt::Display for ActorId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
