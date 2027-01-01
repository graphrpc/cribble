use super::{MAX_WIRE_LEN, ReadError, Type, WriteError};
use core::{fmt, iter::FusedIterator};
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};

#[cfg(test)]
mod tests;

fn check_array_len(
  start: usize,
  current_len: usize,
  added: usize,
  limit: usize,
) -> Result<(), WriteError> {
  let written = current_len.checked_sub(start).ok_or(WriteError::Length)?;
  let total = written.checked_add(added).ok_or(WriteError::Length)?;
  if total > limit {
    return Err(WriteError::Length);
  }
  Ok(())
}

/// Writes a one-dimensional PostgreSQL binary array element by element into the end of a
/// `Vec<u8, A>`.
///
/// Writing begins with a one-dimensional header (five 32-bit words). Elements are appended
/// straight into the output buffer. Calling [`finish`](Self::finish) patches the null flag and
/// element count, or cuts the header back to three words (`ndim = 0`) if no element was written.
///
/// Dropping an unfinished writer restores the output buffer to its length before
/// [`begin`](Self::begin) was called. Forgetting an unfinished writer (for example with
/// [`core::mem::forget`]) skips that rollback and leaves its unfinished bytes in the output.
pub struct ArrayWriter<'a, A: Allocator = Global> {
  out: &'a mut Vec<u8, A>,
  start: usize,
  limit: usize,
  count: i32,
  has_null: bool,
  finished: bool,
}

impl<'a, A: Allocator> ArrayWriter<'a, A> {
  /// Begins a one-dimensional array with element type `element` at the end of `out`.
  ///
  /// On error, `out` is left at its previous length.
  pub fn begin(element: Type, out: &'a mut Vec<u8, A>) -> Result<Self, WriteError> {
    let start = out.len();
    out.try_reserve(20).map_err(|_| WriteError::OutOfMemory)?;
    out.extend_from_slice(&1i32.to_be_bytes());
    out.extend_from_slice(&0i32.to_be_bytes());
    out.extend_from_slice(&element.oid().to_be_bytes());
    out.extend_from_slice(&0i32.to_be_bytes());
    out.extend_from_slice(&1i32.to_be_bytes());
    Ok(Self {
      out,
      start,
      limit: MAX_WIRE_LEN,
      count: 0,
      has_null: false,
      finished: false,
    })
  }

  #[cfg(test)]
  fn with_limit(mut self, limit: usize) -> Self {
    self.limit = limit;
    self
  }

  /// Appends a SQL `NULL` element (`-1` length prefix) and marks the array as containing nulls.
  pub fn push_null(&mut self) -> Result<(), WriteError> {
    let next_count = self.count.checked_add(1).ok_or(WriteError::Length)?;
    check_array_len(self.start, self.out.len(), 4, self.limit)?;
    self
      .out
      .try_reserve(4)
      .map_err(|_| WriteError::OutOfMemory)?;
    self.out.extend_from_slice(&(-1i32).to_be_bytes());
    self.has_null = true;
    self.count = next_count;
    Ok(())
  }

  /// Appends a non-null element whose binary payload is already in `bytes`.
  pub fn push_bytes(&mut self, bytes: &[u8]) -> Result<(), WriteError> {
    let next_count = self.count.checked_add(1).ok_or(WriteError::Length)?;
    let len = i32::try_from(bytes.len()).map_err(|_| WriteError::Length)?;
    let total = bytes.len().checked_add(4).ok_or(WriteError::Length)?;
    check_array_len(self.start, self.out.len(), total, self.limit)?;
    self
      .out
      .try_reserve(total)
      .map_err(|_| WriteError::OutOfMemory)?;
    self.out.extend_from_slice(&len.to_be_bytes());
    self.out.extend_from_slice(bytes);
    self.count = next_count;
    Ok(())
  }

  /// Appends a non-null element written directly into the output buffer by `write`.
  ///
  /// `write` must only append to the buffer; anything it removes from or overwrites in the bytes
  /// already in front is lost.
  ///
  /// If `write` returns an error, appends more than `i32::MAX` bytes, or pushes the whole array
  /// past `i32::MAX` bytes, this element's length prefix and any partial bytes are truncated away.
  /// Dropping the writer afterwards rolls the entire array back to its initial length.
  pub fn push_with(
    &mut self,
    write: impl FnOnce(&mut Vec<u8, A>) -> Result<(), WriteError>,
  ) -> Result<(), WriteError> {
    let next_count = self.count.checked_add(1).ok_or(WriteError::Length)?;
    let len_pos = self.out.len();
    self
      .out
      .try_reserve(4)
      .map_err(|_| WriteError::OutOfMemory)?;
    self.out.extend_from_slice(&[0; 4]);
    let body_start = self.out.len();
    if let Err(err) = write(self.out) {
      self.out.truncate(len_pos);
      return Err(err);
    }
    let end = self.out.len();
    let Some(elem_len) = end
      .checked_sub(body_start)
      .and_then(|n| i32::try_from(n).ok())
      .filter(|_| check_array_len(self.start, end, 0, self.limit).is_ok())
    else {
      self.out.truncate(len_pos);
      return Err(WriteError::Length);
    };
    if let Some(slot) = self.out.get_mut(len_pos..body_start) {
      slot.copy_from_slice(&elem_len.to_be_bytes());
    } else {
      self.out.truncate(len_pos);
      return Err(WriteError::Length);
    }
    self.count = next_count;
    Ok(())
  }

