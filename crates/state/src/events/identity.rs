use std::fmt;

use crate::{ActorId, ActorSeq};

/// Content-addressed SHA-256 hash of an immutable event body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EventHash([u8; 32]);

impl EventHash {
    /// Wraps 32 hash bytes without recomputing them.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Returns the raw 32 hash bytes.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Formats the hash as lowercase hexadecimal.
    pub fn to_hex(&self) -> String {
        let mut output = String::with_capacity(64);
        for byte in self.0 {
            use std::fmt::Write as _;
            write!(output, "{byte:02x}").expect("writing to a String cannot fail");
        }
        output
    }
}

impl fmt::Display for EventHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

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
