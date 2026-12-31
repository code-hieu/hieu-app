#[cfg(test)]
mod tests;

use super::EventVersion;

/// Last-writer-wins register ordered by [`EventVersion`].
///
/// Two registers with equal versions represent the same event and must carry
/// the same value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lww<T> {
    value: T,
    version: EventVersion,
}

impl<T> Lww<T> {
    /// Creates a register holding `value` at `version`.
    pub const fn new(value: T, version: EventVersion) -> Self {
        Self { value, version }
    }

    /// Returns the register value.
    pub const fn value(&self) -> &T {
        &self.value
    }

    /// Returns the version that wrote the current value.
    pub const fn version(&self) -> EventVersion {
        self.version
    }

    /// Consumes the register and returns its value.
    pub fn into_value(self) -> T {
        self.value
    }

    /// Merges another register into this one, keeping the greater version.
    pub fn merge_assign(&mut self, other: Self) {
        if other.version > self.version {
            *self = other;
        }
    }

    /// Returns the register with the greater version.
    pub fn merge(mut self, other: Self) -> Self {
        self.merge_assign(other);
        self
    }
}
