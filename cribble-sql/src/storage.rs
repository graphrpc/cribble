use core::{fmt, str::FromStr};
#[cfg(any(feature = "std", feature = "alloc"))]
use cribble::Holds;
use vitrina::View;

#[cfg(test)]
mod tests;

/// How a value lies in its column.
///
/// Each form has one word, which `Display` gives and `FromStr` reads. A word means one form for
/// good, since it stands in the names of constraints and in recorded schemas: a new form gets a new
/// word.
///
/// | Word | In SQLite | A cell |
/// |---|---|---|
/// | `bool` | `INTEGER` | 0 or 1 |
/// | `i64` | `INTEGER` | the number; a `char` is its code point |
/// | `f64` | `REAL` | the number |
/// | `text` | `TEXT` | the text, which has no NUL |
/// | `blob`, `blob(16)` | `BLOB` | the bytes; always 16 of them |
/// | `u64`, `i65`, `u256` | `BLOB` | the integer in the fewest whole bytes, which sort as the numbers do |
/// | `decimal(18,8)`, `decimal(*,8)` | `BLOB` | two bytes of scale, then the coefficient as `i65` lies; it sorts, and SQL cannot sum it |
/// | `coefficient(8)` | `INTEGER` | the coefficient alone, which SQL can sum: 1.5 is 150000000 |
/// | `text-number` | `TEXT` | the one shortest spelling: `-0.5`, `100`, `0` |
/// | `unix-s` `unix-ms` `unix-us` `unix-ns` | `INTEGER` | the time since 1970, in UTC |
///
/// # The type of the column
///
/// SQLite converts what goes into a column by the letters of the column's declared type, and says
/// nothing. Bytes it leaves as they are. A check can refuse the rest, but three words have none, since
/// the right type says all: there a wrong one is seen only when the cell is read.
///
/// - `text` in a `STRING`, a `DATETIME`, a `NUMERIC` or a `DECIMAL(10,2)`: `"007"` is kept as 7.
/// - `f64` in a `NUMERIC` or a `DECIMAL(10,2)`: 2.0 is kept as an integer.
/// - `i64` in a `REAL`: it is kept as a float, rounded beyond 2^53.
///
/// # To convert a column
///
/// From an `INTEGER`, in SQLite from 3.46.1 on, by these two in one transaction, which
/// `BEGIN IMMEDIATE` opens, so that nobody writes between them. What `cell` and `fits` are, the table
/// below says:
///
/// ```sql
/// SELECT count(*) FROM "t" WHERE "x" IS NOT NULL AND NOT (typeof("x") = 'integer' AND fits);
/// UPDATE "t" SET "x" = cell WHERE typeof("x") = 'integer' AND fits;
/// ```
///
/// The first has to say 0. It counts the rows that have no cell in the new form: the second leaves
/// them as they are, and the check of the new form refuses them. A null stays a null, and what was
/// converted is not converted twice. Until it is done `<` finds each old row and `=` none.
///
/// The second fails in a column that takes integers alone: an `INTEGER` one of a `STRICT` table, or
/// one with a check that asks for them, as cribble's own of a `coefficient(8)` does. There the cells
/// go into a new column, `SET "y" = cell`, or the table is built anew, and in the `SELECT` stands
/// `CASE WHEN typeof("x") = 'integer' AND fits THEN cell END`. Either way a row that has no cell gets
/// a null, without a word: so here too the first has to say 0 before.
///
/// | To | `cell` | `fits` |
/// |---|---|---|
/// | `u64` | `unhex(printf('%016x', "x"))` | `"x" >= 0` |
/// | `u128` | `unhex('0000000000000000' \|\| printf('%016x', "x"))` | `"x" >= 0` |
/// | `i128` | `unhex(CASE WHEN "x" < 0 THEN '7fffffffffffffff' ELSE '8000000000000000' END \|\| printf('%016x', "x"))` | `1 = 1` |
/// | `decimal(20,8)`, from its coefficient | `unhex('0008' \|\| CASE WHEN "x" < 0 THEN '7f' ELSE '80' END \|\| printf('%016x', "x"))` | `1 = 1` |
/// | `decimal(18,2)`, the same | `unhex('0002' \|\| printf('%016x', CASE WHEN "x" < 0 THEN "x" + 9223372036854775807 + 1 ELSE "x" - 9223372036854775807 - 1 END))` | `"x" BETWEEN -999999999999999999 AND 999999999999999999` |
/// | `decimal(9,2)`, the same | `unhex('0002' \|\| printf('%08x', "x" + 2147483648))` | `"x" BETWEEN -999999999 AND 999999999` |
///
/// An unsigned integer of more bits has a `00` in front for each byte beyond the eighth. A decimal of
/// other digits has as many nines in `fits`, or `1 = 1` from 19 on, and its scale is the four hex
/// digits in front. Its coefficient, and a signed integer, go by their bytes:
///
/// - Up to seven go as the last line, with two hex digits for a byte, and with 2^(8n - 1) for `n` of
///   them in place of 2147483648.
/// - Eight go as the line above it. 2^63 is a float to SQLite, and a sum with it is wrong, in
///   silence.
/// - Nine go as `decimal(20,8)`. Each one more is an `ff` behind `7f` and a `00` behind `80`.
///
/// Up to 2, 4, 6, 9, 11, 14, 16, 18, 21, 23, 26, 28, 31, 33, 35 and 38 digits have 1 to 16 bytes, and
/// `decimal(*,8)` has 16.
///
/// Where another program wrote a `u64` above 2^63 - 1 as the negative number with the same bits, the
/// first line gives each of them its own number back if `1 = 1` stands for `fits`. Such a cell is no
/// `u64` to cribble, and reading it is an error.
#[vitrina::variants(suffix = Storage, view(view = copy, new(const, vis = pub(crate)), get(const)))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(view = copy, unwrap, try_unwrap)]
#[non_exhaustive]
pub enum Storage {
  /// `bool`.
  Bool,
  /// `i64`: an integer of up to 63 bits and a sign.
  I64,
  /// `f64`.
  F64,
  /// `text`.
  Text,
  /// `blob`, or `blob(16)`.
  Blob {
    /// How many bytes each value has, if all have as many.
    length: Option<u32>,
  },
  /// `u64`, `i65` and wider ones: an integer as bytes.
  Ordered {
    /// Whether it can be below zero.
    signed: bool,
    /// Its bits, the sign's counted.
    bits: u32,
  },
  /// `decimal(18,8)`: a decimal as bytes, with its scale.
  Decimal {
    /// Its digits in all. `None`, which is written `*`: a coefficient of 128 bits.
    digits: Option<u32>,
    /// The digits after the point.
    scale: u16,
  },
  /// `coefficient(8)`: a decimal without its scale. No cell tells what the scale is, so cribble never
  /// takes this form by itself.
  Coefficient {
    /// The digits after the point.
    scale: u16,
  },
  /// `text-number`: a number of any width, as another program may keep it. It can be asked for
  /// equality, and not for a range or an order.
  ///
  /// It keeps the value and not the scale: 1.50 comes back as 1.5. The text has at most 65,538
  /// bytes, which are `-0.` and as many digits as a scale can count. A number with a longer one is
  /// refused, when it is written and when it is read.
  TextNumber,
  /// `unix-s`: whole seconds.
  UnixS,
  /// `unix-ms`: whole milliseconds.
  UnixMs,
  /// `unix-us`: whole microseconds.
  UnixUs,
  /// `unix-ns`: nanoseconds.
  UnixNs,
}

