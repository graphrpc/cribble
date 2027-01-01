use super::{ReadError, WriteError};
use std::{alloc::Allocator, vec::Vec};

#[cfg(test)]
mod tests;

/// Appends a PostgreSQL binary `uuid` (16 bytes verbatim) to `out`.
///
/// On error, `out` is left at its previous length.
pub fn write_uuid<A: Allocator>(uuid: [u8; 16], out: &mut Vec<u8, A>) -> Result<(), WriteError> {
  out.try_reserve(16).map_err(|_| WriteError::OutOfMemory)?;
  out.extend_from_slice(&uuid);
  Ok(())
}

/// Reads a PostgreSQL binary `uuid` (exactly 16 bytes).
pub fn read_uuid(bytes: &[u8]) -> Result<[u8; 16], ReadError> {
  bytes.try_into().map_err(|_| ReadError::Length)
}
