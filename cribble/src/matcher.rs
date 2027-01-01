//! Whether a row meets a checked query, how two rows stand in its order, and a page of them, told in
//! memory.
//!
//! It reads the plan as a backend does, and has no second form of it. It calls itself for each group,
//! and for each collection and relation, no deeper than the caps let: 32 and 8. A whole composite that
//! is compared adds up to three groups, and a scope to which the server's code added has one more.
use crate::{
  Cell, Loaded, Meta, Number, Op, OutOfMemory, Quant, Rejection, Row, Steps, ValueRef,
  loaded::Loose,
  memory::Room,
  number::Limbs,
  op::Subject,
  plan::{Each, Guard, Keys, Node, Order, Part, Plan, Position, Related, Test, Tree},
  reach::collection,
  rejection::{NeedsRowsRejection, NoGuardRejection, NotYetRejection},
  request::KeyList,
};
use core::{cmp::Ordering, fmt, marker::PhantomData, ops::Bound};
use related::{Index, Way};
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};

mod heap;
mod page;
mod related;
#[cfg(test)]
mod tests;

/// Tells which rows of `E` meet a query, and in which order: it sorts them, and gives a page. It
/// borrows the query, and what it adds lies in the same memory. No row asks for memory.
///
/// A row is read as it lies, so it may be one that is not stored yet, or one that is no longer.
///
/// `'q` is the query, and `'r` the rows of other entities that it reads
/// ([`matcher_with`](crate::Checked::matcher_with)).
///
/// ```
/// # use cribble::{guard::NeedsGuard, Cell, Entity, Filter, Gate, Guarded, Members, Parts, Path, Row};
/// # use cribble::{Scalar, Settings};
/// # struct Issue {
/// #   id: i64,
/// #   tenant: i64,
/// #   archived: bool,
/// # }
/// # impl Issue {
/// #   const ID: Path<Issue, i64> = Path::new(0);
/// #   const TENANT: Path<Issue, i64> = Path::new(1);
/// #   const ARCHIVED: Path<Issue, bool> = Path::new(2);
/// # }
/// # impl Row for Issue {
/// #   type Of = Self;
/// #   fn cell(&self, member: u16) -> Cell<'_> {
/// #     match member {
/// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
/// #       1 => Cell::Value(<i64 as Scalar>::lower(&self.tenant).into()),
/// #       2 => Cell::Value(<bool as Scalar>::lower(&self.archived).into()),
/// #       _ => Cell::Null,
/// #     }
/// #   }
/// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
/// #     None
/// #   }
/// # }
/// # impl Members for Issue {
/// #   type Guarding = NeedsGuard<Viewer>;
/// #   const PARTS: Parts = Parts::new(
/// #     "Issue",
/// #     &[Issue::ID.named("id"), Issue::TENANT.named("tenant"), Issue::ARCHIVED.named("archived")],
/// #     &[],
/// #   );
/// # }
/// # impl Entity for Issue {
/// #   type Key = i64;
/// #   type KeyPaths = (Path<Issue, i64>,);
/// #   const KEY: Self::KeyPaths = (Issue::ID,);
/// # }
/// # #[derive(Clone)]
/// # struct Viewer {
/// #   tenant: i64,
/// # }
/// # impl Guarded for Issue {
/// #   type By = Viewer;
/// #   fn guard(by: &Viewer) -> Filter<Self> {
/// #     Issue::TENANT.eq(by.tenant)
/// #   }
/// # }
/// # fn main() -> Result<(), cribble::Rejection> {
/// # let settings = Settings::new();
/// # let gate = Gate::untrusted(&settings);
/// let query = gate.check(Issue::ARCHIVED.eq(false))?.guard(&Viewer { tenant: 7 })?;
/// let of = query.matcher()?;
/// let rows = [(1, 7, false), (2, 7, true), (3, 8, false)];
/// let rows = rows.map(|(id, tenant, archived)| Issue { id, tenant, archived });
/// // the second is archived, and the guard keeps the third from this viewer
/// assert!(rows.iter().filter(|row| of.matches(*row)).map(|row| row.id).eq([1]));
///
/// let page = of.page(&gate, &rows)?;
/// assert_eq!(page.items()[0].id, 1);
/// // the last one, and with its token a client goes on from there
/// assert!(page.after().is_no() && page.end().is_some());
/// # Ok(())
/// # }
/// ```
pub struct Matcher<'q, 'r, E, A: Allocator = Global> {
  /// The entity's own guard, over rows as they are. No tree: the entity has none, or the query waives
  /// it.
  guard: Trees<'q, 'r, A>,
  /// The scope, and then the filter, over the rows that may be seen.
  asked: Trees<'q, 'r, A>,
  keys: Option<Named<'q, A>>,
  plan: &'q Plan<A>,
  order: &'q Order<A>,
  /// The place beyond which the rows lie, if a token names one.
  from: Option<&'q Position<A>>,
  /// Whether it is the last rows that are asked for.
  last: bool,
  /// How many rows a page has.
  size: usize,
  of: PhantomData<fn() -> E>,
}

