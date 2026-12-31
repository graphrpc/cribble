//! The check that bears a column's word. A cell does not say its unit, nor its sign, nor an
//! integer's scale; the name of a constraint can. A second check, where one is asked for, says which
//! values the column's type has.
//!
//! The names and the conditions stand in databases, so neither ever changes.
use crate::{
  Storage,
  schema::line::{Column, Value},
  text::{Literal, Quoted, is_letter, is_plain},
};
use core::fmt::{self, Write as _};
use cribble::{Holds, HoldsForm, Number, NumberBuf, stored};
use packvec::{BytesMut, Utf8BytesMut};
use std::alloc::Allocator;

#[cfg(test)]
mod tests;

/// Where Postgres cuts a name. SQLite cuts none, and gets the same ones. In MySQL the name of a check
/// is unique among all tables of a schema, so there it would need the table's as well.
const LONGEST: usize = 63;

/// What the name of a column's check begins with.
const BEGINS: &str = "cribble ";

/// The name of a column's check: `cribble <column> <word>`, 63 bytes at most. That of the check of its
/// values is `cribble-values <column>`.
///
/// A column that is no plain identifier, or has no room there, stands as its first letters, `_` for
/// each that is no letter, digit or `_` of ASCII, then `~` and eight hex digits of its hash.
#[derive(Clone, Copy, Debug)]
pub struct CheckName<'a> {
  column: &'a str,
  storage: Option<Storage>,
}

impl<'a> CheckName<'a> {
  /// Of that column, in that form.
  pub const fn new(column: &'a str, storage: Storage) -> Self {
    Self {
      column,
      storage: Some(storage),
    }
  }

