#[cfg(test)]
mod tests;

use super::{EventVersion, Lww};

/// Versioned optional value where `None` is an explicit, mergeable clear.
///
/// The version applies to the whole value, including a cleared state, so an
/// older write cannot resurrect a value after a newer clear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionalLww<T>(Lww<Option<T>>);

impl<T> OptionalLww<T> {
    /// Creates an optional register holding `value` at `version`.
    pub const fn set(value: T, version: EventVersion) -> Self {
        Self(Lww::new(Some(value), version))
    }

    /// Creates an optional register explicitly cleared at `version`.
    pub const fn clear(version: EventVersion) -> Self {
        Self(Lww::new(None, version))
    }

    /// Returns the current value, or `None` when explicitly cleared.
    pub fn value(&self) -> Option<&T> {
        self.0.value().as_ref()
    }

    /// Returns the version that last set or cleared this register.
    pub const fn version(&self) -> EventVersion {
        self.0.version()
    }

    /// Consumes the register and returns its current value.
    pub fn into_value(self) -> Option<T> {
        self.0.into_value()
    }

    /// Merges another optional register, keeping the greater version.
    pub fn merge_assign(&mut self, other: Self) {
        self.0.merge_assign(other.0);
    }

    /// Returns the optional register with the greater version.
    pub fn merge(self, other: Self) -> Self {
        Self(self.0.merge(other.0))
    }
}