impl<E, A: Allocator> fmt::Debug for Matcher<'_, '_, E, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Matcher")
      .field("guard", &self.guard)
      .field("asked", &self.asked)
      .field("keys", &self.keys.as_ref().map(|by| by.keys))
      .finish()
  }
}

/// An entity whose rows are read, and what stands before them.
struct Door<'q, A: Allocator> {
  of: &'static Meta,
  /// With how many guards stand before it: they are made into trees in the order of their doors.
  guard: Option<(usize, &'q Tree<A>)>,
}

impl<'q, 'r, E, A: Allocator + Clone> Matcher<'q, 'r, E, A> {
  /// The order of these steps is why no hidden row gets to where the question looks: each guard is
  /// asked for before a row is read, then runs over rows as they are, and only what it lets pass is
  /// put where the scope and the filter find it.
  pub(crate) fn new<B: Allocator>(
    plan: &'q Plan<A>,
    loaded: &Loaded<'r, B>,
  ) -> Result<Self, Rejection> {
    let alloc = plan.alloc();
    let (mut trees, mut keys, mut from) = (Vec::new_in(alloc.clone()), None, None);
    for part in plan.parts()? {
      match part {
        // each is asked for by the entity that it stands before
        Part::Guard(_) => {}
        Part::Scope(tree) | Part::Filter(tree) => trees.give(tree)?,
        Part::Keys(named) => keys = Some(named),
        Part::Seek(seek) => from = Some(seek.from()),
        Part::Order(_) => {}
        // it does not say which rows are in the answer
        Part::With(_) => {}
      }
    }
    let order = plan.order();
    let doors = doors(plan, &trees)?;
    loaded.whole()?;
    let guards = || doors.iter().filter_map(|door| Some(door.guard?.1));
    let raw = ways(plan, loaded, guards().flat_map(Tree::passed))?;
    let shown = ways(plan, loaded, trees.iter().flat_map(|tree| tree.passed()))?;
    for link in order.passed() {
      rows(plan, loaded, link).map(drop)?
    }
    if order.passed().next().is_some() {
      return Err(Rejection::NotYet(NotYetRejection::new(
        "an order through a relation in memory",
      )));
    }

    // rows as they are, for the guards alone: none of them is asked inside another
    let mut guard = Trees::new_in(alloc.clone());
    for way in raw {
      let rows = rows(plan, loaded, way.link())?;
      guard.indexes.give(Index::new(way, rows, &alloc)?)?
    }
    for tree in guards() {
      guard.give(plan, tree)?
    }

    let mut seen: Vec<(&'static Meta, Vec<Loose<'r>, A>), A> = Vec::new_in(alloc.clone());
    let mut asked = Trees::new_in(alloc.clone());
    for way in shown {
      let of = plan.links()[usize::from(way.link())].far();
      if !seen.iter().any(|(one, _)| *one == of) {
        let Some(door) = doors.iter().find(|door| door.of == of) else {
          return Err(Rejection::NoGuard(NoGuardRejection::new(of)));
        };
        let mut pass = Vec::new_in(alloc.clone());
        for row in rows(plan, loaded, way.link())? {
          let passes = |(place, _)| guard.holds(place, Cell::Row(row));
          if door.guard.is_none_or(passes) {
            pass.give(row)?
          }
        }
        seen.give((of, pass))?
      }
      let rows = seen.iter().filter(|(one, _)| *one == of);
      let rows = rows.flat_map(|(_, rows)| rows.iter().copied());
      asked.indexes.give(Index::new(way, rows, &alloc)?)?
    }
    for tree in trees {
      asked.give(plan, tree)?
    }

    // the entity itself is the first door. The guards of the others have done their work, and what only
    // they read goes with them; what its own reads was made first, and keeps its place
    let own = doors[0].guard.map(|(_, tree)| tree);
    guard.trees.truncate(usize::from(own.is_some()));
    let reads = |link: u16| own.is_some_and(|tree| tree.passed().any(|one| one == link));
    guard.indexes.retain(|index| reads(index.link()));
    let keys = keys.map(|keys| Named::new(plan, keys)).transpose()?;
    Ok(Self {
      guard,
      asked,
      keys,
      plan,
      order,
      from,
      last: plan.take().is_last(),
      size: plan.take().size().unwrap_or(0) as usize,
      of: PhantomData,
    })
  }

