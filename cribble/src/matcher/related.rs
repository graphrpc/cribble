//! Rows of other entities, found by the members that a relation compares.
use super::{
  heap::{heap, sorted},
  *,
};
use crate::{
  Limit, MemberMeta,
  loaded::Loose,
  meta::leaves,
  operand::Operand,
  reach::{Reach, Side, member},
};
use vitrina::View;

#[cfg(test)]
mod tests;

/// The members that a relation compares, on both of its sides. The metadata alone have made it, so no
/// row decides whether there is one.
#[derive(View)]
#[view(view = none, skip(get))]
pub(super) struct Way<A: Allocator> {
  /// The relation, by its place in [`Plan::links`].
  #[view(get(by = copy, const, vis = pub(super)))]
  link: u16,
  near: Members<A>,
  far: Members<A>,
}

impl<A: Allocator + Clone> Way<A> {
  pub(super) fn new(link: u16, reach: &Reach, alloc: &A) -> Result<Self, Rejection> {
    let (near, far) = reach.paired()?;
    let near = Members::new(reach, reach.from(), near, alloc)?;
    let far = Members::new(reach, reach.far(), far, alloc)?;
    // whoever holds two rows together reads both sides by one number
    if near.all.len() != far.all.len() {
      return Err(reach.unpaired());
    }
    Ok(Self { link, near, far })
  }
}

/// The members of one side, each whole composite as its leaves.
struct Members<A: Allocator> {
  /// The collection whose elements have them, if one has.
  list: Option<Steps>,
  all: Vec<(Steps, &'static MemberMeta), A>,
}

impl<A: Allocator + Clone> Members<A> {
  fn new(reach: &Reach, of: &'static Meta, side: Side, alloc: &A) -> Result<Self, Rejection> {
    let mut all = Vec::new_in(alloc.clone());
    for (at, below) in side.members().zip(side.below()) {
      let Some(m) = member(of, at) else {
        return Err(reach.unpaired());
      };
      let Some(inside) = m.inside() else {
        all.give((below, m))?;
        continue;
      };
      let mut given = Ok(());
      // the whole way is held to its limit, and not what is left of it from an element
      let fits = leaves(inside, at, &mut |leaf, m| {
        if m.inside().is_none() && given.is_ok() {
          given = all.give((leaf.skip(at.len() - below.len()), m))
        }
        true
      });
      if !fits {
        return Err(Rejection::over(Limit::Steps));
      }
      given?
    }
    Ok(Self {
      list: side.list(),
      all,
    })
  }
}

impl<A: Allocator> Members<A> {
  /// What a row, or an element, has at that member. `None`: a null, or what breaks the word of its
  /// type. That meets nothing, and a value without a stored form neither: two that are unknown would
  /// meet each other.
  fn value<'c>(&self, n: usize, here: Cell<'c>) -> Option<ValueRef<'c>> {
    let (at, m) = self.all[n];
    match here.at(at) {
      Cell::Value(v) if m.kind() == Some(v.kind()) && m.lacks_form(v).is_none() => Some(v),
      _ => None,
    }
  }
}

/// A value of a far row.
enum Kept<'r, A: Allocator> {
  Lent(ValueRef<'r>),
  /// Of an element, which is lent for a moment.
  Own(Operand<A>),
}

impl<A: Allocator> Kept<'_, A> {
  fn get(&self) -> ValueRef<'_> {
    match self {
      Self::Lent(v) => *v,
      Self::Own(v) => v.get(),
    }
  }
}

/// A far row by its values, which begin at that place among all.
struct Entry<'r> {
  values: usize,
  row: Loose<'r>,
}

/// The rows behind a relation. It has those that it was given, and asks for no guard.
pub(super) struct Index<'r, A: Allocator> {
  way: Way<A>,
  values: Vec<Kept<'r, A>, A>,
  /// The smallest values first.
  entries: Vec<Entry<'r>, A>,
}

