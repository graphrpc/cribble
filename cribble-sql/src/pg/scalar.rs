use super::{MAX_WIRE_LEN, ReadError, WriteError};
use std::{alloc::Allocator, vec::Vec};

#[cfg(test)]
mod tests;

const fn check_value_len(len: usize) -> Result<(), WriteError> {
  if len > MAX_WIRE_LEN {
    return Err(WriteError::Length);
  }
  Ok(())
}

/// Appends a PostgreSQL binary `bool` (1 byte: `0` or `1`) to `out`.
///
/// On error, `out` is left at its previous length.
pub fn write_bool<A: Allocator>(value: bool, out: &mut Vec<u8, A>) -> Result<(), WriteError> {
  out.try_reserve(1).map_err(|_| WriteError::OutOfMemory)?;
  out.push(u8::from(value));
  Ok(())
}

/// Reads a PostgreSQL binary `bool` (1 byte: `0` or `1`).
pub fn read_bool(bytes: &[u8]) -> Result<bool, ReadError> {
  let [byte]: [u8; 1] = bytes.try_into().map_err(|_| ReadError::Length)?;
  match byte {
    0 => Ok(false),
    1 => Ok(true),
    _ => Err(ReadError::Bool),
  }
}

/// Appends a PostgreSQL binary `int8` (8 bytes, big-endian) to `out`.
///
/// On error, `out` is left at its previous length.
pub fn write_int8<A: Allocator>(value: i64, out: &mut Vec<u8, A>) -> Result<(), WriteError> {
  out.try_reserve(8).map_err(|_| WriteError::OutOfMemory)?;
  out.extend_from_slice(&value.to_be_bytes());
  Ok(())
}

/// Reads a PostgreSQL binary `int8` (8 bytes, big-endian).
pub fn read_int8(bytes: &[u8]) -> Result<i64, ReadError> {
  let raw: [u8; 8] = bytes.try_into().map_err(|_| ReadError::Length)?;
  Ok(i64::from_be_bytes(raw))
}

/// Appends a PostgreSQL binary `float8` (8 bytes, IEEE 754 big-endian) to `out`.
///
/// On error, `out` is left at its previous length.
pub fn write_float8<A: Allocator>(value: f64, out: &mut Vec<u8, A>) -> Result<(), WriteError> {
  out.try_reserve(8).map_err(|_| WriteError::OutOfMemory)?;
  out.extend_from_slice(&value.to_bits().to_be_bytes());
  Ok(())
}

/// Reads a PostgreSQL binary `float8` (8 bytes, IEEE 754 big-endian).
pub fn read_float8(bytes: &[u8]) -> Result<f64, ReadError> {
  let raw: [u8; 8] = bytes.try_into().map_err(|_| ReadError::Length)?;
  Ok(f64::from_bits(u64::from_be_bytes(raw)))
}

/// Appends a PostgreSQL binary `text` value to `out`.
///
/// Refuses any text longer than `i32::MAX` bytes with [`WriteError::Length`] and any text
/// containing a NUL byte (`'\0'`) with [`WriteError::Nul`].
/// PostgreSQL interprets binary `text` bytes as UTF-8 only when the connection's
/// `client_encoding` is `UTF8`; enforcing that encoding is the adapter's duty.
/// On error, `out` is left at its previous length.
pub fn write_text<A: Allocator>(value: &str, out: &mut Vec<u8, A>) -> Result<(), WriteError> {
  check_value_len(value.len())?;
  if value.as_bytes().contains(&0) {
    return Err(WriteError::Nul);
  }
  out
    .try_reserve(value.len())
    .map_err(|_| WriteError::OutOfMemory)?;
  out.extend_from_slice(value.as_bytes());
  Ok(())
}

/// Reads a PostgreSQL binary `text` value as UTF-8 without NUL bytes.
///
/// PostgreSQL sends binary `text` bytes in UTF-8 only when the connection's
/// `client_encoding` is `UTF8`; enforcing that encoding is the adapter's duty.
pub fn read_text(bytes: &[u8]) -> Result<&str, ReadError> {
  let text = core::str::from_utf8(bytes).map_err(|_| ReadError::Utf8)?;
  if text.as_bytes().contains(&0) {
    return Err(ReadError::Nul);
  }
  Ok(text)
}

/// Appends a PostgreSQL binary `bytea` value (raw bytes verbatim) to `out`.
///
/// Refuses any value longer than `i32::MAX` bytes with [`WriteError::Length`].
/// On error, `out` is left at its previous length.
pub fn write_bytea<A: Allocator>(value: &[u8], out: &mut Vec<u8, A>) -> Result<(), WriteError> {
  check_value_len(value.len())?;
  out
    .try_reserve(value.len())
    .map_err(|_| WriteError::OutOfMemory)?;
  out.extend_from_slice(value);
  Ok(())
}

/// Reads a PostgreSQL binary `bytea` value (raw bytes verbatim).
pub const fn read_bytea(bytes: &[u8]) -> &[u8] {
  bytes
}