  /// Whether that row is in the answer, were there no end to the page. It lies beyond the token of the
  /// request then, if that has one.
  pub fn matches(&self, row: &impl Row<Of = E>) -> bool {
    self.tells(row)
  }

  pub(crate) fn tells(&self, row: &dyn Row) -> bool {
    let cell = Cell::Row(row);
    self.guard.all(cell)
      && self.keys.as_ref().is_none_or(|by| by.has(cell))
      && self.asked.all(cell)
      && self.is_beyond(row)
  }
}

/// The entity that is asked for, and then each to which the scope, the filter or the order leads: a
/// guarded one without its guard is refused, whether its rows are at hand or not.
fn doors<'q, A: Allocator + Clone>(
  plan: &'q Plan<A>,
  asked: &[&'q Tree<A>],
) -> Result<Vec<Door<'q, A>, A>, Rejection> {
  let (mut doors, mut guards): (Vec<Door<'q, A>, A>, _) = (Vec::new_in(plan.alloc()), 0);
  let asked = asked.iter().flat_map(|tree| tree.passed());
  let links = asked.chain(plan.order().passed());
  let far = links.map(|link| plan.links()[usize::from(link)].far());
  for of in core::iter::once(plan.meta()).chain(far) {
    if doors.iter().any(|door| door.of == of) {
      continue;
    }
    let guard = match plan.guards().of(of)? {
      Guard::By(tree) => {
        guards += 1;
        Some((guards - 1, tree))
      }
      Guard::None | Guard::Waived(_) => None,
    };
    doors.give(Door { of, guard })?
  }
  Ok(doors)
}

/// The rows to which that relation leads, if they were given.
fn rows<'a, 'r, A: Allocator, B: Allocator>(
  plan: &Plan<A>,
  loaded: &'a Loaded<'r, B>,
  link: u16,
) -> Result<impl Iterator<Item = Loose<'r>> + use<'a, 'r, A, B>, Rejection> {
  let reach = &plan.links()[usize::from(link)];
  let rows = loaded.of(reach.far());
  rows.ok_or_else(|| Rejection::NeedsRows(NeedsRowsRejection::new(reach.path())))
}

/// What each of these relations compares, each relation once. It is refused where its rows are not at
/// hand.
fn ways<A: Allocator + Clone, B: Allocator>(
  plan: &Plan<A>,
  loaded: &Loaded<'_, B>,
  links: impl Iterator<Item = u16>,
) -> Result<Vec<Way<A>, A>, Rejection> {
  let alloc = plan.alloc();
  let mut ways: Vec<Way<A>, A> = Vec::new_in(alloc.clone());
  for link in links {
    if ways.iter().any(|way| way.link() == link) {
      continue;
    }
    rows(plan, loaded, link).map(drop)?;
    ways.give(Way::new(link, &plan.links()[usize::from(link)], &alloc)?)?
  }
  Ok(ways)
}

