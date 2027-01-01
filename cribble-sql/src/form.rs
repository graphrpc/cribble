//! Between a neutral value and its cell, both ways. For cribble's own crates.
//!
//! What is written here lies in databases, so none of it changes: another form gets another word.
use crate::{Param, Storage};
use core::fmt;
use cribble::{
  BadNumber, EnumMeta, Fit, Holds, HoldsForm, KindName, Length, Limbs, MemberMeta, Nanos,
  NoNameUnstorable, Number, NumberBuf, OutOfMemory, Unstorable, ValueRef,
  enums::{EnumValue, NO_NAME},
  plan::{Room, is_held},
  stored::{self, StoredError},
};
use packvec::{BytesMut, Utf8BytesMut};
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

pub use crate::{
  sqlite::constraint::{CheckName, condition, is_checked},
  text::Text,
};
pub use fit::mask;

mod fit;
#[cfg(test)]
mod tests;

/// What a column gives back for one cell, lent.
#[derive(Clone, Copy, View)]
#[view(view = copy, unwrap, try_unwrap)]
#[non_exhaustive]
pub enum Raw<'r> {
  /// No value.
  Null,
  /// An integer.
  I64(i64),
  /// A float.
  F64(f64),
  /// Text.
  Text(&'r str),
  /// Bytes.
  Bytes(&'r [u8]),
}

impl Raw<'_> {
  /// How many bytes it lends.
  pub const fn len(&self) -> usize {
    match self {
      Self::Text(v) => v.len(),
      Self::Bytes(v) => v.len(),
      _ => 0,
    }
  }

  /// Whether it lends none.
  pub const fn is_empty(&self) -> bool {
    self.len() == 0
  }
}

/// What the whole set says of two types: an instant, which has no unit by itself, and a `u64`,
/// which lies in an integer with a sign.
#[derive(Clone, Copy, Debug, Default, View)]
#[view(view = copy, get(const))]
pub struct SetWide {
  /// The form of every instant that nothing nearer speaks for.
  #[view(option, with(const), skip(ref, ref_mut))]
  instants: Option<Storage>,
  /// The form of every `u64` that nothing nearer speaks for.
  #[view(option, with(const), skip(ref, ref_mut))]
  u64s: Option<Storage>,
}

impl SetWide {
  /// Nothing is said: a `u64` lies in an integer, and each instant has to say its unit.
  pub(crate) const fn new() -> Self {
    Self {
      instants: None,
      u64s: None,
    }
  }

  /// Whether an instant can lie so.
  pub(crate) fn fits_instants(form: Storage) -> bool {
    Values::numbers(KindName::Time, Holds::UNSTATED)
      .fits(form)
      .is_ok()
  }

  /// Whether a `u64` can.
  pub(crate) fn fits_u64s(form: Storage) -> bool {
    Values::numbers(KindName::Number, Holds::unsigned(64))
      .fits(form)
      .is_ok()
  }
}

/// Why a member cannot lie in a form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum Unfit {
  /// Its type does not say what its numbers are, and nobody named a form.
  NoWidth,
  /// It is an instant, and nobody named its unit.
  NoUnit,
  /// The form is for other values.
  Kind,
  /// The form has another scale.
  Scale,
  /// The form has no room for one of its values.
  Narrow,
  /// It is an enum, which says itself how it is stored.
  Enumerated,
  /// Its codec says of its values what does not go together: that they are an enum by name, and
  /// numbers.
  Contradictory,
}

/// Why a cell is none of a form's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum BadCell {
  /// Another class than the form's.
  Class,
  /// Another count of bytes.
  Length,
  /// Another scale, or more digits after the point than the type has.
  Scale,
  /// Outside what the form or the type holds.
  Range,
  /// A number as text in another spelling than its own.
  Spelling,
  /// No memory was left to read it.
  OutOfMemory,
}

impl From<OutOfMemory> for BadCell {
  fn from(_: OutOfMemory) -> Self {
    Self::OutOfMemory
  }
}