/// The forms of which the word says all.
const PLAIN: [(&str, Storage); 10] = [
  ("bool", Storage::Bool),
  ("i64", Storage::I64),
  ("f64", Storage::F64),
  ("text", Storage::Text),
  ("blob", Storage::BLOB),
  ("text-number", Storage::TextNumber),
  ("unix-s", Storage::UnixS),
  ("unix-ms", Storage::UnixMs),
  ("unix-us", Storage::UnixUs),
  ("unix-ns", Storage::UnixNs),
];

/// The most digits whose coefficient has a count of bits, as `cribble::Holds::decimal` has it.
const MOST_DIGITS: u32 = 1_292_913_983;

impl Storage {
  /// Bytes of any length: `blob`.
  pub const BLOB: Self = Self::Blob(BlobStorage::new(None));

  /// Bytes that are always so many: `blob(16)`.
  pub const fn blob(length: u32) -> Self {
    Self::Blob(BlobStorage::new(Some(length)))
  }

  /// An integer that is never below zero, as bytes: `u64`.
  ///
  /// # Panics
  ///
  /// Below 64 bits: such an integer is an `i64`. In a constant that does not compile.
  pub const fn unsigned(bits: u32) -> Self {
    assert!(
      bits >= 64,
      "an unsigned integer of fewer than 64 bits lies in `Storage::I64`"
    );
    Self::Ordered(OrderedStorage::new(false, bits))
  }

  /// An integer with a sign, as bytes: `i128`. The sign's bit is counted.
  ///
  /// # Panics
  ///
  /// Below 65 bits: such an integer is an `i64`. In a constant that does not compile.
  pub const fn signed(bits: u32) -> Self {
    assert!(
      bits >= 65,
      "a signed integer of up to 64 bits lies in `Storage::I64`"
    );
    Self::Ordered(OrderedStorage::new(true, bits))
  }