/// Trees, and the rows that they find behind relations. A tree reads those of its own set and never of
/// another: there is one of rows as they are, for guards, and one of rows that may be seen.
struct Trees<'q, 'r, A: Allocator> {
  indexes: Vec<Index<'r, A>, A>,
  trees: Vec<Lookup<'q, A>, A>,
}

impl<A: Allocator> fmt::Debug for Trees<'_, '_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.trees.fmt(f)
  }
}

impl<'q, A: Allocator + Clone> Trees<'q, '_, A> {
  fn new_in(alloc: A) -> Self {
    Self {
      indexes: Vec::new_in(alloc.clone()),
      trees: Vec::new_in(alloc),
    }
  }

  /// It is refused where a relation that it passes has no index here.
  fn give(&mut self, plan: &'q Plan<A>, tree: &'q Tree<A>) -> Result<(), Rejection> {
    let tree = Lookup::new(plan, tree, &self.indexes)?;
    Ok(self.trees.give(tree)?)
  }
}

impl<A: Allocator> Trees<'_, '_, A> {
  fn all(&self, row: Cell<'_>) -> bool {
    (0..self.trees.len()).all(|n| self.holds(n, row))
  }

  fn holds(&self, n: usize, row: Cell<'_>) -> bool {
    let (lookup, indexes) = (&self.trees[n], &self.indexes[..]);
    Reading { lookup, indexes }.holds(0, row)
  }
}

/// A tree, and what its tests look up.
struct Lookup<'q, A: Allocator> {
  tree: &'q Tree<A>,
  /// Of each node, where its part of `all` begins; of a relation, the place of its index.
  from: Vec<u32, A>,
  /// Of a list its operands or keys, by their places, the smallest first. Of a needle, for each of
  /// its bytes how many before it are its own beginning.
  all: Vec<u32, A>,
}

impl<A: Allocator> fmt::Debug for Lookup<'_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.tree.fmt(f)
  }
}

impl<'q, A: Allocator + Clone> Lookup<'q, A> {
  fn new(
    plan: &'q Plan<A>,
    tree: &'q Tree<A>,
    indexes: &[Index<'_, A>],
  ) -> Result<Self, Rejection> {
    let alloc = plan.alloc();
    let (mut from, mut all) = (Vec::new_in(alloc.clone()), Vec::new_in(alloc));
    if tree.nodes().is_empty() {
      // no node is never every row
      return Err(Rejection::NoGuard(NoGuardRejection::new(plan.meta())));
    }
    from.room(tree.nodes().len())?;
    for (at, node) in tree.nodes().iter().enumerate() {
      from.push(all.len() as u32);
      match node {
        Node::Always | Node::Never | Node::And(_) | Node::Or(_) | Node::Each(_) => {}
        Node::Related(related) => {
          let place = indexes
            .iter()
            .position(|index| index.link() == related.link());
          let Some(place) = place else {
            let field = plan.links()[usize::from(related.link())].path();
            return Err(Rejection::NeedsRows(NeedsRowsRejection::new(field)));
          };
          from[at] = place as u32
        }
        Node::Keys(of) => sort(&mut all, tree.keys(of).len(), |a, b| {
          tree.key(of, a).cmp(tree.key(of, b))
        })?,
        // only a seek has one, and that is not read here: a row is held against its place
        Node::Test(of) if matches!(of.subject(), Subject::Key(_)) => {
          return Err(Rejection::NotYet(NotYetRejection::new(
            "a condition on a sort key",
          )));
        }
        Node::Test(of) => match of.op() {
          Op::In => sort(&mut all, tree.operands(of).len(), |a, b| {
            tree.operand(of, a).cmp(tree.operand(of, b))
          })?,
          Op::Infix => {
            if let ValueRef::Text(needle) = tree.operand(of, 0).get() {
              repeats(&mut all, needle.as_bytes())?
            }
          }
          Op::Null | Op::Range | Op::Suffix | Op::HasAll | Op::HasAny => {}
          Op::Matches => {
            return Err(Rejection::NotYet(NotYetRejection::new(
              "a regular expression",
            )));
          }
        },
      }
    }
    Ok(Self { tree, from, all })
  }
}

/// A tree while it is held against a row, with the set that it was made for.
struct Reading<'a, 'q, 'r, A: Allocator> {
  lookup: &'a Lookup<'q, A>,
  indexes: &'a [Index<'r, A>],
}

