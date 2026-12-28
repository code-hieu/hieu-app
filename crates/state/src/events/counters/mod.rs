#[cfg(test)]
mod tests;

/// Positive, contiguous position of an event in one actor's stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ActorSeq(u64);

impl ActorSeq {
    /// Creates a sequence number, rejecting zero.
    pub const fn new(value: u64) -> Option<Self> {
        if value == 0 { None } else { Some(Self(value)) }
    }

    /// The first sequence number, one.
    pub const fn first() -> Self {
        Self(1)
    }

    /// Returns the numeric sequence value.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Returns the next sequence, or `None` on overflow.
    pub const fn next(self) -> Option<Self> {
        match self.0.checked_add(1) {
            Some(value) => Some(Self(value)),
            None => None,
        }
    }
}

/// Local Lamport clock value or the value recorded in an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LamportCounter(u64);

impl LamportCounter {
    /// The initial clock value.
    pub const fn zero() -> Self {
        Self(0)
    }

    /// Creates a counter with the given value.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the numeric value.
    pub const fn get(self) -> u64 {
        self.0
    }

    /// Advances the clock and returns its new value, or `None` on overflow.
    pub fn tick(&mut self) -> Option<Self> {
        let next = self.0.checked_add(1)?;
        self.0 = next;
        Some(*self)
    }

    /// Advances the clock to at least the observed remote counter.
    pub fn observe(&mut self, remote: Self) {
        self.0 = self.0.max(remote.0);
    }
}
