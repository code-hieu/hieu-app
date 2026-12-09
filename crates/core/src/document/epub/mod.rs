use crate::document::{Document, SourceMap};

#[cfg(test)]
mod tests;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct EpubLocation {}

pub enum EpubError {}

pub struct EpubDocument {}
impl Document for EpubDocument {
    type SourceLocation = EpubLocation;
    type Error = EpubError;

    fn extract(&self) -> Result<&str, Self::Error> {
        todo!()
    }
}
