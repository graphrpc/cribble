//! A row held against what its type says of it.
use crate::{
  Cell, ListKind, MemberMeta, Members, Meta, Row,
  link::RawPair,
  path::{Hop, Steps},
};
use core::{error, fmt};
use vitrina::View;

#[cfg(test)]
mod tests;

/// Holds a row against what its type says of it, for the tests of a type that is written by hand.
///
/// There [`Row`] and [`Members`] can say different things, and no compiler sees it: two members
/// swapped in `cell`, or a null for a member that is said to have none. Then an answer from memory is
/// wrong where the one from a database is right. It finds what differs in kind, in layers or in
/// whether a null may stand there; two texts that are never null look the same to it. It holds the
/// key, each `unique` and the pairs of each relation against the members too, through composites.
///
/// A row that a derive wrote agrees with its type.
///
/// ```
/// # use cribble::*;
/// # struct Point { x: i64, label: Option<String> }
/// # impl Row for Point {
/// #   type Of = Self;
/// #   fn cell(&self, member: u16) -> Cell<'_> {
/// #     match member {
/// #       0 => Cell::Value(Number::int(self.x.into()).into()),
/// #       1 => self.label.as_deref().map_or(Cell::Null, |v| Cell::Value(v.into())),
/// #       _ => Cell::Null,
/// #     }
/// #   }
/// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> { None }
/// # }
/// # impl Members for Point {
/// #   type Guarding = guard::Anywhere;
/// #   const PARTS: Parts = Parts::new("Point", &[
/// #     Path::<Point, i64>::new(0).named("x"),
/// #     Path::<Point, String, path::Maybe>::new(1).named("label"),
/// #   ], &[]);
/// # }
/// # impl Composite for Point { type Ops = ops::Opaque; }
/// cribble::check_row(&Point { x: 1, label: None }).unwrap();
/// ```
pub fn check_row<R: Row<Of: Members>>(row: &R) -> Result<(), RowError> {
  let of = Meta::of::<R::Of>();
  declared(of)?;
  given(of, row)
}

/// Where a row, or a key, a `unique` or a relation, disagrees with the members of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = none, new(vis = pub(crate)), get(const))]
pub struct RowError {
  /// The type.
  of: &'static str,
  /// Its member or its relation. `None`: the row gives something for a number that no member has, or
  /// the type's key or one of its `unique` names what it may not.
  name: Option<&'static str>,
  /// What is wrong there.
  fault: RowFault,
}

/// What a row and its type's metadata disagree on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum RowFault {
  /// The row gives a null, and the member is never null.
  Null,
  /// The row gives a value of another kind, a composite for a value, one for many, or the reverse.
  Kind,
  /// The row gives something, and no member has that number.
  Beyond,
  /// A part of the key can be null, is a collection, has no order, or is not there.
  Key,
  /// A member of a `unique` is a collection, cannot be compared, or is not there.
  Unique,
  /// A pair of the relation ties two members that cannot be compared, or one that is not there.
  Pair,
}

impl fmt::Display for RowError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "`{}", self.of)?;
    if let Some(name) = self.name {
      write!(f, ".{name}")?
    }
    f.write_str("` ")?;
    f.write_str(match self.fault {
      RowFault::Null => "is said to be never null, and the row gives a null",
      RowFault::Kind => "is said to be of another kind than what the row gives",
      RowFault::Beyond => "gives something for a number that no member has",
      RowFault::Key => {
        "has a key with a part that can be null, is a collection, has no order or is not there"
      }
      RowFault::Unique => {
        "has a `unique` with a member that is a collection, cannot be compared or is not there"
      }
      RowFault::Pair => "ties two members that cannot be compared, or one that is not there",
    })
  }
}

impl error::Error for RowError {}

/// The member at the end of that way, and whether a null may stand on it.
fn member(of: &'static Meta, at: Steps) -> Option<(&'static MemberMeta, bool)> {
  let (mut here, mut found) = (Some(of), None);
  let mut null = false;
  for hop in at.iter() {
    let Hop::Member(n) = hop else { return None };
    let m = here?.members().get(usize::from(n))?;
    null |= m.is_nullable();
    (here, found) = (m.inside(), Some(m));
  }
  found.map(|m| (m, null))
}

/// What a constant cannot follow, since it cannot ask a composite for its members.
fn declared(of: &'static Meta) -> Result<(), RowError> {
  let fault = |name, fault| Err(RowError::new(of.name(), name, fault));
  let single = |m: &MemberMeta| matches!(m.list(), ListKind::No);
  for part in of.key() {
    match member(of, *part) {
      Some((m, false)) if single(m) && m.ops().eq() && m.ops().ord() => {}
      _ => return fault(None, RowFault::Key),
    }
  }
  for part in of.unique().iter().copied().flatten() {
    match member(of, *part) {
      Some((m, _)) if single(m) && m.ops().eq() => {}
      _ => return fault(None, RowFault::Unique),
    }
  }
  for relation in of.relations() {
    let meets = |pair: &RawPair| {
      let mine = member(relation.root(), relation.way().then(pair.mine()));
      let its = member(relation.to(), pair.its());
      let Some(((mine, _), (its, _))) = mine.zip(its) else {
        return false;
      };
      single(its) && its.ops().eq() && mine.kind() == its.kind() && mine.inside() == its.inside()
    };
    if !relation.pairs().iter().all(meets) {
      return fault(Some(relation.name()), RowFault::Pair);
    }
  }
  Ok(())
}

/// What the row gives at each number, a composite's own members too.
fn given(of: &'static Meta, row: &dyn Row) -> Result<(), RowError> {
  for (n, m) in (0..).zip(of.members()) {
    let fault = |fault| Err(RowError::new(of.name(), Some(m.name()), fault));
    let one = |cell: Cell<'_>, null: bool| match (cell, m.kind(), m.inside()) {
      (Cell::Null, ..) if null => Ok(()),
      (Cell::Null, ..) => fault(RowFault::Null),
      (Cell::Value(v), Some(kind), None) if v.kind() == kind => Ok(()),
      (Cell::Row(row), None, Some(inside)) => given(inside, row),
      _ => fault(RowFault::Kind),
    };
    let null = match m.list() {
      ListKind::List(of) => of.is_nullable(),
      ListKind::Set(of) => of.is_nullable(),
      ListKind::No => {
        one(row.cell(n), m.is_nullable())?;
        if row.each(n, &mut |_| true).is_some() {
          return fault(RowFault::Kind);
        }
        continue;
      }
    };
    let mut seen = Ok(());
    let whole = row.each(n, &mut |cell| {
      seen = one(cell, null);
      seen.is_err()
    });
    seen?;
    match (row.cell(n), whole) {
      (Cell::List, Some(_)) => {}
      (Cell::Null, None) if m.is_nullable() => {}
      (Cell::Null, None) => return fault(RowFault::Null),
      _ => return fault(RowFault::Kind),
    }
  }
  match row.cell(of.members().len() as u16) {
    Cell::Null => Ok(()),
    _ => Err(RowError::new(of.name(), None, RowFault::Beyond)),
  }
}
