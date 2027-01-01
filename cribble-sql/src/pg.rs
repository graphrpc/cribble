//! PostgreSQL's binary wire format for values and one-dimensional arrays.
//!
//! Plain functions over bytes for adapters to pass straight to a driver's buffer, with no driver
//! dependency in this crate. Every write appends to `Vec<u8, A>` and leaves the buffer at its
//! previous length on any error. Every read validates strictly without panicking.

mod array;
mod error;
mod numeric;
mod scalar;
#[cfg(test)]
pub(crate) mod test_util;
#[cfg(test)]
mod tests;
mod timestamptz;
mod types;
mod uuid;

/// Maximum wire byte length of a single PostgreSQL binary value.
const MAX_WIRE_LEN: usize = i32::MAX as usize;

pub use crate::form::Scratch;
pub use array::{ArrayElements, ArrayWriter, read_array};
pub use error::{ReadError, WriteError};
pub use numeric::{read_numeric, write_numeric};
pub use scalar::{
  read_bool, read_bytea, read_float8, read_int8, read_text, write_bool, write_bytea, write_float8,
  write_int8, write_text,
};
pub use timestamptz::{read_timestamptz, write_timestamptz};
pub use types::Type;
pub use uuid::{read_uuid, write_uuid};