impl<A: Allocator> Reading<'_, '_, '_, A> {
  /// Whether the node at that place holds, of a row, of an element, or of how many there are.
  fn holds(&self, at: usize, here: Cell<'_>) -> bool {
    match &self.lookup.tree.nodes()[at] {
      Node::Always => true,
      Node::Never => false,
      Node::And(_) => self.inside(at).all(|at| self.holds(at, here)),
      Node::Or(_) => self.inside(at).any(|at| self.holds(at, here)),
      Node::Test(test) => self.test(at, test, here),
      Node::Keys(keys) => self.key(at, keys, here),
      Node::Each(each) => self.each(at, each, here),
      Node::Related(related) => self.related(at, related, here),
    }
  }

  /// The nodes right inside that one.
  fn inside(&self, at: usize) -> impl Iterator<Item = usize> {
    let nodes = self.lookup.tree.nodes();
    let end = at + 1 + nodes[at].len() as usize;
    let within = move |at: usize| (at < end).then_some(at);
    let next = move |at: &usize| within(at + 1 + nodes[*at].len() as usize);
    core::iter::successors(within(at + 1), next)
  }

  /// Where the collection is null, neither the condition nor its `not` holds.
  fn each(&self, at: usize, each: &Each, here: Cell<'_>) -> bool {
    let mut n = 0;
    let holds = match each.by() {
      Quant::Any => here.each(each.at(), &mut |one| self.holds(at + 1, one)),
      Quant::All => {
        let fails = here.each(each.at(), &mut |one| !self.holds(at + 1, one));
        fails.map(|fails| !fails)
      }
      Quant::Count => {
        let all = here.each(each.at(), &mut |_| {
          n += 1;
          false
        });
        all.map(|_| self.holds(at + 1, Cell::Value(Number::int(n).into())))
      }
      // these are asked of a relation alone
      Quant::Is | Quant::Found => None,
    };
    holds.is_some_and(|holds| holds != each.is_negated())
  }

  /// A row that is missing, one that may not be seen and a null reference are one: nothing is there.
  fn related(&self, at: usize, related: &Related, here: Cell<'_>) -> bool {
    let index = &self.indexes[self.lookup.from[at] as usize];
    let mut n = 0;
    let holds = match related.by() {
      Quant::Is | Quant::Any => index.any(here, &mut |row| self.holds(at + 1, Cell::Row(row))),
      Quant::All => !index.any(here, &mut |row| !self.holds(at + 1, Cell::Row(row))),
      Quant::Found => index.any(here, &mut |_| true),
      Quant::Count => {
        index.any(here, &mut |_| {
          n += 1;
          false
        });
        self.holds(at + 1, Cell::Value(Number::int(n).into()))
      }
    };
    holds != related.is_negated()
  }

  /// A null, and a value of another kind than the operand's, meet neither a test nor its `not`.
  fn test(&self, at: usize, test: &Test, here: Cell<'_>) -> bool {
    let cell = match test.subject() {
      Subject::Member(way) => here.at(way),
      Subject::Count => here,
      // a key of an order: no matcher has such a test
      Subject::Key(_) => return false,
    };
    let v = match (test.op(), cell) {
      (Op::Null, cell) => return matches!(cell, Cell::Null) != test.is_negated(),
      (_, Cell::Value(v)) => v,
      _ => return false,
    };
    let (tree, folded) = (self.lookup.tree, test.is_folded());
    let one = || tree.operand(test, 0).get();
    let passes = match test.op() {
      Op::In => compare(v, one(), folded).map(|_| {
        let places = &self.lookup.all[self.lookup.from[at] as usize..][..tree.operands(test).len()];
        let found = places.binary_search_by(|i| {
          let one = tree.operand(test, *i).get();
          // the order is that of the operands, and this asks how one stands to the value
          compare(v, one, folded).map_or(Ordering::Less, Ordering::reverse)
        });
        found.is_ok()
      }),
      Op::Range => {
        let (low, high) = tree.ends(test);
        let within = |end, out: Ordering| match end {
          Bound::Unbounded => Some(true),
          Bound::Included(end) => compare(v, end, folded).map(|o| o != out),
          Bound::Excluded(end) => compare(v, end, folded).map(|o| o == out.reverse()),
        };
        let (low, high) = (within(low, Ordering::Less), within(high, Ordering::Greater));
        low.zip(high).map(|(low, high)| low && high)
      }
      Op::Infix => texts(v, one()).map(|(v, needle)| {
        let repeats = &self.lookup.all[self.lookup.from[at] as usize..][..needle.len()];
        has(v, needle, repeats, folded)
      }),
      Op::Suffix => texts(v, one()).map(|(v, needle)| {
        let from = v.len().checked_sub(needle.len());
        from.is_some_and(|from| read(&v[from..], folded).eq(needle.iter().copied()))
      }),
      Op::HasAll => limbs(v, one()).map(|mut both| both.all(|(v, mask)| v & mask == mask)),
      Op::HasAny => limbs(v, one()).map(|mut both| both.any(|(v, mask)| v & mask != 0)),
      Op::Null | Op::Matches => None,
    };
    passes.is_some_and(|passes| passes != test.is_negated())
  }

  /// Several members as one value. Where one of them is null, neither it nor its `not` holds.
  fn key(&self, at: usize, keys: &Keys, here: Cell<'_>) -> bool {
    let places =
      &self.lookup.all[self.lookup.from[at] as usize..][..self.lookup.tree.keys(keys).len()];
    let members = self.lookup.tree.members(keys);
    find(
      places,
      |i| self.lookup.tree.key(keys, i),
      |part| here.at(members[part]),
    )
    .is_some_and(|found| found != keys.is_negated())
  }
}

