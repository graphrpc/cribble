//! The check that bears a column's word. A cell does not say its unit, nor its sign, nor an
//! integer's scale; the name of a constraint can.
//!
//! The names and the conditions stand in databases, so neither ever changes.
use crate::Storage;
use core::fmt::{self, Write as _};
use cribble::{Holds, Number, NumberBuf, stored};
use packvec::{BytesMut, Utf8BytesMut};
use std::alloc::Allocator;

#[cfg(test)]
mod tests;

/// Where Postgres cuts a name. SQLite cuts none, and gets the same ones. In MySQL the name of a check
/// is unique among all tables of a schema, so there it would need the table's as well.
const LONGEST: usize = 63;

/// The name of a column's check: `cribble <column> <word>`, 63 bytes at most.
///
/// A column that is no plain identifier, or has no room there, stands as its first letters, `_` for
/// each that is no letter, digit or `_` of ASCII, then `~` and eight hex digits of its hash.
#[derive(Clone, Copy, Debug)]
pub struct CheckName<'a> {
  column: &'a str,
  storage: Storage,
}

impl<'a> CheckName<'a> {
  /// Of that column, in that form.
  pub const fn new(column: &'a str, storage: Storage) -> Self {
    Self { column, storage }
  }
}

/// It counts the bytes of a text, and keeps none.
struct Bytes(usize);

impl fmt::Write for Bytes {
  fn write_str(&mut self, s: &str) -> fmt::Result {
    self.0 += s.len();
    Ok(())
  }
}

const fn is_plain(c: char) -> bool {
  c.is_ascii_alphanumeric() || c == '_'
}

/// Whether the checks of two columns with these names could have one name, in whatever form each
/// lies: their hashes are one, and so are the letters that stand before the hash of the longest word.
pub(crate) fn is_level(a: &str, b: &str) -> bool {
  fn begins(name: &str) -> impl Iterator<Item = char> {
    let shown = |c| if is_plain(c) { c } else { '_' };
    name.chars().map(shown).take(21)
  }

  hash(a) == hash(b) && begins(a).eq(begins(b))
}

/// The low half of the FNV-1a of 64 bits.
pub(crate) fn hash(name: &str) -> u32 {
  name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| {
    (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
  }) as u32
}

impl fmt::Display for CheckName<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let Self { column, storage } = self;
    let mut around = Bytes(0);
    write!(around, "cribble  {storage}")?;
    // the longest word has 25 letters, so 30 are left
    let room = LONGEST.saturating_sub(around.0);
    f.write_str("cribble ")?;
    let plain = column.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
      && column.chars().all(is_plain);
    if plain && column.len() <= room {
      f.write_str(column)?
    } else {
      for c in column.chars().take(room.saturating_sub(9)) {
        f.write_char(if is_plain(c) { c } else { '_' })?
      }
      write!(f, "~{:08x}", hash(column))?
    }
    write!(f, " {storage}")
  }
}

/// A name, quoted.
struct Quoted<'a>(&'a str);

impl fmt::Display for Quoted<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_char('"')?;
    for (i, part) in self.0.split('"').enumerate() {
      f.write_str(if i > 0 { "\"\"" } else { "" })?;
      f.write_str(part)?
    }
    f.write_char('"')
  }
}

/// Whether a column of that form is wanted with a check. Of the others the column's type says all.
pub const fn is_checked(storage: Storage) -> bool {
  match storage {
    Storage::I64 | Storage::F64 | Storage::Text => false,
    Storage::Blob(of) => of.length().is_some(),
    _ => true,
  }
}

