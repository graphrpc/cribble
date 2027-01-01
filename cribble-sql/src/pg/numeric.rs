use super::{ReadError, WriteError};
use crate::form::{self, Scratch};
use cribble::{BadNumber, Limbs, Number, NumberBuf};
use packvec::Utf8BytesMut;
use std::{alloc::Allocator, vec::Vec};

#[cfg(test)]
mod tests;

const SIGN_POS: u16 = 0x0000;
const SIGN_NEG: u16 = 0x4000;
const SIGN_NAN: u16 = 0xC000;
const SIGN_PINF: u16 = 0xD000;
const SIGN_NINF: u16 = 0xF000;

/// Maximum display scale accepted by PostgreSQL `numeric` (`NUMERIC_DSCALE_MAX`).
const MAX_SCALE: u16 = 0x3FFF;

/// Maximum decimal digits before the decimal point in PostgreSQL `numeric` (`(i16::MAX + 1) * 4`).
const MAX_WHOLE_DIGITS: usize = 131_072;

/// Base of each PostgreSQL `numeric` digit group (`NBASE`).
const BASE: u16 = 10_000;

/// Appends a PostgreSQL binary `numeric` value to `out` in shortest form.
///
/// Leading and trailing zero base-10000 groups are omitted; zero is written with zero digits,
/// weight 0, sign `0x0000`, and `dscale = number.scale()`.
///
/// Numbers whose coefficient fits in `i128` perform no auxiliary heap allocation. Wider numbers
/// allocate temporary digit buffers in `out`'s allocator.
///
/// Refuses scales above 16,383 with [`WriteError::Scale`] and values with more than 131,072
/// digits before the decimal point with [`WriteError::Digits`]. On error, `out` is left at its
/// previous length.
pub fn write_numeric<A: Allocator + Clone>(
  number: Number<'_>,
  out: &mut Vec<u8, A>,
) -> Result<(), WriteError> {
  let scale = number.scale();
  if scale > MAX_SCALE {
    return Err(WriteError::Scale);
  }
  if let Some(coeff) = number.coefficient() {
    return write_small(coeff, scale, out);
  }
  write_wide(number, scale, out)
}

/// Reads a PostgreSQL binary `numeric` value into a [`Number`], storing coefficients wider than
/// `i128` in `scratch`.
///
/// The caller's `max_digits` bounds the decimal digit count of the resulting coefficient before
/// any digit is read and before any memory is allocated: four digits for each base-10000 group
/// from the first group down to the decimal point (when `ndigits > 0` and `weight >= 0`), plus
/// the wire display scale. Wide numbers take time growing with the square of their digits, so
/// `max_digits` bounds reading cost just as PostgreSQL's own digit limit bounds writing.
///
/// Leading and trailing zero groups are accepted. `NaN`, `Infinity`, and `-Infinity` fail with
/// [`ReadError::NotFinite`]. A display scale smaller than the last non-zero fractional digit fails
/// with [`ReadError::Scale`]. Numbers whose coefficient fits in `i128` do not allocate or touch
/// `scratch`.
pub fn read_numeric<'r, A: Allocator + Clone>(
  bytes: &[u8],
  max_digits: u32,
  scratch: &'r mut Scratch<A>,
) -> Result<Number<'r>, ReadError> {
  let (&header, body) = bytes.split_first_chunk::<8>().ok_or(ReadError::Length)?;
  let ndigits = u16::from_be_bytes([header[0], header[1]]);
  let weight = i16::from_be_bytes([header[2], header[3]]);
  let sign = u16::from_be_bytes([header[4], header[5]]);
  let dscale = u16::from_be_bytes([header[6], header[7]]);

  let expected_body = usize::from(ndigits)
    .checked_mul(2)
    .ok_or(ReadError::Length)?;
  if body.len() != expected_body {
    return Err(ReadError::Length);
  }

  let negative = match sign {
    SIGN_POS => false,
    SIGN_NEG => true,
    SIGN_NAN | SIGN_PINF | SIGN_NINF => return Err(ReadError::NotFinite),
    _ => return Err(ReadError::Sign),
  };

  if dscale > MAX_SCALE {
    return Err(ReadError::Scale);
  }

  // Bound the coefficient's decimal digits from the 8-byte header before reading digits or
  // touching the allocator.
  let whole_groups: u32 = if ndigits > 0 && weight >= 0 {
    u32::from(weight.unsigned_abs()) + 1
  } else {
    0
  };
  let bound_digits = whole_groups * 4 + u32::from(dscale);
  if bound_digits > max_digits {
    return Err(ReadError::Digits);
  }

  // Validate every base-10000 digit and verify that no non-zero fractional digit lies past dscale.
  let mut first_nz: Option<u16> = None;
  let mut last_nz: u16 = 0;
  for (i, chunk) in body.chunks_exact(2).enumerate() {
    let idx = u16::try_from(i).map_err(|_| ReadError::Length)?;
    let pair: [u8; 2] = chunk.try_into().map_err(|_| ReadError::Length)?;
    let digit = u16::from_be_bytes(pair);
    if digit >= BASE {
      return Err(ReadError::Digit);
    }
    if digit != 0 {
      if first_nz.is_none() {
        first_nz = Some(idx);
      }
      last_nz = idx;
      let exp = i32::from(weight) - i32::from(idx);
      if exp < 0 {
        let frac_groups = exp.unsigned_abs();
        let needed_scale = frac_groups * 4 - trailing_decimal_zeros(digit);
        if needed_scale > u32::from(dscale) {
          return Err(ReadError::Scale);
        }
      }
    }
  }

  let Some(first) = first_nz else {
    return Ok(Number::int(0).over(dscale));
  };

  if let Some(small) = try_read_small(body, weight, negative, dscale, first, last_nz) {
    return Ok(Number::int(small).over(dscale));
  }

  read_wide(body, weight, negative, dscale, first, last_nz, scratch)
}

