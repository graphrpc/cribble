use core::fmt;
use cribble::OutOfMemory;
use vitrina::View;

#[cfg(test)]
mod tests;

/// Why a value could not be written in PostgreSQL's binary format.
///
/// No variant holds or formats the rejected value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum WriteError {
  /// A `numeric` value has a scale above PostgreSQL's limit of 16,383.
  Scale,
  /// A `numeric` value has more than PostgreSQL's limit of 131,072 digits before the decimal point.
  Digits,
  /// A `timestamptz` value precedes PostgreSQL's earliest supported date, 4714-11-24 BC.
  Range,
  /// A `text` value contains a NUL byte, which PostgreSQL does not allow.
  Nul,
  /// A value, an array element, or a whole array is longer than `i32::MAX` bytes, or an array
  /// has more than `i32::MAX` elements.
  Length,
  /// No memory was left to grow the output or hold temporary digits.
  OutOfMemory,
}

impl From<OutOfMemory> for WriteError {
  fn from(_: OutOfMemory) -> Self {
    Self::OutOfMemory
  }
}

impl fmt::Display for WriteError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Scale => "numeric scale exceeds PostgreSQL's limit of 16,383",
      Self::Digits => "numeric has more than PostgreSQL's limit of 131,072 whole digits",
      Self::Range => "timestamptz precedes PostgreSQL's earliest date, 4714-11-24 BC",
      Self::Nul => "text contains a NUL byte, which PostgreSQL rejects",
      Self::Length => {
        "value, array element, or whole array byte length or array element count exceeds i32::MAX"
      }
      Self::OutOfMemory => "no memory was left",
    })
  }
}

impl core::error::Error for WriteError {}

/// Why bytes could not be read as a PostgreSQL binary value.
///
/// No variant holds or formats the rejected bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum ReadError {
  /// The byte length does not match the type's fixed size or declared header counts.
  Length,
  /// A `numeric` header carries an unknown sign word.
  Sign,
  /// A `numeric` value is `NaN` or infinite, or a `timestamptz` value is infinite.
  NotFinite,
  /// A `numeric` base-10000 digit is 10,000 or greater.
  Digit,
  /// A `numeric` display scale exceeds 16,383 or is smaller than the non-zero fractional digits.
  Scale,
  /// A `numeric` coefficient exceeds the caller's digit limit.
  Digits,
  /// A `timestamptz` value falls outside the range representable as `i64` microseconds since 1970.
  Range,
  /// A `bool` byte is neither 0 nor 1.
  Bool,
  /// A `text` value is not valid UTF-8.
  Utf8,
  /// A `text` value contains a NUL byte.
  Nul,
  /// An array has a dimension count other than 0 or 1.
  Dimensions,
  /// An array header carries a null flag other than 0 or 1.
  Flags,
  /// An array's element OID does not match the requested type.
  Type,
  /// An array contains a null element while its null flag is 0.
  Null,
  /// No memory was left to read a wide number.
  OutOfMemory,
}

impl From<OutOfMemory> for ReadError {
  fn from(_: OutOfMemory) -> Self {
    Self::OutOfMemory
  }
}

impl fmt::Display for ReadError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Length => "byte length does not match the binary format",
      Self::Sign => "invalid numeric sign word",
      Self::NotFinite => "non-finite numeric or timestamptz value",
      Self::Digit => "numeric base-10000 digit is out of range",
      Self::Scale => "numeric display scale is invalid or smaller than its digits",
      Self::Digits => "numeric exceeds the caller's digit limit",
      Self::Range => "timestamptz is outside the supported i64 microsecond range",
      Self::Bool => "bool byte is neither 0 nor 1",
      Self::Utf8 => "text bytes are not valid UTF-8",
      Self::Nul => "text contains a NUL byte",
      Self::Dimensions => "array dimension count is not 0 or 1",
      Self::Flags => "array null flag is neither 0 nor 1",
      Self::Type => "array element OID does not match the requested type",
      Self::Null => "array contains a null element under null flag 0",
      Self::OutOfMemory => "no memory was left",
    })
  }
}

impl core::error::Error for ReadError {}
