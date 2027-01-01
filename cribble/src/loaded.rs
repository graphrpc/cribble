//! Rows that are at hand when a query is asked in memory.
use crate::{Entity, Meta, OutOfMemory, Row, memory::Room};
use core::fmt;
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

#[cfg(test)]
mod tests;

/// The rows of other entities that a query reads through its relations, all that there are of each. A
/// [`Matcher`](crate::Matcher) takes them for the whole table: a row that is left out is one that does
/// not exist. Give it those too that the viewer may not see: the guards are run here, and one that lets
/// pass where no row of some kind is there needs the hidden ones.
///
/// ```
/// # use cribble::{path::*, *};
/// # struct Project {
/// #   id: i64,
/// # }
/// # impl Row for Project {
/// #   type Of = Self;
/// #   fn cell(&self, member: u16) -> Cell<'_> {
/// #     match member {
/// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
/// #       _ => Cell::Null,
/// #     }
/// #   }
/// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
/// #     None
/// #   }
/// # }
/// # impl Members for Project {
/// #   type Guarding = guard::Ready;
/// #   const PARTS: Parts = Parts::new("Project", &[Path::<Project, i64>::new(0).named("id")], &[]);
/// # }
/// # impl Entity for Project {
/// #   type Key = i64;
/// #   type KeyPaths = (Path<Project, i64>,);
/// #   const KEY: Self::KeyPaths = (Path::new(0),);
/// # }
/// let (open, archived) = ([Project { id: 1 }], [Project { id: 2 }]);
/// // both are the projects that there are
/// let loaded = Loaded::new().with(&open).with(&archived);
/// ```
///
/// The rows are only borrowed. Where the memory for the list of them runs out, it says so to whoever
/// asks for a matcher, and never gives one that knows fewer rows.
#[derive(View)]
#[view(view = none, skip(get))]
pub struct Loaded<'r, A: Allocator = Global> {
  /// Of each slice its entity, and where its rows end among all of them.
  slices: Vec<(&'static Meta, usize), A>,
  rows: Vec<Loose<'r>, A>,
  /// Whether every row that was given is among them.
  #[view(get(by = copy, const, vis = pub(crate)))]
  whole: Result<(), OutOfMemory>,
}

/// A row of any entity.
pub(crate) type Loose<'r> = &'r (dyn Row + Sync);

impl Loaded<'_> {
  /// No row of any entity yet: whatever needs one is refused.
  pub const fn new() -> Self {
    Self {
      slices: Vec::new(),
      rows: Vec::new(),
      whole: Ok(()),
    }
  }
}

impl Default for Loaded<'_> {
  fn default() -> Self {
    Self::new()
  }
}

impl<A: Allocator + Clone> Loaded<'_, A> {
  /// The same, with its list in that memory.
  pub fn new_in(alloc: A) -> Self {
    Self {
      slices: Vec::new_in(alloc.clone()),
      rows: Vec::new_in(alloc),
      whole: Ok(()),
    }
  }
}

impl<'r, A: Allocator> Loaded<'r, A> {
  /// These too, beside whatever was given of their entity before. An empty slice says that there are
  /// none, and without any slice nothing is known.
  ///
  /// A row that is given twice counts twice, and so do two of one key. Behind a relation to one both
  /// are there then, and `is(p)` and its `not` can both hold.
  ///
  /// The rows are read from several threads if the matcher is, so they are `Sync`.
  #[must_use]
  pub fn with<R>(self, rows: &'r [R]) -> Self
  where
    R: Row<Of: Entity> + Sync,
  {
    let loose = rows.iter().map(|row| -> Loose<'r> { row });
    self.put(Meta::of::<R::Of>(), loose)
  }

  pub(crate) fn put(
    mut self,
    of: &'static Meta,
    rows: impl ExactSizeIterator<Item = Loose<'r>>,
  ) -> Self {
    self.whole = self.whole.and_then(|()| {
      self.rows.try_reserve(rows.len()).map_err(|_| OutOfMemory)?;
      self.rows.extend(rows);
      self.slices.give((of, self.rows.len()))
    });
    self
  }

  /// The rows of that entity. `None`: nobody has said which there are.
  pub(crate) fn of(&self, of: &'static Meta) -> Option<impl Iterator<Item = Loose<'r>>> {
    let ends = self.slices.iter().map(|(_, end)| *end);
    let starts = core::iter::once(0).chain(ends);
    let mut slices = self
      .slices
      .iter()
      .zip(starts)
      .filter(move |((one, _), _)| *one == of)
      .map(move |((_, end), start)| self.rows[start..*end].iter().copied());
    let first = slices.next()?;
    Some(first.chain(slices.flatten()))
  }
}

/// It names the entities and shows no row.
impl<A: Allocator> fmt::Debug for Loaded<'_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let names = self.slices.iter().map(|(of, _)| of.name());
    f.debug_list().entries(names).finish()
  }
}
