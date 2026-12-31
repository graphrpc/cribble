use core::fmt;
use cribble::OutOfMemory;
use packvec::Utf8BytesMut;
use std::alloc::{Allocator, Global};

#[cfg(test)]
mod tests;

/// A text that grows in the memory of `A`. Where that had no room for a part of it, it holds that
/// word in its place, and nothing can be read from it: a statement that was cut could be a wider
/// one.
pub struct Text<A: Allocator = Global>(Result<Utf8BytesMut<A>, OutOfMemory>);

impl<A: Allocator + Clone> Text<A> {
  /// An empty one.
  pub fn new_in(alloc: A) -> Self {
    Self(Ok(Utf8BytesMut::new_in(alloc)))
  }

  /// The same, and its memory.
  pub(crate) fn into_whole(self) -> Result<Utf8BytesMut<A>, OutOfMemory> {
    self.0
  }

  /// The text, if all of it is here.
  pub fn as_str(&self) -> Result<&str, OutOfMemory> {
    self
      .0
      .as_ref()
      .map(|text| text.as_str())
      .map_err(|why| *why)
  }
}

impl<A: Allocator + Clone> fmt::Write for Text<A> {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    if let Ok(text) = &mut self.0
      && text.try_push_str(s).is_err()
    {
      self.0 = Err(OutOfMemory)
    }
    self.0.as_ref().map(|_| ()).map_err(|_| fmt::Error)
  }
}
