//! Merge primitives shared by state projections.

#[cfg(test)]
mod tests;

mod lww;
mod optional;
mod version;

pub use lww::Lww;
pub use optional::OptionalLww;
pub use version::EventVersion;
