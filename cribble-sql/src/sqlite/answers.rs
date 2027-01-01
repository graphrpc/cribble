//! Which questions a column answers.
use crate::Storage;
use cribble::{Op, Reason};

#[cfg(test)]
mod tests;

/// Whether SQLite does that with a column of this form exactly as cribble does it in memory.
pub(crate) fn answers(form: Storage, op: Op) -> Result<(), Reason> {
  match (op, form) {
    (Op::Null | Op::In | Op::Infix | Op::Suffix, _) => Ok(()),
    (Op::Range, Storage::TextNumber) => Err(Reason::Order),
    (Op::Range, _) => Ok(()),
    (Op::HasAll | Op::HasAny, Storage::I64) => Ok(()),
    // `&` takes integers of 64 bits
    (Op::HasAll | Op::HasAny, _) => Err(Reason::Width),
    (Op::Matches, _) => {
      let why = "SQLite has no regular expressions of its own";
      Err(Reason::Other(why))
    }
    _ => Err(Reason::Unknown),
  }
}
