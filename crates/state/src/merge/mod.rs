//! Merge primitives shared by state projections.

#[cfg(test)]
mod tests;

mod lww;
mod version;

pub use lww::Lww;
pub use version::EventVersion;