  /// Finalizes the array header in the output buffer.
  ///
  /// If no elements were pushed, rewrites `ndim = 0` and truncates the header to 12 bytes.
  pub fn finish(mut self) {
    if self.count == 0 {
      if let Some(end) = self.start.checked_add(4)
        && let Some(ndim) = self.out.get_mut(self.start..end)
      {
        ndim.copy_from_slice(&0i32.to_be_bytes());
      }
      if let Some(empty_len) = self.start.checked_add(12) {
        self.out.truncate(empty_len);
      }
    } else {
      if self.has_null
        && let Some(from) = self.start.checked_add(4)
        && let Some(to) = self.start.checked_add(8)
        && let Some(flags) = self.out.get_mut(from..to)
      {
        flags.copy_from_slice(&1i32.to_be_bytes());
      }
      if let Some(from) = self.start.checked_add(12)
        && let Some(to) = self.start.checked_add(16)
        && let Some(count) = self.out.get_mut(from..to)
      {
        count.copy_from_slice(&self.count.to_be_bytes());
      }
    }
    self.finished = true;
  }
}

impl<A: Allocator> Drop for ArrayWriter<'_, A> {
  fn drop(&mut self) {
    if !self.finished {
      self.out.truncate(self.start);
    }
  }
}

impl<A: Allocator> fmt::Debug for ArrayWriter<'_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("ArrayWriter")
      .field("count", &self.count)
      .field("has_null", &self.has_null)
      .finish()
  }
}

/// Validates a PostgreSQL binary array of zero or one dimension for element type `element` and
/// returns an infallible iterator over its elements.
///
/// Validation walks every element length in one pass without allocating. Accepts `ndim = 0`
/// (empty), `ndim = 1` with `count = 0` (empty), and any 32-bit lower bound. Requires the null
/// flag to be `0` or `1`: under `1` there need not be a null, while under `0` any null element
/// fails with [`ReadError::Null`].
pub fn read_array(bytes: &[u8], element: Type) -> Result<ArrayElements<'_>, ReadError> {
  let (&header, tail) = bytes.split_first_chunk::<12>().ok_or(ReadError::Length)?;
  let ndim = i32::from_be_bytes([header[0], header[1], header[2], header[3]]);
  let flags = i32::from_be_bytes([header[4], header[5], header[6], header[7]]);
  let oid = u32::from_be_bytes([header[8], header[9], header[10], header[11]]);

  if ndim != 0 && ndim != 1 {
    return Err(ReadError::Dimensions);
  }
  if flags != 0 && flags != 1 {
    return Err(ReadError::Flags);
  }
  if oid != element.oid() {
    return Err(ReadError::Type);
  }

  if ndim == 0 {
    if !tail.is_empty() {
      return Err(ReadError::Length);
    }
    return Ok(ArrayElements {
      rest: &[],
      remaining: 0,
    });
  }

  let (&dim, body) = tail.split_first_chunk::<8>().ok_or(ReadError::Length)?;
  let dim_len = i32::from_be_bytes([dim[0], dim[1], dim[2], dim[3]]);
  // Lower bound (dim[4..8]) may be any i32.
  let count = usize::try_from(dim_len).map_err(|_| ReadError::Length)?;
  if count > body.len() / 4 {
    return Err(ReadError::Length);
  }

  let allow_null = flags == 1;
  let mut cursor = body;
  for _ in 0..count {
    let (&len_bytes, after_len) = cursor.split_first_chunk::<4>().ok_or(ReadError::Length)?;
    let elem_len = i32::from_be_bytes(len_bytes);
    if elem_len == -1 {
      if !allow_null {
        return Err(ReadError::Null);
      }
      cursor = after_len;
    } else {
      let len = usize::try_from(elem_len).map_err(|_| ReadError::Length)?;
      let (_, next) = after_len.split_at_checked(len).ok_or(ReadError::Length)?;
      cursor = next;
    }
  }

  if !cursor.is_empty() {
    return Err(ReadError::Length);
  }

  Ok(ArrayElements {
    rest: body,
    remaining: count,
  })
}

/// An iterator over the validated elements of a one-dimensional PostgreSQL binary array.
///
/// Each item is `Some(bytes)` for a present element or `None` for a SQL `NULL`.
#[derive(Clone)]
pub struct ArrayElements<'a> {
  rest: &'a [u8],
  remaining: usize,
}

impl<'a> Iterator for ArrayElements<'a> {
  type Item = Option<&'a [u8]>;

  fn next(&mut self) -> Option<Self::Item> {
    if self.remaining == 0 {
      return None;
    }
    let (&len_bytes, after_len) = self.rest.split_first_chunk::<4>()?;
    let elem_len = i32::from_be_bytes(len_bytes);
    self.remaining -= 1;
    if elem_len == -1 {
      self.rest = after_len;
      Some(None)
    } else {
      let len = usize::try_from(elem_len).ok()?;
      let (elem, next) = after_len.split_at_checked(len)?;
      self.rest = next;
      Some(Some(elem))
    }
  }

  fn size_hint(&self) -> (usize, Option<usize>) {
    (self.remaining, Some(self.remaining))
  }
}

impl ExactSizeIterator for ArrayElements<'_> {
  fn len(&self) -> usize {
    self.remaining
  }
}

impl FusedIterator for ArrayElements<'_> {}

/// Shows only how many elements remain, never the raw element bytes.
impl fmt::Debug for ArrayElements<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("ArrayElements")
      .field("remaining", &self.remaining)
      .finish()
  }
}