/// The rows that are named.
struct Named<'q, A: Allocator> {
  keys: &'q KeyList<A>,
  /// The collection whose elements have the members, if one has. All parts of a key are met by one
  /// element.
  list: Option<Steps>,
  /// The keys by their places, the smallest first.
  all: Vec<u32, A>,
}

impl<'q, A: Allocator + Clone> Named<'q, A> {
  fn new(plan: &'q Plan<A>, keys: &'q KeyList<A>) -> Result<Self, OutOfMemory> {
    let mut all = Vec::new_in(plan.alloc());
    sort(&mut all, keys.len(), |a, b| keys.key(a).cmp(keys.key(b)))?;
    let first = keys.members().first();
    let list = first.and_then(|at| collection(plan.meta(), *at));
    Ok(Self {
      keys,
      list: list.map(|(list, _)| list),
      all,
    })
  }
}

impl<A: Allocator> Named<'_, A> {
  fn has(&self, row: Cell<'_>) -> bool {
    let has = |here: Cell<'_>, from: usize| {
      let cell = |part: usize| here.at(self.keys.members()[part].skip(from));
      find(&self.all, |i| self.keys.key(i), cell) == Some(true)
    };
    match self.list {
      None => has(row, 0),
      Some(list) => row.each(list, &mut |one| has(one, list.len())) == Some(true),
    }
  }
}