fn write_header<A: Allocator>(
  ndigits: u16,
  weight: i16,
  sign: u16,
  dscale: u16,
  out: &mut Vec<u8, A>,
) -> Result<(), WriteError> {
  out.try_reserve(8).map_err(|_| WriteError::OutOfMemory)?;
  push_header(ndigits, weight, sign, dscale, out);
  Ok(())
}

fn push_header<A: Allocator>(
  ndigits: u16,
  weight: i16,
  sign: u16,
  dscale: u16,
  out: &mut Vec<u8, A>,
) {
  out.extend_from_slice(&ndigits.to_be_bytes());
  out.extend_from_slice(&weight.to_be_bytes());
  out.extend_from_slice(&sign.to_be_bytes());
  out.extend_from_slice(&dscale.to_be_bytes());
}

fn write_small<A: Allocator>(
  coeff: i128,
  scale: u16,
  out: &mut Vec<u8, A>,
) -> Result<(), WriteError> {
  if coeff == 0 {
    return write_header(0, 0, SIGN_POS, scale, out);
  }
  let sign = if coeff < 0 { SIGN_NEG } else { SIGN_POS };
  let mut mag = coeff.unsigned_abs();
  // An `i128` has at most 39 decimal digits, which span at most 11 point-aligned base-10000 groups.
  let mut groups = [0u16; 11];
  let mut len = 0usize;
  let mut exp = -i32::from(scale.div_ceil(4));
  let mut top_exp = 0i32;

  let rem = scale % 4;
  if rem != 0 {
    let low_div = 10u128.pow(u32::from(rem));
    let low_mul = 10u128.pow(u32::from(4 - rem));
    let low = (mag % low_div) * low_mul;
    mag /= low_div;
    let digit = u16::try_from(low).map_err(|_| WriteError::Digits)?;
    if digit != 0
      && let Some(slot) = groups.get_mut(len)
    {
      *slot = digit;
      len += 1;
      top_exp = exp;
    }
    exp += 1;
  }

  while mag > 0 {
    let digit = u16::try_from(mag % u128::from(BASE)).map_err(|_| WriteError::Digits)?;
    mag /= u128::from(BASE);
    if (len > 0 || digit != 0)
      && let Some(slot) = groups.get_mut(len)
    {
      *slot = digit;
      len += 1;
      top_exp = exp;
    }
    exp += 1;
  }

  let ndigits = u16::try_from(len).map_err(|_| WriteError::Digits)?;
  let weight = i16::try_from(top_exp).map_err(|_| WriteError::Digits)?;
  let byte_len = 8usize
    .checked_add(len.checked_mul(2).ok_or(WriteError::Digits)?)
    .ok_or(WriteError::Digits)?;
  out
    .try_reserve(byte_len)
    .map_err(|_| WriteError::OutOfMemory)?;
  push_header(ndigits, weight, sign, scale, out);
  if let Some(used) = groups.get(..len) {
    for &digit in used.iter().rev() {
      out.extend_from_slice(&digit.to_be_bytes());
    }
  }
  Ok(())
}