/// Why a value has no cell. What does not fit is refused, and never rounded, cut or made a null.
#[vitrina::variants(suffix = Misfit, view(view = copy, new(const, vis = pub(crate)), get(const)))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy, unwrap, try_unwrap)]
#[non_exhaustive]
pub enum Misfit {
  /// Outside what the column can hold.
  Range,
  /// Finer than the column holds: an instant below its unit, a digit too far after the point.
  Finer,
  /// Longer than the member's `max`.
  Long {
    /// The most bytes.
    max: u32,
  },
  /// Not as long as every value of its type.
  Length {
    /// That length, in bytes.
    exactly: u32,
  },
  /// A NaN, which SQLite would keep as a null.
  NotANumber,
  /// A text with a NUL. SQLite would keep it, but its own dump ends the text there, and so do
  /// `length` and `LIKE`; Postgres takes none.
  Nul,
  /// A null, in a member that is never null.
  Null,
  /// Its type has no stored form for it: an enum's value that has no name, for one.
  Unstorable(Unstorable),
  /// Nothing is wrong with it: no memory was left for its cell.
  OutOfMemory,
}

impl From<OutOfMemory> for Misfit {
  fn from(_: OutOfMemory) -> Self {
    Self::OutOfMemory
  }
}

impl fmt::Display for Misfit {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Range => f.write_str("outside what the column can hold"),
      Self::Finer => f.write_str("finer than the column holds"),
      Self::Long(LongMisfit { max }) => write!(f, "longer than {max} bytes"),
      Self::Length(LengthMisfit { exactly }) => write!(f, "not {exactly} bytes long"),
      Self::NotANumber => f.write_str("not a number, which the database would keep as a null"),
      Self::Nul => f.write_str("a text with a NUL, where a dump of the database would cut it"),
      Self::Null => f.write_str("a null, where a value has to be"),
      Self::Unstorable(why) => why.fmt(f),
      Self::OutOfMemory => f.write_str("no memory was left for its cell"),
    }
  }
}

impl core::error::Error for Misfit {}

/// One value as its column keeps it.
///
/// Text and bytes are the caller's own. A number that is stored as text or bytes is made here: up
/// to 30 bytes lie inside where a pointer has 64 bits, and a longer one takes memory from `A`.
pub struct Encoded<'v, A: Allocator = Global>(Cell<'v, A>);

enum Cell<'v, A: Allocator> {
  Lent(Param<'v>),
  Bytes(BytesMut<A>),
  Text(Utf8BytesMut<A>),
}

impl<A: Allocator> Encoded<'_, A> {
  /// What to bind.
  pub fn param(&self) -> Param<'_> {
    match &self.0 {
      Cell::Lent(param) => *param,
      Cell::Bytes(made) => Param::Bytes(made.as_slice()),
      Cell::Text(made) => Param::Text(made.as_str()),
    }
  }
}

/// It shows no value: this one may be a secret.
impl<A: Allocator> fmt::Debug for Encoded<'_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.param().fmt(f)
  }
}

/// Where a number is made while a cell is read.
pub struct Scratch<A: Allocator = Global> {
  number: Option<NumberBuf<A>>,
  alloc: A,
}

impl<A: Allocator> Scratch<A> {
  /// In that memory.
  pub const fn new_in(alloc: A) -> Self {
    Self {
      number: None,
      alloc,
    }
  }

  /// The allocator that backs wide numbers kept in this scratch space.
  pub(crate) const fn alloc(&self) -> &A {
    &self.alloc
  }

  /// Stores a wide number and returns a borrowed view of it.
  pub(crate) fn keep(&mut self, number: NumberBuf<A>) -> Number<'_> {
    self.number.insert(number).as_number()
  }
}

/// How the values of a member lie in their column, and which values its type has.
#[derive(Clone, Copy, Debug, View)]
#[view(view = copy)]
pub struct Form {
  /// The form.
  storage: Storage,
  #[view(skip(get))]
  of: Values,
}

/// What a type says of its values, as far as a column needs it.
#[derive(Clone, Copy, Debug)]
struct Values {
  /// `None`: a composite, which has no column of its own.
  kind: Option<KindName>,
  holds: Holds,
  length: Length,
  names: Option<&'static EnumMeta>,
}

