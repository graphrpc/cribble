use core::fmt;
use vitrina::View;

/// What is bound to one placeholder. A `bool` is a number, 0 or 1.
#[derive(Clone, Copy, PartialEq, View)]
#[view(view = copy, unwrap, try_unwrap)]
#[non_exhaustive]
pub enum Param<'a> {
  /// No value.
  Null,
  /// An integer.
  I64(i64),
  /// A float.
  F64(f64),
  /// Text.
  Text(&'a str),
  /// Bytes.
  Bytes(&'a [u8]),
}

/// It shows no value: this one may be a secret.
impl fmt::Debug for Param<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Null => "Null",
      Self::I64(_) => "I64(..)",
      Self::F64(_) => "F64(..)",
      Self::Text(_) => "Text(..)",
      Self::Bytes(_) => "Bytes(..)",
    })
  }
}