fn write_wide<A: Allocator + Clone>(
  number: Number<'_>,
  scale: u16,
  out: &mut Vec<u8, A>,
) -> Result<(), WriteError> {
  // Reject values whose limb count guarantees more than 131,072 whole digits before converting
  // limbs to base 10, which takes quadratic time.
  let sign_limb = if number.negative() { u64::MAX } else { 0 };
  if let Some(top) = (0..number.limbs())
    .rev()
    .find(|&i| number.limb(i) != sign_limb)
  {
    // 2^64 > 10^19, so a non-sign limb at index `top` has at least `19 * top + 1` decimal digits.
    let min_digits = top.saturating_mul(19).saturating_add(1);
    if min_digits > MAX_WHOLE_DIGITS + usize::from(scale) {
      return Err(WriteError::Digits);
    }
  }

  let ascii = form::digits(&number, out.allocator().clone())?;
  let Some(last_nz) = ascii.iter().rposition(|&b| b != b'0') else {
    return write_header(0, 0, SIGN_POS, scale, out);
  };
  let scale_usize = usize::from(scale);
  let whole_digits = ascii.len().saturating_sub(scale_usize);
  if whole_digits > MAX_WHOLE_DIGITS {
    return Err(WriteError::Digits);
  }

  let len_i32 = i32::try_from(ascii.len()).map_err(|_| WriteError::Digits)?;
  let last_nz_i32 = i32::try_from(last_nz).map_err(|_| WriteError::Digits)?;
  let scale_i32 = i32::from(scale);

  // Position 0 is the 10^0 (units) digit; negative positions lie after the decimal point.
  let msd_pos = len_i32 - 1 - scale_i32;
  let lsd_pos = msd_pos - last_nz_i32;
  let weight_i32 = msd_pos.div_euclid(4);
  let low_group = lsd_pos.div_euclid(4);

  let ndigits_i32 = weight_i32 - low_group + 1;
  let ndigits = u16::try_from(ndigits_i32).map_err(|_| WriteError::Digits)?;
  let weight = i16::try_from(weight_i32).map_err(|_| WriteError::Digits)?;
  let byte_len = 8usize
    .checked_add(
      usize::from(ndigits)
        .checked_mul(2)
        .ok_or(WriteError::Digits)?,
    )
    .ok_or(WriteError::Digits)?;

  out
    .try_reserve(byte_len)
    .map_err(|_| WriteError::OutOfMemory)?;
  let sign = if number.negative() {
    SIGN_NEG
  } else {
    SIGN_POS
  };
  push_header(ndigits, weight, sign, scale, out);

  let digit_at = |pos: i32| -> u16 {
    let idx = msd_pos - pos;
    let Ok(idx) = usize::try_from(idx) else {
      return 0;
    };
    match ascii.get(idx) {
      Some(&b) => u16::from(b.saturating_sub(b'0')),
      None => 0,
    }
  };

  let mut group = weight_i32;
  while group >= low_group {
    let base_pos = group * 4;
    let value = digit_at(base_pos + 3) * 1000
      + digit_at(base_pos + 2) * 100
      + digit_at(base_pos + 1) * 10
      + digit_at(base_pos);
    out.extend_from_slice(&value.to_be_bytes());
    group -= 1;
  }
  Ok(())
}

fn try_read_small(
  body: &[u8],
  weight: i16,
  negative: bool,
  dscale: u16,
  first: u16,
  last: u16,
) -> Option<i128> {
  let mut acc = 0u128;
  let mut tail_pow = 0i32;

  for idx in first..=last {
    let digit = u128::from(wire_digit(body, usize::from(idx)));
    let exp = i32::from(weight) - i32::from(idx);
    let pow = exp * 4 + i32::from(dscale);
    if pow >= 0 {
      acc = acc.checked_mul(u128::from(BASE))?.checked_add(digit)?;
      tail_pow = pow;
    } else {
      // Only the final non-zero group can have pow in -3..=-1, and validation already proved
      // `digit` is divisible by 10^(-pow).
      let shift = pow.unsigned_abs();
      let keep = 4u32.checked_sub(shift)?;
      let mul = 10u128.checked_pow(keep)?;
      let div = 10u128.checked_pow(shift)?;
      acc = acc.checked_mul(mul)?.checked_add(digit / div)?;
      tail_pow = 0;
    }
  }

  if tail_pow > 0 {
    let shift = u32::try_from(tail_pow).ok()?;
    let mul = 10u128.checked_pow(shift)?;
    acc = acc.checked_mul(mul)?;
  }

  if negative {
    0i128.checked_sub_unsigned(acc)
  } else {
    i128::try_from(acc).ok()
  }
}