impl Values {
  const fn numbers(kind: KindName, holds: Holds) -> Self {
    Self {
      kind: Some(kind),
      holds,
      length: Length::UNSTATED,
      names: None,
    }
  }

  /// The nearer word wins: the column's own, else the type's, else the set's, else the default.
  fn form(self, named: Option<Storage>, set: SetWide) -> Result<Form, Unfit> {
    let storage = match named {
      Some(storage) => storage,
      None => self.usual(set)?,
    };
    self.fits(storage)?;
    Ok(Form { storage, of: self })
  }

  /// The form where a mapping says nothing.
  fn usual(&self, set: SetWide) -> Result<Storage, Unfit> {
    Ok(match (self.kind.ok_or(Unfit::Kind)?, self.holds.form()) {
      (KindName::Bool, _) => Storage::Bool,
      (KindName::Float, _) => Storage::F64,
      (KindName::Text, _) => Storage::Text,
      (KindName::Bytes, _) => self.bytes(),
      (KindName::Time, _) => set.instants.ok_or(Unfit::NoUnit)?,
      (KindName::Number, _) if self.names.is_some() => Storage::I64,
      (KindName::Number, HoldsForm::Unstated) => return Err(Unfit::NoWidth),
      (KindName::Number, HoldsForm::Flags(_)) => Storage::I64,
      (KindName::Number, HoldsForm::Integer(of)) => match (of.signed(), of.bits()) {
        (false, 64) if of.uses_all_bits() => Storage::unsigned(64),
        (false, 64) => set.u64s.unwrap_or(Storage::I64),
        (_, ..=64) => Storage::I64,
        (true, bits) => Storage::signed(bits),
        (false, bits) => Storage::unsigned(bits),
      },
      (KindName::Number, HoldsForm::Decimal(of)) => match of.digits() {
        Some(digits) => Storage::decimal(digits, of.scale()),
        None => Storage::decimal_i128(of.scale()),
      },
      _ => return Err(Unfit::Kind),
    })
  }

  const fn bytes(&self) -> Storage {
    match self.length.most() {
      Some(n) if self.length.is_exact() => Storage::blob(n),
      _ => Storage::BLOB,
    }
  }

  /// Whether such a column is for the type's values. [`Form::of`] says where it may lack room for
  /// one of them.
  fn fits(&self, storage: Storage) -> Result<(), Unfit> {
    if let Some(names) = self.names {
      let form = match (self.kind, names.is_by_number()) {
        (Some(KindName::Number), true) => Storage::I64,
        (Some(KindName::Text), false) => Storage::Text,
        _ => return Err(Unfit::Contradictory),
      };
      if form == Storage::I64 && has_room(self.holds, form).is_err() {
        return Err(Unfit::Contradictory);
      }
      return (storage == form).then_some(()).ok_or(Unfit::Enumerated);
    }
    let right = match self.kind {
      Some(KindName::Bool) => storage == Storage::Bool,
      Some(KindName::Float) => storage == Storage::F64,
      Some(KindName::Text) => storage == Storage::Text,
      Some(KindName::Bytes) => storage == self.bytes(),
      Some(KindName::Time) => storage.step().is_some(),
      Some(KindName::Number) => return has_room(self.holds, storage),
      _ => false,
    };
    right.then_some(()).ok_or(Unfit::Kind)
  }

  /// Why an enum's value has no text, if this is what stands for one that has none.
  fn nameless(&self, text: &str) -> Option<Unstorable> {
    // an enum whose catch-all holds any name states no length, and this is a name like others there
    let has_none = |of: &&EnumMeta| text == NO_NAME && of.length() != Length::UNSTATED;
    let of = self.names.filter(has_none)?.name();
    Some(Unstorable::NoName(NoNameUnstorable::new(of, None)))
  }
}