  /// Of the values of that column.
  pub const fn of_values(column: &'a str) -> Self {
    Self {
      column,
      storage: None,
    }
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

/// Whether the checks of two columns with these names could have one name, in whatever form each
/// lies: their hashes are one, and so are the letters that stand before the hash of the longest word.
pub(crate) fn is_level(a: &str, b: &str) -> bool {
  fn begins(name: &str) -> impl Iterator<Item = char> {
    let shown = |c| if is_letter(c) { c } else { '_' };
    name.chars().map(shown).take(SHOWN - HASH)
  }

  hash(a) == hash(b) && begins(a).eq(begins(b))
}

/// The low half of the FNV-1a of 64 bits.
pub(crate) fn hash(name: &str) -> u32 {
  name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, b| {
    (hash ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
  }) as u32
}

/// The most letters of a plain column for which every such name shows all of them: the longest word
/// has 25, and a blank before it.
pub(crate) const SHOWN: usize = LONGEST - BEGINS.len() - 26;

/// What a hash takes: `~` and eight hex digits.
const HASH: usize = 9;

impl fmt::Display for CheckName<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let Self { column, storage } = self;
    let word = fmt::from_fn(|f| storage.map_or(Ok(()), |storage| write!(f, " {storage}")));
    let begins = match storage {
      Some(_) => BEGINS,
      None => "cribble-values ",
    };
    let mut around = Bytes(0);
    write!(around, "{begins}{word}")?;
    let room = LONGEST.saturating_sub(around.0);
    f.write_str(begins)?;
    if is_plain(column) && column.len() <= room {
      f.write_str(column)?
    } else {
      for c in column.chars().take(room.saturating_sub(HASH)) {
        f.write_char(if is_letter(c) { c } else { '_' })?
      }
      write!(f, "~{:08x}", hash(column))?
    }
    write!(f, "{word}")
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
      let own = Integer::new(of.bits(), of.signed());
      match of.bits() % 8 {
        0 => Ok(()),
        _ => write!(out, " AND {c} BETWEEN {}", own.within(own)),
      }
    }
    Storage::Decimal(of) => {
      write!(out, "{bytes} = {len}")?;
      let (Some(digits), Some(form)) = (of.digits(), form) else {
        let scale = of.scale();
        return write!(out, " AND substr({c}, 1, 2) = x'{scale:04X}'");
      };
      write!(out, " AND {c} BETWEEN ")?;
      decimals(digits, form, alloc, out)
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

/// Writes what holds in each row of a column that has no other values than its type. A null passes.
/// `name` is the column's own, and `values` are those of its enum. It writes nothing where a check of
/// the values says no more than the form does.
pub(crate) fn values_condition<'t, A: Allocator + Clone>(
  name: &str,
  column: &Column<'t>,
  values: impl Iterator<Item = Value<'t>>,
  alloc: A,
  out: &mut dyn fmt::Write,
) -> fmt::Result {
  let c = Quoted(name);
  let form = column.storage();
  let class = match form {
    Storage::I64 | Storage::Coefficient(_) => "integer",
    Storage::Text => "text",
    _ => "blob",
  };
  write!(out, "typeof({c}) IN ('{class}', 'null') AND ")?;
  if column.values().is_some() {
    // else a value could stand there in letters, or with blanks, that no reader knows
    let by_bytes = if form == Storage::Text {
      " COLLATE BINARY"
    } else {
      ""
    };
    write!(out, "{c}{by_bytes} IN (")?;
    for (n, value) in values.enumerate() {
      out.write_str(if n > 0 { ", " } else { "" })?;
      match value.number() {
        Some(number) => write!(out, "{number}")?,
        None => write!(out, "{}", Literal(value.name().bare()))?,
      }
    }
    return out.write_char(')');
  }
  if let Some(most) = column.length().most() {
    let sign = if column.length().is_exact() {
      "="
    } else {
      "<="
    };
    return match form {
      Storage::Text => write!(out, "length(CAST({c} AS BLOB)) {sign} {most}"),
      _ => write!(out, "length({c}) {sign} {most}"),
    };
  }
  let Some(holds) = column.holds() else {
    return Err(fmt::Error);
  };
  match (holds.form(), form) {
    (HoldsForm::Flags(of), _) => write!(out, "({c} & ~{}) = 0", of.mask()),
    (HoldsForm::Integer(of), Storage::Ordered(form)) => {
      let form = Integer::new(form.bits(), form.signed());
      let ends = Integer::new(of.bits(), of.signed()).within(form);
      write!(out, "{c} BETWEEN {ends}")
    }
    (HoldsForm::Integer(of), _) => {
      let of = Integer::new(of.bits(), of.signed());
      let most = i64::MAX >> 63u32.saturating_sub(of.beneath);
      let least = if of.is_signed { -most - 1 } else { 0 };
      write!(out, "{c} BETWEEN {least} AND {most}")
    }
    (HoldsForm::Decimal(of), Storage::Coefficient(_)) => {
      let most = 10i64.pow(of.digits().unwrap_or(0).min(18)) - 1;
      write!(out, "{c} BETWEEN -{most} AND {most}")
    }
    (HoldsForm::Decimal(of), _) => {
      let form = form.holds().unwrap_or(Holds::UNSTATED);
      write!(out, "{c} BETWEEN ")?;
      decimals(of.digits().unwrap_or(0), form, alloc, out)
    }
    _ => Err(fmt::Error),
  }
}

/// The integers of so many bits.
#[derive(Clone, Copy)]
struct Integer {
  /// Without the sign's.
  beneath: u32,
  is_signed: bool,
}

impl Integer {
  /// One of no bits has none for a sign: it holds zero alone.
  fn new(bits: u32, signed: bool) -> Self {
    let is_signed = signed && bits > 0;
    Self {
      beneath: bits - u32::from(is_signed),
      is_signed,
    }
  }

  /// The cells of the smallest and of the largest one, in a column of such integers: as many whole
  /// bytes as that needs, the highest first, and with a sign the highest bit turned round.
  fn within(self, form: Self) -> impl fmt::Display {
    let len = (form.beneath + u32::from(form.is_signed)).div_ceil(8);
    let cell = move |f: &mut fmt::Formatter<'_>, is_largest: bool| {
      f.write_str("x'")?;
      for byte in (0..len).rev() {
        // how many of its low bits are beneath the sign
        let beneath = self.beneath.saturating_sub(byte * 8).min(8);
        let ones = ((1u16 << beneath) - 1) as u8;
        let own = match is_largest {
          true => ones,
          false if self.is_signed => !ones,
          false => 0,
        };
        let turned = if form.is_signed && byte + 1 == len {
          0x80
        } else {
          0
        };
        write!(f, "{:02X}", own ^ turned)?
      }
      f.write_char('\'')
    };
    fmt::from_fn(move |f| {
      cell(f, false)?;
      f.write_str(" AND ")?;
      cell(f, true)
    })
  }
}

/// The cells of the smallest and of the largest coefficient of so many digits.
fn decimals<A: Allocator + Clone>(
  digits: u32,
  form: Holds,
  alloc: A,
  out: &mut dyn fmt::Write,
) -> fmt::Result {
  cell(true, digits, form, alloc.clone(), out)?;
  out.write_str(" AND ")?;
  cell(false, digits, form, alloc, out)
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
