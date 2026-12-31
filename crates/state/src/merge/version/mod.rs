#[cfg(test)]
mod tests;

use crate::{EventHash, LamportCounter};

/// Total order of an event's contribution to mergeable state.
///
/// Versions compare by Lamport counter first, then by event hash as unsigned
/// bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventVersion {
    lamport: LamportCounter,
    hash: EventHash,
}

impl EventVersion {
    /// Creates a version from an event's Lamport counter and content hash.
    pub const fn new(lamport: LamportCounter, hash: EventHash) -> Self {
        Self { lamport, hash }
    }

    /// The event's Lamport counter.
    pub const fn lamport(self) -> LamportCounter {
        self.lamport
    }

    /// The event's content hash.
    pub const fn hash(self) -> EventHash {
        self.hash
    }
}
