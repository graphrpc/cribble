//! Where an operand lies among the cells of a column. Nothing is rounded: what has no cell lies behind
//! one, or outside of all.
use super::{Cell, Encoded, Form, Misfit};
use crate::{Param, Storage};
use cribble::{Fit, HoldsForm, Limbs, Nanos, Number, ValueRef};
use std::alloc::Allocator;

#[cfg(test)]
mod tests;

impl Form {
  /// Where an operand of a filter, or a value of a page token, lies among the cells that a column in
  /// this form can have. Where it has none of its own, those up to [`Fit::Between`]'s are below it and
  /// the others above, or all are on one side. So a test on the cells says what it says in memory of
  /// their values.
  ///
  /// The type's numbers count first, and the column's room second. A text or bytes are a cell
  /// whatever they are, also where [`write`](Self::write) refuses them: another program may have put
  /// them there.
  ///
  /// An operand of another kind than the member's is [`Misfit::Range`]. A checked query has none.
  pub fn fit<'v, A: Allocator + Clone>(
    self,
    operand: ValueRef<'v>,
    alloc: A,
  ) -> Result<Fit<Encoded<'v, A>>, Misfit> {
    let param = match (self.storage, operand) {
      (Storage::Bool, ValueRef::Bool(v)) => Param::I64(v.into()),
      // it is above every other float, and SQLite has none
      (Storage::F64, ValueRef::Float(v)) if v.is_nan() => return Ok(Fit::Above),
      // -0.0 equals 0.0
      (Storage::F64, ValueRef::Float(v)) => Param::F64(v + 0.0),
      (Storage::Text, ValueRef::Text(v)) => Param::Text(v),
      (Storage::Blob(_), ValueRef::Bytes(v)) => Param::Bytes(v),
      (_, ValueRef::Number(v)) => return self.fit_number(v, alloc),
      (unit, ValueRef::Time(v)) => return Ok(fit_time(v, unit.step().ok_or(Misfit::Range)?)),
      _ => return Err(Misfit::Range),
    };
    Ok(Fit::Exact(Encoded(Cell::Lent(param))))
  }

  fn fit_number<'v, A: Allocator + Clone>(
    self,
    n: Number<'_>,
    alloc: A,
  ) -> Result<Fit<Encoded<'v, A>>, Misfit> {
    let column = self.storage.holds().ok_or(Misfit::Range)?;
    let holds = match self.of.holds.form() {
      // between two sets of flags lie numbers that are none, and the column says where
      HoldsForm::Unstated | HoldsForm::Flags(_) => column,
      _ => self.of.holds,
    };
    let (floor, is_cut) = match n.fit_in(holds, alloc.clone())? {
      Fit::Exact(n) => (n, false),
      Fit::Between(n) => (n, true),
      Fit::Above => return Ok(Fit::Above),
      Fit::Below => return Ok(Fit::Below),
    };
    let floor = floor.as_number();
    let cell = match self.cell(floor, holds, alloc) {
      Err(Misfit::Range) => None,
      cell => Some(Encoded(cell?)),
    };
    Ok(place(cell, is_cut, floor.negative()))
  }
}

fn fit_time<'v, A: Allocator>(v: Nanos, step: i128) -> Fit<Encoded<'v, A>> {
  let (units, rest) = (v.get().div_euclid(step), v.get().rem_euclid(step));
  let cell = i64::try_from(units).map(|units| Encoded(Cell::Lent(Param::I64(units))));
  place(cell.ok(), rest != 0, units < 0)
}

/// At a cell, or behind it if something was cut off. Without one it lies outside of all, and as every
/// column has one for zero the sign says on which side.
fn place<C>(cell: Option<C>, is_cut: bool, is_negative: bool) -> Fit<C> {
  match cell {
    Some(cell) if is_cut => Fit::Between(cell),
    Some(cell) => Fit::Exact(cell),
    None if is_negative => Fit::Below,
    None => Fit::Above,
  }
}

/// A mask, a number without a scale, as it is bound beside an integer of 64 bits. Above those a number
/// goes on with its sign, so whatever bits a mask has there ask for the highest one, which is the
/// sign's.
pub fn mask(of: &Number<'_>) -> i64 {
  let goes_on = of.negative() || (1..of.limbs()).any(|i| of.limb(i) != 0);
  (of.limb(0) | (u64::from(goes_on) << 63)) as i64
}
