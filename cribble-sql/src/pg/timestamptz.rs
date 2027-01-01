use super::{ReadError, WriteError};
use std::{alloc::Allocator, vec::Vec};

#[cfg(test)]
mod tests;

/// Microseconds between 1970-01-01T00:00:00Z and PostgreSQL's epoch 2000-01-01T00:00:00Z.
const PG_EPOCH_UNIX_MICROS: i64 = 946_684_800_000_000;

/// Earliest `timestamptz` PostgreSQL accepts: 4714-11-24 00:00:00+00 BC, in microseconds since 1970.
const MIN_UNIX_MICROS: i64 = -210_866_803_200_000_000;

/// Earliest `timestamptz` PostgreSQL accepts, relative to 2000-01-01.
const MIN_PG_MICROS: i64 = MIN_UNIX_MICROS - PG_EPOCH_UNIX_MICROS;

/// Appends a PostgreSQL binary `timestamptz` (8 bytes, big-endian microseconds since 2000-01-01)
/// from microseconds since 1970-01-01.
///
/// Refuses values before 4714-11-24 BC with [`WriteError::Range`]. Every positive `i64`
/// microsecond count since 1970 lies below PostgreSQL's upper limit at the end of year 294276.
/// On error, `out` is left at its previous length.
pub fn write_timestamptz<A: Allocator>(
  micros_since_1970: i64,
  out: &mut Vec<u8, A>,
) -> Result<(), WriteError> {
  if micros_since_1970 < MIN_UNIX_MICROS {
    return Err(WriteError::Range);
  }
  let pg_micros = micros_since_1970
    .checked_sub(PG_EPOCH_UNIX_MICROS)
    .ok_or(WriteError::Range)?;
  out.try_reserve(8).map_err(|_| WriteError::OutOfMemory)?;
  out.extend_from_slice(&pg_micros.to_be_bytes());
  Ok(())
}

/// Reads a PostgreSQL binary `timestamptz` into microseconds since 1970-01-01.
///
/// Rejects both infinities (`i64::MIN` and `i64::MAX`) with [`ReadError::NotFinite`], and
/// rejects values before 4714-11-24 BC or past the largest `i64` microsecond count since 1970
/// (`0x7ffca2fec4c82000` and above) with [`ReadError::Range`].
pub fn read_timestamptz(bytes: &[u8]) -> Result<i64, ReadError> {
  let raw: [u8; 8] = bytes.try_into().map_err(|_| ReadError::Length)?;
  let pg_micros = i64::from_be_bytes(raw);
  if pg_micros == i64::MIN || pg_micros == i64::MAX {
    return Err(ReadError::NotFinite);
  }
  if pg_micros < MIN_PG_MICROS {
    return Err(ReadError::Range);
  }
  pg_micros
    .checked_add(PG_EPOCH_UNIX_MICROS)
    .ok_or(ReadError::Range)
}