/// Writes what holds in each row of such a column: that a cell is one that cribble reads. A null
/// passes. It writes nothing where [`is_checked`] says no.
///
/// `alloc` is asked for a moment, by a decimal of more than 38 digits and by one whose cell does not
/// lie inside a [`BytesMut`]: with pointers of 32 bits fewer digits are enough for that. Where it has
/// no room left the answer is an error, as it is where `out` has none.
pub fn condition<A: Allocator + Clone>(
  column: &str,
  storage: Storage,
  alloc: A,
  out: &mut dyn fmt::Write,
) -> fmt::Result {
  let c = Quoted(column);
  let form = storage.holds();
  let len = form.and_then(stored::len).unwrap_or(0);
  let bytes = format_args!("typeof({c}) IN ('blob', 'null') AND length({c})");
  match storage {
    Storage::I64 | Storage::F64 | Storage::Text => Ok(()),
    Storage::Bool => write!(out, "typeof({c}) IN ('integer', 'null') AND {c} IN (0, 1)"),
    Storage::Blob(of) => match of.length() {
      Some(n) => write!(out, "{bytes} = {n}"),
      None => Ok(()),
    },
    Storage::Ordered(of) => {
      write!(out, "{bytes} = {len}")?;
      // the bits of the first byte, where they are not all of it
      let (low, high) = match (of.bits() % 8, of.signed()) {
        (0, _) => return Ok(()),
        (n, false) => (0, (1u8 << n) - 1),
        (n, true) => ((0xff << (n - 1)) ^ 0x80, ((1u8 << (n - 1)) - 1) ^ 0x80),
      };
      let end = |out: &mut dyn fmt::Write, first: u8, rest: &str| {
        write!(out, "x'{first:02X}")?;
        (1..len).try_for_each(|_| out.write_str(rest))?;
        out.write_char('\'')
      };
      write!(out, " AND {c} BETWEEN ")?;
      end(out, low, "00")?;
      out.write_str(" AND ")?;
      end(out, high, "FF")
    }
    Storage::Decimal(of) => {
      write!(out, "{bytes} = {len}")?;
      let (Some(digits), Some(form)) = (of.digits(), form) else {
        let scale = of.scale();
        return write!(out, " AND substr({c}, 1, 2) = x'{scale:04X}'");
      };
      write!(out, " AND {c} BETWEEN ")?;
      cell(true, digits, form, alloc.clone(), out)?;
      out.write_str(" AND ")?;
      cell(false, digits, form, alloc, out)
    }
    Storage::Coefficient(_) => write!(out, "typeof({c}) IN ('integer', 'null')"),
    // what follows the second test stops at a NUL. The last two are the most digits that a scale can
    // say, and the longest text. `=` and `<>` go by the column's collation, and GLOB by none
    Storage::TextNumber => write!(
      out,
      "typeof({c}) IN ('text', 'null') AND instr({c}, char(0)) = 0 \
       AND {c} NOT GLOB '*[^-.0-9]*' AND {c} GLOB '*[0-9]' AND {c} NOT GLOB '?*-*' \
       AND {c} NOT GLOB '*.*.*' AND {c} NOT GLOB '*.*0' AND ltrim({c}, '-') NOT GLOB '0[0-9]*' \
       AND ltrim({c}, '-') NOT GLOB '.*' AND {c} NOT GLOB '-0' \
       AND (instr({c}, '.') = 0 OR length({c}) - instr({c}, '.') <= 65535) \
       AND length({c}) <= 65538"
    ),
    Storage::UnixS | Storage::UnixMs | Storage::UnixUs | Storage::UnixNs => {
      write!(out, "typeof({c}) IN ('integer', 'null')")
    }
  }
}

/// The cell of the smallest coefficient of so many digits, or of the largest.
fn cell<A: Allocator + Clone>(
  below_zero: bool,
  digits: u32,
  form: Holds,
  alloc: A,
  out: &mut dyn fmt::Write,
) -> fmt::Result {
  let no_room = |_| fmt::Error;
  let wide;
  let end = match 10i128.checked_pow(digits) {
    Some(over) if below_zero => Number::int(1 - over),
    Some(over) => Number::int(over - 1),
    None => {
      let mut nines = Utf8BytesMut::new_in(alloc.clone());
      if below_zero {
        nines.try_push('-').map_err(no_room)?
      }
      (0..digits).try_for_each(|_| nines.try_push('9').map_err(no_room))?;
      wide = NumberBuf::parse_in(nines.as_str(), digits, alloc.clone()).map_err(|_| fmt::Error)?;
      wide.as_number()
    }
  };
  let mut cell = BytesMut::new_in(alloc);
  let len = stored::len(form).unwrap_or(0);
  cell.try_resize(len, 0).map_err(no_room)?;
  stored::write(end.over(form.scale()), form, cell.as_mut_slice()).map_err(|_| fmt::Error)?;
  out.write_str("x'")?;
  for b in cell.as_slice() {
    write!(out, "{b:02X}")?
  }
  out.write_char('\'')
}