/// Whether a form is for the numbers that a type holds, and has room for each of them.
pub(crate) fn has_room(holds: Holds, storage: Storage) -> Result<(), Unfit> {
  let room = |has: bool| if has { Ok(()) } else { Err(Unfit::Narrow) };
  match (holds.form(), storage) {
    (_, _) if storage.holds().is_none() => Err(Unfit::Kind),
    (HoldsForm::Unstated, _) => Ok(()),
    (HoldsForm::Flags(_) | HoldsForm::Integer(_), Storage::I64) => Ok(()),
    (HoldsForm::Integer(_) | HoldsForm::Decimal(_), Storage::TextNumber) => Ok(()),
    (HoldsForm::Integer(of), Storage::Ordered(form)) => room(match (of.signed(), form.signed()) {
      (false, true) => form.bits() > of.bits(),
      (true, false) => false,
      _ => form.bits() >= of.bits(),
    }),
    (HoldsForm::Decimal(of), Storage::Decimal(form)) => {
      if of.scale() != form.scale() {
        return Err(Unfit::Scale);
      }
      room(match (of.digits(), form.digits()) {
        (Some(of), Some(form)) => form >= of,
        // 2^127 has 39 digits, and 10^38 is below it
        (Some(of), None) => of <= 38,
        (None, Some(form)) => form >= 39,
        (None, None) => true,
      })
    }
    (HoldsForm::Decimal(of), Storage::Coefficient(form)) if of.scale() != form.scale() => {
      Err(Unfit::Scale)
    }
    (HoldsForm::Decimal(_), Storage::Coefficient(_)) => Ok(()),
    _ => Err(Unfit::Kind),
  }
}

/// The most bytes that the text of a number has: `-0.`, and as many digits as a scale can count. The
/// check of such a column says so too.
const LONGEST: usize = 65_538;

/// How many digits stand before the point and behind it, if a number is spelled as `spell` does it.
fn spelled(text: &str) -> Option<(usize, usize)> {
  let digits = text.strip_prefix('-').unwrap_or(text);
  let (whole, part) = match digits.split_once('.') {
    Some((whole, part)) => (whole, Some(part)),
    None => (digits, None),
  };
  let are_digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
  let right = are_digits(whole)
    && (whole == "0" || !whole.starts_with('0'))
    && part.is_none_or(|part| are_digits(part) && !part.ends_with('0'))
    && text != "-0";
  right.then_some((whole.len(), part.map_or(0, str::len)))
}

/// The shortest text of a number, if that is no longer than [`LONGEST`].
fn spell<A: Allocator + Clone>(n: &Number<'_>, alloc: A) -> Result<Utf8BytesMut<A>, Misfit> {
  let (mut short, mut at) = ([0; 39], 39);
  let long;
  let digits = match n.coefficient() {
    Some(v) => {
      let mut left = v.unsigned_abs();
      while left > 0 {
        at -= 1;
        short[at] = b'0' + (left % 10) as u8;
        left /= 10
      }
      &short[at..]
    }
    None => {
      // below its topmost limb each has 19 digits and a little more. Digits take time by the square
      // of their count, so a number that is far too long is refused before any is made
      let sign = if n.negative() { u64::MAX } else { 0 };
      let top = (0..n.limbs()).rev().find(|i| n.limb(*i) != sign);
      let least = top.unwrap_or(0).saturating_mul(19);
      if least >= LONGEST + usize::from(n.scale()) {
        return Err(Misfit::Range);
      }
      long = digits(n, alloc.clone())?;
      &long[..]
    }
  };
  // a zero at the end of what follows the point says nothing, and in 0 nothing follows it
  let scale = if digits.is_empty() {
    0
  } else {
    usize::from(n.scale())
  };
  let idle = digits.iter().rev().take(scale).take_while(|d| **d == b'0');
  let idle = idle.count();
  let (digits, scale) = (&digits[..digits.len() - idle], scale - idle);
  let (whole, part) = digits.split_at(digits.len().saturating_sub(scale));

  let behind = if scale > 0 { scale + 1 } else { 0 };
  let len = usize::from(n.negative()) + whole.len().max(1) + behind;
  if len > LONGEST {
    return Err(Misfit::Range);
  }
  let mut text = Utf8BytesMut::try_with_capacity_in(len, alloc).map_err(|_| OutOfMemory)?;
  let mut put = |c: char| text.try_push(c).map_err(|_| OutOfMemory);
  if n.negative() {
    put('-')?
  }
  if whole.is_empty() {
    put('0')?
  }
  whole.iter().try_for_each(|d| put(char::from(*d)))?;
  if scale > 0 {
    put('.')?;
    (part.len()..scale).try_for_each(|_| put('0'))?;
    part.iter().try_for_each(|d| put(char::from(*d)))?
  }
  Ok(text)
}