  /// A decimal of `digits` in all, `scale` of them after the point: `decimal(18,8)`.
  ///
  /// # Panics
  ///
  /// Above 1,292,913,983 digits. In a constant that does not compile.
  pub const fn decimal(digits: u32, scale: u16) -> Self {
    assert!(
      digits <= MOST_DIGITS,
      "a decimal has at most 1,292,913,983 digits"
    );
    Self::Decimal(DecimalStorage::new(Some(digits), scale))
  }

  /// A decimal whose coefficient has 128 bits: `decimal(*,8)`.
  pub const fn decimal_i128(scale: u16) -> Self {
    Self::Decimal(DecimalStorage::new(None, scale))
  }

  /// A decimal's coefficient in an integer: `coefficient(8)`.
  pub const fn coefficient(scale: u16) -> Self {
    Self::Coefficient(CoefficientStorage::new(scale))
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl Storage {
  /// What such a column can hold, if it holds numbers. Text says nothing of them.
  pub(crate) const fn holds(self) -> Option<Holds> {
    Some(match self {
      Self::I64 => Holds::signed(64),
      Self::Ordered(OrderedStorage { signed: true, bits }) => Holds::signed(bits),
      Self::Ordered(OrderedStorage { bits, .. }) => Holds::unsigned(bits),
      Self::Decimal(DecimalStorage {
        digits: Some(digits),
        scale,
      }) => Holds::decimal(digits, scale),
      Self::Decimal(DecimalStorage { scale, .. })
      | Self::Coefficient(CoefficientStorage { scale }) => Holds::decimal_i128(scale),
      Self::TextNumber => Holds::UNSTATED,
      _ => return None,
    })
  }

  /// How many nanoseconds one step of an instant's column has.
  pub(crate) const fn step(self) -> Option<i128> {
    match self {
      Self::UnixS => Some(1_000_000_000),
      Self::UnixMs => Some(1_000_000),
      Self::UnixUs => Some(1_000),
      Self::UnixNs => Some(1),
      _ => None,
    }
  }
}

/// The word.
impl fmt::Display for Storage {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Some((word, _)) = PLAIN.iter().find(|(_, form)| form == self) {
      return f.write_str(word);
    }
    match self {
      Self::Blob(BlobStorage { length: Some(n) }) => write!(f, "blob({n})"),
      Self::Ordered(OrderedStorage { signed, bits }) => {
        write!(f, "{}{bits}", if *signed { 'i' } else { 'u' })
      }
      Self::Decimal(DecimalStorage {
        digits: Some(digits),
        scale,
      }) => write!(f, "decimal({digits},{scale})"),
      Self::Decimal(DecimalStorage { scale, .. }) => write!(f, "decimal(*,{scale})"),
      Self::Coefficient(CoefficientStorage { scale }) => write!(f, "coefficient({scale})"),
      // the plain ones, which are written by now
      _ => Ok(()),
    }
  }
}

/// This is no word of a stored form, or it is one in another spelling than its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct BadStorage;

impl fmt::Display for BadStorage {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("no stored form has this word")
  }
}

impl core::error::Error for BadStorage {}

/// A count in its one spelling: no sign, and no zero in front.
pub(crate) fn count<T: FromStr>(digits: &str) -> Option<T> {
  let plain = digits == "0" || !digits.starts_with(['0', '+']);
  plain.then(|| digits.parse().ok()).flatten()
}

fn read(word: &str) -> Option<Storage> {
  if let Some((_, form)) = PLAIN.iter().find(|(plain, _)| *plain == word) {
    return Some(*form);
  }
  if let Some((name, inside)) = word.strip_suffix(')').and_then(|w| w.split_once('(')) {
    return match (name, inside.split_once(',')) {
      ("blob", None) => count(inside).map(Storage::blob),
      ("coefficient", None) => count(inside).map(Storage::coefficient),
      ("decimal", Some(("*", scale))) => count(scale).map(Storage::decimal_i128),
      ("decimal", Some((digits, scale))) => {
        let digits = count(digits).filter(|n| *n <= MOST_DIGITS)?;
        count(scale).map(|scale| Storage::decimal(digits, scale))
      }
      _ => None,
    };
  }
  if let Some(bits) = word.strip_prefix('u') {
    count(bits).filter(|n| *n >= 64).map(Storage::unsigned)
  } else {
    let bits = word.strip_prefix('i').and_then(count);
    bits.filter(|n| *n >= 65).map(Storage::signed)
  }
}

/// That word, and no other spelling of it.
impl FromStr for Storage {
  type Err = BadStorage;

  fn from_str(word: &str) -> Result<Self, BadStorage> {
    read(word).ok_or(BadStorage)
  }
}