/// Whether one of the keys is what stands there: `key` has a key by its place, and `cell` a part of
/// the row's. `None`: a part is null, or of another kind than the keys'.
fn find<'a, 'c, A: Allocator + 'a>(
  places: &[u32],
  key: impl Fn(u32) -> &'a [crate::operand::Operand<A>],
  cell: impl Fn(usize) -> Cell<'c>,
) -> Option<bool> {
  let Some(first) = places.first() else {
    return Some(false);
  };
  let part = |n: usize, by: ValueRef<'_>| match cell(n) {
    Cell::Value(v) => v.partial_cmp(&by),
    _ => None,
  };
  for (n, by) in key(*first).iter().enumerate() {
    part(n, by.get())?;
  }
  let found = places.binary_search_by(|i| {
    let mut parts = key(*i).iter().enumerate();
    let differs = parts.find_map(|(n, by)| part(n, by.get()).filter(|o| o.is_ne()));
    differs.map_or(Ordering::Equal, Ordering::reverse)
  });
  Some(found.is_ok())
}

/// Adds the places of so many things, the smallest thing first.
fn sort<A: Allocator>(
  all: &mut Vec<u32, A>,
  n: usize,
  by: impl Fn(u32, u32) -> Ordering,
) -> Result<(), OutOfMemory> {
  let from = all.len();
  all.room(n)?;
  all.extend(0..n as u32);
  all[from..].sort_unstable_by(|a, b| by(*a, *b));
  Ok(())
}

/// Adds for each byte of a needle how long a beginning of it ends there, itself left out: where a
/// text stops to match, that much of it matches still, and no byte is read twice.
fn repeats<A: Allocator>(all: &mut Vec<u32, A>, needle: &[u8]) -> Result<(), OutOfMemory> {
  let from = all.len();
  all.room(needle.len())?;
  for i in 0..needle.len() {
    let n = match i {
      0 => 0,
      _ => next(needle, &all[from..], all[from + i - 1] as usize, needle[i]),
    };
    all.push(n as u32)
  }
  Ok(())
}

/// How much of the needle matches after one byte more, where `n` of it matched before.
fn next(needle: &[u8], repeats: &[u32], mut n: usize, byte: u8) -> usize {
  while needle[n] != byte {
    if n == 0 {
      return 0;
    }
    n = repeats[n - 1] as usize
  }
  n + 1
}

fn has(v: &[u8], needle: &[u8], repeats: &[u32], folded: bool) -> bool {
  let mut n = 0;
  needle.is_empty()
    || read(v, folded).any(|byte| {
      n = next(needle, repeats, n, byte);
      n == needle.len()
    })
}

/// Bytes of a text, `A` to `Z` as `a` to `z` if it is folded.
fn read(v: &[u8], folded: bool) -> impl Iterator<Item = u8> {
  v.iter()
    .map(move |b| if folded { b.to_ascii_lowercase() } else { *b })
}

/// How a value stands to an operand. `None`: they are of two kinds.
fn compare(v: ValueRef<'_>, by: ValueRef<'_>, folded: bool) -> Option<Ordering> {
  match texts(v, by) {
    Some((v, by)) if folded => Some(read(v, true).cmp(by.iter().copied())),
    _ => v.partial_cmp(&by),
  }
}

fn texts<'a>(v: ValueRef<'a>, by: ValueRef<'a>) -> Option<(&'a [u8], &'a [u8])> {
  match (v, by) {
    (ValueRef::Text(v), ValueRef::Text(by)) => Some((v.as_bytes(), by.as_bytes())),
    _ => None,
  }
}

/// The limbs of two whole numbers side by side, and above them their signs: a number need not have a
/// limb for its sign. `None`: one of them is no number, or has a scale.
fn limbs<'a>(v: ValueRef<'a>, by: ValueRef<'a>) -> Option<impl Iterator<Item = (u64, u64)>> {
  match (v, by) {
    (ValueRef::Number(v), ValueRef::Number(by)) if v.scale() == 0 && by.scale() == 0 => {
      let n = v.limbs().max(by.limbs());
      Some((0..=n).map(move |i| (v.limb(i), by.limb(i))))
    }
    _ => None,
  }
}