/// The digits of a coefficient of any width, without its sign.
pub(crate) fn digits<A: Allocator + Clone>(
  n: &Number<'_>,
  alloc: A,
) -> Result<Vec<u8, A>, OutOfMemory> {
  const BY: u128 = 10u128.pow(19);
  let (count, mut left) = (n.limbs(), Vec::new_in(alloc.clone()));
  left.room(count.saturating_add(1))?;
  // the size of a negative one is `!x + 1`, which can have a limb more
  let mut carry = n.negative();
  for i in 0..count {
    let limb = if n.negative() { !n.limb(i) } else { n.limb(i) };
    let (limb, over) = limb.overflowing_add(carry.into());
    left.push(limb);
    carry = over
  }
  left.push(carry.into());

  // 19 digits at once, the last of them first: 2^64 has a little more than 19
  let mut digits = Vec::new_in(alloc);
  digits.room(left.len().saturating_mul(20).saturating_add(19))?;
  while let Some(top) = left.last() {
    if *top == 0 {
      left.pop();
      continue;
    }
    let mut rest = 0;
    for limb in left.iter_mut().rev() {
      let v = (rest << 64) | u128::from(*limb);
      *limb = (v / BY) as u64;
      rest = v % BY
    }
    for _ in 0..19 {
      digits.push(b'0' + (rest % 10) as u8);
      rest /= 10
    }
  }
  while digits.last() == Some(&b'0') {
    digits.pop();
  }
  digits.reverse();
  Ok(digits)
}

impl fmt::Display for Unfit {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::NoWidth => "its type does not say which numbers it holds",
      Self::NoUnit => "it is an instant, and its unit is said nowhere",
      Self::Kind => "that form is for other values",
      Self::Scale => "its scale is another",
      Self::Narrow => "one of its values would have no room there",
      Self::Enumerated => "an enum says itself how it is stored",
      Self::Contradictory => "its codec says of its values what does not go together",
    })
  }
}

/// What of an enum's value is in its column: its number, or its name.
pub(crate) fn as_stored(of: &EnumMeta, value: &EnumValue) -> (Option<u32>, &'static str) {
  match of.is_by_number() {
    true => (value.number(), ""),
    false => (None, value.name()),
  }
}

/// Whether a check of the values can say more than the form does: the numbers or the names of an enum
/// that takes no others, the declared flags, the range of a number that is narrower than its column,
/// the length of a text or of bytes that the form does not name. `is_open` is an enum's.
pub(crate) fn can_be_checked(
  storage: Storage,
  holds: Holds,
  length: Length,
  is_open: Option<bool>,
) -> bool {
  if let Some(is_open) = is_open {
    return !is_open;
  }
  let form = storage.holds().map(|form| form.form());
  match (holds.form(), form, storage) {
    (_, _, Storage::Text) => length.most().is_some(),
    (_, _, Storage::Blob(form)) => length.most().is_some() && form.length().is_none(),
    (HoldsForm::Flags(_), ..) => true,
    (HoldsForm::Integer(of), Some(HoldsForm::Integer(form)), _) => {
      // the largest number has as many bits as there are without the sign's
      let most = |bits: u32, signed: bool| bits.saturating_sub(signed.into());
      let has_less = most(of.bits(), of.signed()) < most(form.bits(), form.signed());
      has_less || (form.signed() && !of.signed())
    }
    // 64 bits have room for 18 whole digits, and 128 for 38
    (HoldsForm::Decimal(of), _, Storage::Coefficient(_)) => {
      of.digits().is_some_and(|digits| digits <= 18)
    }
    (HoldsForm::Decimal(of), Some(HoldsForm::Decimal(form)), _) => {
      (of.digits()).is_some_and(|digits| digits < form.digits().unwrap_or(39))
    }
    _ => false,
  }
}

