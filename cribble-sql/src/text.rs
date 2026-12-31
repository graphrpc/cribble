use core::fmt::{self, Write as _};
use cribble::OutOfMemory;
use packvec::Utf8BytesMut;
use std::alloc::{Allocator, Global};

#[cfg(test)]
mod tests;

/// Whether it can stand in a plain name.
pub(crate) const fn is_letter(c: char) -> bool {
  c.is_ascii_alphanumeric() || c == '_'
}

/// Whether a name is plain: letters, digits and `_` of ASCII, and no digit first.
pub(crate) fn is_plain(name: &str) -> bool {
  let begins = name.starts_with(|c: char| is_letter(c) && !c.is_ascii_digit());
  begins && name.chars().all(is_letter)
}

/// A name in quotes, as SQL and a schema have it: each quote in it stands twice.
pub(crate) struct Quoted<'a>(pub(crate) &'a str);

impl fmt::Display for Quoted<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_char('"')?;
    for (i, part) in self.0.split('"').enumerate() {
      f.write_str(if i > 0 { "\"\"" } else { "" })?;
      f.write_str(part)?
    }
    f.write_char('"')
  }
}

/// A text in SQL's single quotes: each of those in it stands twice.
pub(crate) struct Literal<T>(pub(crate) T);

impl<T: fmt::Display> fmt::Display for Literal<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_char('\'')?;
    write!(Doubled(f), "{}", self.0)?;
    f.write_char('\'')
  }
}

/// Where a single quote is written, two are.
pub(crate) struct Doubled<'a>(pub(crate) &'a mut dyn fmt::Write);

impl fmt::Write for Doubled<'_> {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    for (i, part) in s.split('\'').enumerate() {
      self.0.write_str(if i > 0 { "''" } else { "" })?;
      self.0.write_str(part)?
    }
    Ok(())
  }
}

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