fn read_wide<'r, A: Allocator + Clone>(
  body: &[u8],
  weight: i16,
  negative: bool,
  dscale: u16,
  first: u16,
  last: u16,
  scratch: &'r mut Scratch<A>,
) -> Result<Number<'r>, ReadError> {
  let top_exp = i32::from(weight) - i32::from(first);
  let whole_groups = usize::try_from(top_exp)
    .ok()
    .and_then(|n| n.checked_add(1))
    .unwrap_or(0);
  let whole_cap = if whole_groups == 0 {
    1usize
  } else {
    whole_groups.checked_mul(4).ok_or(ReadError::Digits)?
  };
  let frac_cap = if dscale > 0 {
    1usize + usize::from(dscale)
  } else {
    0
  };
  let cap = usize::from(negative)
    .checked_add(whole_cap)
    .and_then(|n| n.checked_add(frac_cap))
    .ok_or(ReadError::Digits)?;

  let alloc = scratch.alloc().clone();
  let mut text =
    Utf8BytesMut::try_with_capacity_in(cap, alloc.clone()).map_err(|_| ReadError::OutOfMemory)?;
  let mut push_ascii = |b: u8| -> Result<(), ReadError> {
    text
      .try_push(char::from(b))
      .map_err(|_| ReadError::OutOfMemory)
  };

  if negative {
    push_ascii(b'-')?;
  }

  if whole_groups == 0 {
    push_ascii(b'0')?;
  } else {
    let first_digit = wire_digit(body, usize::from(first));
    let mut started = false;
    for d in four_digits(first_digit) {
      if started || d != b'0' {
        push_ascii(d)?;
        started = true;
      }
    }
    if !started {
      push_ascii(b'0')?;
    }
    for k in 1..whole_groups {
      let idx = usize::from(first).saturating_add(k);
      let digit = if idx <= usize::from(last) {
        wire_digit(body, idx)
      } else {
        0
      };
      for d in four_digits(digit) {
        push_ascii(d)?;
      }
    }
  }

  if dscale > 0 {
    push_ascii(b'.')?;
    let mut remaining = usize::from(dscale);
    let mut frac_idx = 1i32;
    while remaining > 0 {
      let wire_idx = i32::from(weight) + frac_idx;
      let digit = if wire_idx >= i32::from(first) && wire_idx <= i32::from(last) {
        usize::try_from(wire_idx)
          .ok()
          .map_or(0, |idx| wire_digit(body, idx))
      } else {
        0
      };
      let take = remaining.min(4);
      let digits = four_digits(digit);
      for &d in digits.iter().take(take) {
        push_ascii(d)?;
      }
      remaining -= take;
      frac_idx += 1;
    }
  }

  let parsed = NumberBuf::parse_in(text.as_str(), u32::MAX, alloc).map_err(|err| match err {
    BadNumber::OutOfMemory => ReadError::OutOfMemory,
    BadNumber::Digits => ReadError::Digits,
    _ => ReadError::Length,
  })?;
  Ok(scratch.keep(parsed))
}

fn wire_digit(body: &[u8], idx: usize) -> u16 {
  let Some(offset) = idx.checked_mul(2) else {
    return 0;
  };
  let Some(end) = offset.checked_add(2) else {
    return 0;
  };
  let Some(pair) = body.get(offset..end) else {
    return 0;
  };
  match <[u8; 2]>::try_from(pair) {
    Ok(bytes) => u16::from_be_bytes(bytes),
    Err(_) => 0,
  }
}

const fn trailing_decimal_zeros(digit: u16) -> u32 {
  if digit % 1000 == 0 {
    3
  } else if digit % 100 == 0 {
    2
  } else if digit % 10 == 0 {
    1
  } else {
    0
  }
}

const fn ascii_digit(n: u16) -> u8 {
  match n % 10 {
    0 => b'0',
    1 => b'1',
    2 => b'2',
    3 => b'3',
    4 => b'4',
    5 => b'5',
    6 => b'6',
    7 => b'7',
    8 => b'8',
    _ => b'9',
  }
}

const fn four_digits(digit: u16) -> [u8; 4] {
  [
    ascii_digit(digit / 1000),
    ascii_digit(digit / 100),
    ascii_digit(digit / 10),
    ascii_digit(digit),
  ]
}
