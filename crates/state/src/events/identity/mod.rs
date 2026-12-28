#[cfg(test)]
mod tests;

use std::fmt;

use crate::{ActorId, ActorSeq};

/// Position of an event in one actor's append-only stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventKey {
    actor: ActorId,
    seq: ActorSeq,
}

impl EventKey {
    /// Creates a key from its actor and sequence.
    pub const fn new(actor: ActorId, seq: ActorSeq) -> Self {
        Self { actor, seq }
    }

    /// The actor that authored the event.
    pub const fn actor(self) -> ActorId {
        self.actor
    }

    /// The sequence within that actor's stream.
    pub const fn seq(self) -> ActorSeq {
        self.seq
    }
}

impl fmt::Display for EventKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.actor, self.seq.get())
    }
}