impl Form {
  /// Whether a composite or a collection is there.
  pub(crate) const PRESENCE: Self = Self {
    storage: Storage::Bool,
    of: Values::numbers(KindName::Bool, Holds::UNSTATED),
  };

  /// Where an element stands.
  pub(crate) const POSITION: Self = Self {
    storage: Storage::I64,
    of: Values::numbers(KindName::Number, Holds::signed(64)),
  };

  /// Whether a check of the values can say more than the form does.
  pub(crate) fn has_checkable_values(&self) -> bool {
    let holds = self.holds().or(self.storage.holds());
    let is_open = self.of.names.map(EnumMeta::is_open);
    let holds = holds.unwrap_or(Holds::UNSTATED);
    can_be_checked(self.storage, holds, self.length(), is_open)
  }

  /// Whether a check of the values says the same of another column in this form. An enum that takes
  /// others has none.
  pub(crate) fn is_checked_like(&self, other: &Self) -> bool {
    let cells = |of: &'static EnumMeta| of.values().iter().map(|value| as_stored(of, value));
    let are_in = |some, all| cells(some).all(|one| cells(all).any(|other| one == other));
    let are_alike = match (self.of.names, other.of.names) {
      (Some(a), Some(b)) => are_in(a, b) && are_in(b, a),
      (a, b) => a.is_none() && b.is_none(),
    };
    are_alike && (self.holds(), self.length()) == (other.holds(), other.length())
  }

  /// What the type holds, where its values are numbers and the form does not say it.
  pub(crate) fn holds(&self) -> Option<Holds> {
    let own = self.storage.holds()?;
    let holds = match self.of.holds.form() {
      // that all bits are used has chosen a form, and says no more of the numbers
      HoldsForm::Integer(of) if of.uses_all_bits() => Holds::unsigned(of.bits()),
      _ => self.of.holds,
    };
    (holds != Holds::UNSTATED && holds != own).then_some(holds)
  }

  /// How long a text or bytes can be, where neither the form says it nor the names of an enum. Beside
  /// those of one that takes no others it is said only where one of them is no such text.
  pub(crate) fn length(&self) -> Length {
    let is_said = match (self.storage, self.of.names) {
      (Storage::Text, None) => false,
      (Storage::Text, Some(names)) if names.is_open() => names.length() == self.of.length,
      (Storage::Text, Some(names)) => {
        let fits = |value: &EnumValue| self.measure(value.name().len()).is_ok();
        names.values().iter().all(fits)
      }
      (Storage::Blob(form), _) => form.length().is_some(),
      _ => true,
    };
    if is_said {
      Length::UNSTATED
    } else {
      self.of.length
    }
  }