impl<'r, A: Allocator + Clone> Index<'r, A> {
  pub(super) fn new(
    way: Way<A>,
    rows: impl Iterator<Item = Loose<'r>>,
    alloc: &A,
  ) -> Result<Self, OutOfMemory> {
    let mut me = Self {
      way,
      values: Vec::new_in(alloc.clone()),
      entries: Vec::new_in(alloc.clone()),
    };
    for row in rows {
      match me.way.far.list {
        None => me.put(row)?,
        Some(list) => me.put_each(row, list, alloc)?,
      }
    }
    let Self {
      way,
      values,
      entries,
    } = &mut me;
    let order = |a: &Entry<'_>, b: &Entry<'_>| stand(values, way.far.all.len(), a, b);
    heap(entries, &order);
    sorted(entries, &order);
    Ok(me)
  }

  fn put(&mut self, row: Loose<'r>) -> Result<(), OutOfMemory> {
    let (from, far) = (self.values.len(), &self.way.far);
    for n in 0..far.all.len() {
      let Some(v) = far.value(n, Cell::Row(row)) else {
        self.values.truncate(from);
        return Ok(());
      };
      self.values.give(Kept::Lent(v))?
    }
    self.entries.give(Entry { values: from, row })
  }

  /// The row stands there once for each value that its elements have, though several have the same.
  fn put_each(&mut self, row: Loose<'r>, list: Steps, alloc: &A) -> Result<(), OutOfMemory> {
    let Self {
      way,
      values,
      entries,
    } = self;
    let (first, parts, mut done) = (entries.len(), way.far.all.len(), Ok(()));
    let mut put = |one: Cell<'_>| {
      let from = values.len();
      for n in 0..parts {
        let Some(v) = way.far.value(n, one) else {
          values.truncate(from);
          return Ok(());
        };
        values.give(Kept::Own(Operand::keep(v, alloc)?))?
      }
      entries.give(Entry { values: from, row })
    };
    Cell::Row(row).each(list, &mut |one| {
      done = put(one);
      done.is_err()
    });
    done?;
    let order = |a: &Entry<'_>, b: &Entry<'_>| stand(values, parts, a, b);
    let mine = &mut entries[first..];
    heap(mine, &order);
    sorted(mine, &order);
    let mut kept = 0;
    for i in 0..mine.len() {
      if kept == 0 || order(&mine[kept - 1], &mine[i]).is_ne() {
        mine.swap(kept, i);
        kept += 1
      }
    }
    entries.truncate(first + kept);
    Ok(())
  }
}

/// How the values of two entries stand to each other.
fn stand<A: Allocator>(
  values: &[Kept<'_, A>],
  parts: usize,
  a: &Entry<'_>,
  b: &Entry<'_>,
) -> Ordering {
  let [a, b] = [a, b].map(|entry| values[entry.values..][..parts].iter());
  let mut each = a.zip(b).filter_map(|(a, b)| a.get().partial_cmp(&b.get()));
  each.find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
}

impl<'r, A: Allocator> Index<'r, A> {
  pub(super) const fn link(&self) -> u16 {
    self.way.link()
  }

  /// Whether `f` says so of a row behind that one. A row is there once for each element of this side
  /// that names it.
  pub(super) fn any(&self, here: Cell<'_>, f: &mut dyn FnMut(Loose<'r>) -> bool) -> bool {
    match self.way.near.list {
      None => self.behind(here, f),
      Some(list) => here.each(list, &mut |one| self.behind(one, f)) == Some(true),
    }
  }

  fn behind(&self, one: Cell<'_>, f: &mut dyn FnMut(Loose<'r>) -> bool) -> bool {
    let near = &self.way.near;
    let parts = near.all.len();
    if (0..parts).any(|n| near.value(n, one).is_none()) {
      return false;
    }
    let stand = |entry: &Entry<'r>| {
      let mut each = self.values[entry.values..][..parts].iter().enumerate();
      let differs = each.find_map(|(n, kept)| {
        // a row that breaks its word the second time meets nothing
        let v = near.value(n, one);
        let o = v.and_then(|v| kept.get().partial_cmp(&v));
        Some(o.unwrap_or(Ordering::Less)).filter(|o| o.is_ne())
      });
      differs.unwrap_or(Ordering::Equal)
    };
    let from = self.entries.partition_point(|entry| stand(entry).is_lt());
    let met = self.entries[from..].iter();
    met
      .take_while(|entry| stand(entry).is_eq())
      .any(|entry| f(entry.row))
  }
}
