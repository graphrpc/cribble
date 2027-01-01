//! Fuzzing harnesses for what a client sends: filters, decimal numbers, page tokens, and pages.
//!
//! Each target in `fuzz/fuzz_targets/` is a single call to one of the four functions here, so
//! ordinary tests run the same laws over fixed seeds on every target.
mod filter;
mod number;
mod page;
mod token;

#[cfg(test)]
mod tests;

pub use {filter::filter, number::number, page::page, token::token};

/// Reads structured choices out of arbitrary bytes without panicking when the bytes run out.
pub(crate) struct Cursor<'a> {
  bytes: &'a [u8],
}

impl<'a> Cursor<'a> {
  pub(crate) const fn new(bytes: &'a [u8]) -> Self {
    Self { bytes }
  }

  pub(crate) const fn is_empty(&self) -> bool {
    self.bytes.is_empty()
  }

  pub(crate) const fn rest(&self) -> &'a [u8] {
    self.bytes
  }

  pub(crate) fn byte(&mut self) -> u8 {
    let Some((&first, rest)) = self.bytes.split_first() else {
      return 0;
    };
    self.bytes = rest;
    first
  }

  pub(crate) fn flag(&mut self) -> bool {
    self.byte() & 1 == 1
  }

  pub(crate) fn below(&mut self, n: usize) -> usize {
    if n <= 1 {
      return 0;
    }
    usize::from(self.byte()) % n
  }

  pub(crate) fn u16(&mut self) -> u16 {
    let lo = self.byte();
    let hi = self.byte();
    u16::from_le_bytes([lo, hi])
  }
}