  /// The values of an enum.
  pub(crate) const fn names(&self) -> Option<&'static EnumMeta> {
    self.of.names
  }

  /// The form of a member's column, or of an element's if the member is a collection. The column's
  /// own word wins over the type's, which is `all_bits`, that over the set's, and that over the
  /// default.
  ///
  /// It has room for each value of the type, but for these, which [`write`](Self::write) refuses:
  ///
  /// - in an `i64` or a `coefficient`, a number beyond its 64 bits. Other programs keep their numbers
  ///   so;
  /// - in the form that a mapping names for a type which does not say what it holds, a number that
  ///   the form does not have;
  /// - an instant that is finer than the unit, or too far from 1970 for 64 bits of them;
  /// - in a `text-number`, a number whose text has more than 65,538 bytes.
  pub fn of(member: &MemberMeta, named: Option<Storage>, set: SetWide) -> Result<Self, Unfit> {
    let values = Values {
      kind: member.kind(),
      holds: member.holds(),
      length: member.length(),
      names: member.values(),
    };
    values.form(named, set)
  }

  /// A value as its cell. A null has one in every form: whether it may be there is the column's to
  /// say.
  ///
  /// A value of another kind than the member's is [`Misfit::Range`]. The typed doors let none
  /// through.
  pub fn write<'v, A: Allocator + Clone>(
    self,
    value: Option<ValueRef<'v>>,
    alloc: A,
  ) -> Result<Encoded<'v, A>, Misfit> {
    let Some(value) = value else {
      return Ok(Encoded(Cell::Lent(Param::Null)));
    };
    let param = match (self.storage, value) {
      (Storage::Bool, ValueRef::Bool(v)) => Param::I64(v.into()),
      (Storage::F64, ValueRef::Float(v)) if v.is_nan() => return Err(Misfit::NotANumber),
      // -0.0 equals 0.0, and SQLite makes it that
      (Storage::F64, ValueRef::Float(v)) => Param::F64(v + 0.0),
      (Storage::Text, ValueRef::Text(v)) => {
        if let Some(why) = self.of.nameless(v) {
          return Err(Misfit::Unstorable(why));
        }
        self.measure(v.len())?;
        if v.contains('\0') {
          return Err(Misfit::Nul);
        }
        Param::Text(v)
      }
      (Storage::Blob(_), ValueRef::Bytes(v)) => {
        self.measure(v.len())?;
        Param::Bytes(v)
      }
      (_, ValueRef::Number(v)) => return self.write_number(v, alloc).map(Encoded),
      (unit, ValueRef::Time(v)) => {
        let step = unit.step().ok_or(Misfit::Range)?;
        if v.get().rem_euclid(step) != 0 {
          return Err(Misfit::Finer);
        }
        let steps = i64::try_from(v.get().div_euclid(step));
        Param::I64(steps.map_err(|_| Misfit::Range)?)
      }
      _ => return Err(Misfit::Range),
    };
    Ok(Encoded(Cell::Lent(param)))
  }

  fn measure(&self, len: usize) -> Result<(), Misfit> {
    match self.of.length.most() {
      Some(n) if self.of.length.is_exact() && len as u64 != u64::from(n) => {
        Err(Misfit::Length(LengthMisfit::new(n)))
      }
      Some(max) if len as u64 > max.into() => Err(Misfit::Long(LongMisfit::new(max))),
      _ => Ok(()),
    }
  }

  fn write_number<'v, A: Allocator + Clone>(
    &self,
    n: Number<'_>,
    alloc: A,
  ) -> Result<Cell<'v, A>, Misfit> {
    let form = self.storage.holds().ok_or(Misfit::Range)?;
    // the scale is the column's, or where that is a text, the type's own
    let to = if form.bits().is_some() {
      form
    } else {
      self.of.holds
    };
    if to.bits().is_none() || n.scale() == to.scale() {
      return self.cell(n, self.of.holds, alloc);
    }
    match n.fit_in(to, alloc.clone())? {
      Fit::Exact(n) => self.cell(n.as_number(), self.of.holds, alloc),
      Fit::Between(_) => Err(Misfit::Finer),
      _ => Err(Misfit::Range),
    }
  }

  /// The cell of a number that has the scale of its column. [`Misfit::Range`]: it is none of those
  /// that are held, or the column has no room for it.
  fn cell<'v, A: Allocator + Clone>(
    &self,
    n: Number<'_>,
    held: Holds,
    alloc: A,
  ) -> Result<Cell<'v, A>, Misfit> {
    if !is_held(&n, held) {
      return Err(Misfit::Range);
    }
    match self.storage {
      Storage::TextNumber => Ok(Cell::Text(spell(&n, alloc)?)),
      Storage::Ordered(_) | Storage::Decimal(_) => {
        let form = self.storage.holds().ok_or(Misfit::Range)?;
        let len = stored::len(form).ok_or(Misfit::Range)?;
        let mut cell = BytesMut::new_in(alloc);
        cell.try_resize(len, 0).map_err(|_| Misfit::OutOfMemory)?;
        stored::write(n, form, cell.as_mut_slice()).map_err(|_| Misfit::Range)?;
        Ok(Cell::Bytes(cell))
      }
      _ => {
        let v = n.coefficient().and_then(|v| i64::try_from(v).ok());
        Ok(Cell::Lent(Param::I64(v.ok_or(Misfit::Range)?)))
      }
    }
  }

  /// What a cell says, or a null. It takes what [`write`](Self::write) makes, and of text and bytes a
  /// little more: what is above the member's `max`, since a smaller one leaves the old rows as they
  /// are; a text of any length, even where all of the type's have one; and a text with a NUL, which
  /// another program may have written.
  ///
  /// A number is held against the type as well. So one below zero in the column of a `u64`, which
  /// another program may have written for a large one, is an error, whatever a codec would make of it.
  pub fn read<'r, A: Allocator + Clone>(
    self,
    raw: Raw<'r>,
    scratch: &'r mut Scratch<A>,
  ) -> Result<Option<ValueRef<'r>>, BadCell> {
    let number = match (self.storage, raw) {
      (_, Raw::Null) => return Ok(None),
      (Storage::Bool, Raw::I64(v)) => {
        let v = u8::try_from(v).ok().filter(|v| *v < 2);
        return Ok(Some(ValueRef::Bool(v.ok_or(BadCell::Range)? == 1)));
      }
      (Storage::F64, Raw::F64(v)) if v.is_nan() => return Err(BadCell::Range),
      (Storage::F64, Raw::F64(v)) => return Ok(Some(ValueRef::Float(v))),
      (Storage::Text, Raw::Text(v)) => return Ok(Some(ValueRef::Text(v))),
      (Storage::Blob(of), Raw::Bytes(v)) => {
        return match of.length() {
          Some(n) if v.len() as u64 != u64::from(n) => Err(BadCell::Length),
          _ => Ok(Some(ValueRef::Bytes(v))),
        };
      }
      (Storage::I64, Raw::I64(v)) => Number::int(v.into()),
      (Storage::Coefficient(of), Raw::I64(v)) => Number::int(v.into()).over(of.scale()),
      (Storage::Ordered(_) | Storage::Decimal(_), Raw::Bytes(v)) => {
        let form = self.storage.holds().ok_or(BadCell::Class)?;
        stored::read(v, form).map_err(|why| match why {
          StoredError::Length => BadCell::Length,
          StoredError::Scale => BadCell::Scale,
          _ => BadCell::Range,
        })?
      }
      (Storage::TextNumber, Raw::Text(v)) => self.read_text(v, scratch)?,
      (unit, Raw::I64(v)) => {
        let step = unit.step().ok_or(BadCell::Class)?;
        return Ok(Some(ValueRef::Time(Nanos::new(i128::from(v) * step))));
      }
      _ => return Err(BadCell::Class),
    };
    if is_held(&number, self.of.holds) {
      Ok(Some(ValueRef::Number(number)))
    } else {
      Err(BadCell::Range)
    }
  }

  fn read_text<'r, A: Allocator + Clone>(
    &self,
    text: &str,
    scratch: &'r mut Scratch<A>,
  ) -> Result<Number<'r>, BadCell> {
    if text.len() > LONGEST {
      return Err(BadCell::Range);
    }
    let (whole, part) = spelled(text).ok_or(BadCell::Spelling)?;
    let (holds, alloc) = (self.of.holds, &scratch.alloc);
    if let Some(bits) = holds.bits() {
      if part > holds.scale().into() {
        return Err(BadCell::Scale);
      }
      // to read digits takes time by their square, so what no value can have is not read; log10 2
      // is a little less than 0.30103
      if whole as u64 > u64::from(bits) * 30_103 / 100_000 + 1 {
        return Err(BadCell::Range);
      }
    }
    let read = NumberBuf::parse_in(text, u32::MAX, alloc.clone()).map_err(|why| match why {
      BadNumber::Digits => BadCell::Scale,
      BadNumber::OutOfMemory => BadCell::OutOfMemory,
      _ => BadCell::Spelling,
    })?;
    let n = read.as_number();
    let read = if holds.bits().is_none() || n.scale() == holds.scale() {
      read
    } else {
      match n.fit_in(holds, alloc.clone())? {
        Fit::Exact(n) => n,
        _ => return Err(BadCell::Range),
      }
    };
    Ok(scratch.number.insert(read).as_number())
  }
}
