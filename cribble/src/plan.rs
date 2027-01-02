//! A query that has been checked, as a backend or a matcher reads it.
//!
//! It names no entity's type, so whoever reads it is compiled once. Its layout is not settled yet.
//!
//! It lies in the memory of `A`. Where that has no room for a copy, `clone` ends the process, as it
//! does for a list of std's.
use crate::{
  Entity, Holds, HoldsForm, Limbs, MemberMeta, Meta, Number, Op, OutOfMemory, Quant, Rejection,
  Steps, Take, ValueRef,
  guard::GuardWord,
  operand::Operand,
  path::MAX_ROUTE,
  rejection::{NoGuardRejection, OtherContextRejection},
};
pub use crate::{memory::Room, op::Subject, reach::Reach, request::KeyList};
use core::{
  any::Any,
  fmt,
  ops::{Bound, Range},
};
use cribble_model::NullPlace;
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

pub(crate) use {paged::Sealing, token::Form};

mod check;
mod copy;
mod guards;
mod order;
#[cfg(test)]
pub(crate) mod orders;
mod paged;
mod parts;
#[cfg(test)]
mod tests;
mod token;
mod weigh;
#[cfg(test)]
pub(crate) mod world;
mod write;

/// Whether a type that holds such numbers has this one: by its scale, its sign, its bits and its
/// digits, and in a set of flags by the declared bits. One that does not say what it holds has each.
pub fn is_held(number: &Number<'_>, holds: Holds) -> bool {
  let Some(bits) = holds.bits() else {
    return true;
  };
  let digits = match holds.form() {
    HoldsForm::Decimal(decimal) => decimal.digits(),
    HoldsForm::Flags(flags) if number.limb(0) & !flags.mask() != 0 => return false,
    _ => None,
  };
  number.scale() == holds.scale() && number.is_within(holds.is_signed(), bits, digits)
}

/// One node of a tree that lies flat: each stands before the nodes inside it, and those are as
/// many as it says.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Node {
  /// It holds.
  Always,
  /// It does not hold.
  Never,
  /// All of the nodes inside hold.
  And(Group),
  /// One of the nodes inside holds.
  Or(Group),
  /// A test on one value.
  Test(Test),
  /// A test on several members as one value.
  Keys(Keys),
  /// A condition on the elements of a collection.
  Each(Each),
  /// A condition on the rows of a relation.
  Related(Related),
}

impl Node {
  /// How many nodes after it are inside it.
  pub const fn len(&self) -> u32 {
    match self {
      Self::And(g) | Self::Or(g) => g.len,
      Self::Each(e) => e.len,
      Self::Related(r) => r.len,
      _ => 0,
    }
  }

  /// Whether none is.
  pub const fn is_empty(&self) -> bool {
    self.len() == 0
  }
}

/// Nodes that are joined.
#[derive(Clone, Debug)]
pub struct Group {
  len: u32,
}

/// A test on one value. It holds if the value is there and passes, or, if it is negated, fails.
#[derive(Clone, Debug, View)]
#[view(view = none, get(const))]
pub struct Test {
  /// What it is about.
  subject: Subject,
  /// The test.
  op: Op,
  /// Whether it holds for the values that fail it.
  #[view(get(rename = is_negated))]
  negated: bool,
  /// Whether `A` to `Z` in the value are read as `a` to `z`. The operands are so already.
  #[view(get(rename = is_folded))]
  folded: bool,
  // of a range alone: its ends, by the places of their operands
  #[view(skip(get))]
  ends: (Bound<u32>, Bound<u32>),
  #[view(skip(get))]
  operands: Range<u32>,
}

/// A test of several members that are compared as one value with a set of keys. No member of them
/// is ever null.
#[derive(Clone, Debug, View)]
#[view(view = none)]
pub struct Keys {
  #[view(skip(get))]
  members: Range<u32>,
  /// Whether it holds for the rows whose key is not in the set.
  #[view(get(rename = is_negated, const))]
  negated: bool,
  #[view(skip(get))]
  operands: Range<u32>,
}

/// A condition on the elements of a collection.
#[derive(Clone, Debug, View)]
#[view(view = none, get(const))]
pub struct Each {
  /// The collection.
  at: Steps,
  /// How the condition goes over it.
  by: Quant,
  /// Whether it holds where the collection is there and the condition fails.
  #[view(get(rename = is_negated))]
  negated: bool,
  #[view(skip(get))]
  len: u32,
}

/// A condition on the rows of a relation. The guard of those rows is not among its nodes:
/// [`Guards::of`] has it. In a guard's own tree nobody asks for one: a guard reads rows as they are,
/// whether `Guards::of` has an entry for them or not.
#[derive(Clone, Debug, View)]
#[view(view = none, get(const))]
pub struct Related {
  /// The relation, by its place in [`Plan::links`].
  link: u16,
  /// How the condition goes over its rows.
  by: Quant,
  /// Whether it holds where the condition fails.
  #[view(get(rename = is_negated))]
  negated: bool,
  #[view(skip(get))]
  len: u32,
}

/// A condition: its nodes in reading order, and what they compare with. Its methods take a test of
/// its own, and panic or answer wrongly for another tree's.
#[derive(Clone, View)]
pub struct Tree<A: Allocator = Global> {
  /// The nodes. Every row is the one node [`Always`](Node::Always). None at all: nothing was said,
  /// and nobody may take that for every row.
  nodes: Vec<Node, A>,
  // the members of its tests that compare several as one value
  #[view(skip(get))]
  members: Vec<Steps, A>,
  #[view(skip(get))]
  operands: Vec<Operand<A>, A>,
}

impl<A: Allocator> Tree<A> {
  /// The operands of a test, in order: the values of a list, a mask, a needle, or a pattern.
  pub fn operands(&self, of: &Test) -> impl ExactSizeIterator<Item = ValueRef<'_>> {
    self.some(&of.operands).iter().map(Operand::get)
  }

  /// The two ends of a range.
  pub fn ends(&self, of: &Test) -> (Bound<ValueRef<'_>>, Bound<ValueRef<'_>>) {
    let end = |at: Bound<u32>| at.map(|at| self.operands[at as usize].get());
    (end(of.ends.0), end(of.ends.1))
  }

  /// The keys of a set: of each, a value for each member.
  pub fn keys(
    &self,
    of: &Keys,
  ) -> impl ExactSizeIterator<Item = impl ExactSizeIterator<Item = ValueRef<'_>>> {
    let keys = self
      .some(&of.operands)
      .chunks_exact(of.members.len().max(1));
    keys.map(|key| key.iter().map(Operand::get))
  }

  /// One operand of a test, by its place among them.
  pub(crate) fn operand(&self, of: &Test, i: u32) -> &Operand<A> {
    &self.some(&of.operands)[i as usize]
  }

  /// One key of a set, by its place among them.
  pub(crate) fn key(&self, of: &Keys, i: u32) -> &[Operand<A>] {
    let parts = of.members.len();
    &self.some(&of.operands)[i as usize * parts..][..parts]
  }

  /// The members of such a test.
  pub fn members(&self, of: &Keys) -> &[Steps] {
    &self.members[of.members.start as usize..of.members.end as usize]
  }

  fn some(&self, of: &Range<u32>) -> &[Operand<A>] {
    &self.operands[of.start as usize..of.end as usize]
  }
}

/// It shows no operand: one may be a secret.
impl<A: Allocator> fmt::Debug for Tree<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_list().entries(&self.nodes).finish()
  }
}

/// What a query's guards are made from. `C` is its context.
#[derive(Clone, Copy)]
pub(crate) enum MadeFrom<C> {
  /// Nothing was given yet.
  Unsaid,
  /// The application's own value.
  Context(C),
  /// Its guards are waived, for this reason.
  Waived(&'static str),
}

impl<C: 'static> MadeFrom<C> {
  /// The same without its type, for the functions of the entities that make their guards.
  pub(crate) fn erased(&self) -> MadeFrom<&dyn Any> {
    match self {
      Self::Unsaid => MadeFrom::Unsaid,
      Self::Context(by) => MadeFrom::Context(by),
      Self::Waived(why) => MadeFrom::Waived(why),
    }
  }
}

impl<C: 'static> MadeFrom<C> {
  /// The same for a query about `T`, which a relation of this one leads to. It never says that the
  /// guard of a guarded entity comes later: nobody gives that query one.
  pub(crate) fn handed<T: Entity>(
    &self,
  ) -> Result<MadeFrom<<T::Guarding as GuardWord>::Context>, Rejection> {
    let of = Meta::of::<T>();
    match self {
      Self::Waived(why) => Ok(MadeFrom::Waived(why)),
      _ if !of.is_guarded() => Ok(MadeFrom::Unsaid),
      Self::Unsaid => Err(Rejection::NoGuard(NoGuardRejection::new(of))),
      Self::Context(by) => {
        match (by as &dyn Any).downcast_ref::<<T::Guarding as GuardWord>::Context>() {
          Some(by) => Ok(MadeFrom::Context(by.clone())),
          None => Err(Rejection::OtherContext(OtherContextRejection::new(of))),
        }
      }
    }
  }
}

/// It does not show the context: that may hold a secret.
impl<C> fmt::Debug for MadeFrom<C> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Unsaid => f.write_str("Unsaid"),
      Self::Context(_) => f.write_str("Context(..)"),
      Self::Waived(why) => f.debug_tuple("Waived").field(why).finish(),
    }
  }
}

/// The guards of a query: one entry for each guarded entity whose rows its scope, its filter or its
/// order reads, in no promised order: look for one by its entity. What only a guard reads has none.
#[derive(Clone, Debug, View)]
pub struct Guards<A: Allocator = Global> {
  #[view(skip(get))]
  entries: Vec<Entry<A>, A>,
}

impl Default for Guards {
  fn default() -> Self {
    Self {
      entries: Vec::new(),
    }
  }
}

#[derive(Clone, Debug)]
struct Entry<A: Allocator> {
  of: &'static Meta,
  // the condition, or why it is waived
  guard: Result<Tree<A>, &'static str>,
}

impl<A: Allocator> Entry<A> {
  /// What stands before the rows. A condition without a node was lost, and is an error.
  fn guard(&self) -> Result<Guard<'_, A>, Rejection> {
    match &self.guard {
      Ok(by) if by.nodes.is_empty() => Err(Rejection::NoGuard(NoGuardRejection::new(self.of))),
      Ok(by) => Ok(Guard::By(by)),
      Err(why) => Ok(Guard::Waived(why)),
    }
  }
}

/// What stands before an entity's rows.
#[derive(Debug, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum Guard<'a, A: Allocator = Global> {
  /// The entity has no guard.
  None,
  /// Every row that is looked at meets this.
  By(&'a Tree<A>),
  /// The query waives it, for this reason.
  Waived(&'static str),
}

impl<A: Allocator> Clone for Guard<'_, A> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<A: Allocator> Copy for Guard<'_, A> {}

impl<A: Allocator> Guards<A> {
  /// The guard of an entity. Whoever reads its rows asks here and nowhere else, before any row is
  /// looked at and before any text is written; but for a guard, which reads rows as they are.
  ///
  /// A guarded entity without an entry is an error: its guard was left out. So is one whose guard
  /// says nothing: a guard that lets every row pass says so, by a node.
  pub fn of(&self, entity: &'static Meta) -> Result<Guard<'_, A>, Rejection> {
    if !entity.is_guarded() {
      return Ok(Guard::None);
    }
    match self.entries.iter().find(|e| e.of == entity) {
      Some(entry) => entry.guard(),
      None => Err(Rejection::NoGuard(NoGuardRejection::new(entity))),
    }
  }
}

/// A member of the row, or of a row that references lead to. The guard of a row on the way is not
/// here: [`Guards::of`] has it. A row that its guard hides is as one that is not there, and the member
/// is null.
#[derive(Clone, Copy, Debug, PartialEq, View)]
pub struct Reached {
  /// The references that lead there, one after the other, by their places in [`Plan::links`].
  #[view(get(type = &[u16], fn = Route::as_slice))]
  route: Route,
  /// The member, from the last row on the way.
  #[view(get(const))]
  at: Steps,
  /// Whether it can be null here. Beyond a reference it always can.
  #[view(get(rename = is_nullable, const))]
  nullable: bool,
}

/// At most as many references as a path has steps before a member.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Route {
  len: u8,
  at: [u16; MAX_ROUTE],
}

impl Route {
  #[cfg(test)]
  pub(crate) fn new(of: &[u16]) -> Option<Self> {
    let mut at = [0; MAX_ROUTE];
    at.get_mut(..of.len())?.copy_from_slice(of);
    Some(Self {
      len: of.len() as u8,
      at,
    })
  }

  fn as_slice(&self) -> &[u16] {
    &self.at[..usize::from(self.len)]
  }
}

/// A key of a resolved order.
#[derive(Clone, Copy, Debug, View)]
#[view(get(const))]
pub struct OrderKey {
  /// The member.
  member: Reached,
  /// What the member's type says of it.
  meta: &'static MemberMeta,
  /// Whether the largest value is first.
  #[view(get(rename = is_descending))]
  descending: bool,
  /// Where its nulls go. It means nothing for one that is never null.
  nulls: NullPlace,
}

/// An order that leaves no two rows level: the keys that were asked for, and what the entity's key
/// adds to them.
#[derive(Clone, Debug, View)]
pub struct Order<A: Allocator = Global> {
  /// The keys, the most important first.
  keys: Vec<OrderKey, A>,
}

impl Default for Order {
  fn default() -> Self {
    Self { keys: Vec::new() }
  }
}

/// A row's place in an order: its value for each key, or a null.
#[derive(Clone, View)]
pub struct Position<A: Allocator = Global> {
  #[view(skip(get))]
  values: Vec<Option<Operand<A>>, A>,
}

impl<A: Allocator> Position<A> {
  /// The value of each key.
  pub fn values(&self) -> impl ExactSizeIterator<Item = Option<ValueRef<'_>>> {
    self.values.iter().map(|v| v.as_ref().map(Operand::get))
  }
}

/// It shows no value: a sort key may be a secret.
impl<A: Allocator> fmt::Debug for Position<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "Position({} values)", self.values.len())
  }
}

/// Where a page starts.
#[derive(Clone, Debug, View)]
#[view(get(const))]
pub struct Seek<A: Allocator = Global> {
  /// The row beyond which it starts.
  from: Position<A>,
  /// The same as a condition: its tests are about keys of the order.
  ///
  /// It nests two groups for each key but the last, so whoever reads it goes along it by a loop, and
  /// does not call itself for each group. Every group reaches to the end of the tree.
  tests: Tree<A>,
}

/// A checked query without its entity's type, and without what its guards were made from.
#[derive(Clone, Debug, View)]
#[view(view = none, get(const))]
pub struct Plan<A: Allocator = Global> {
  /// The entity that is asked for.
  meta: &'static Meta,
  /// The relations that any part passes, each once. A relation is named by its place here. One may
  /// stand here that no part passes any more.
  #[view(get(const = false))]
  links: Vec<Reach, A>,
  // how often the work of what comes later counts for each scope to many around it
  #[view(skip(get))]
  factor: u32,
  /// How its page tokens are sealed.
  #[view(get(by = copy, vis = pub(crate)))]
  sealing: Sealing,
  /// The guards.
  guards: Guards<A>,
  #[view(skip(get))]
  scope: Tree<A>,
  #[view(skip(get))]
  filter: Tree<A>,
  #[view(skip(get))]
  keys: Option<KeyList<A>>,
  /// Its order.
  #[view(get(vis = pub(crate), const = false))]
  order: Order<A>,
  #[view(skip(get))]
  seek: Option<Seek<A>>,
  /// How many rows are read, and from which end.
  take: Take<'static>,
  #[view(skip(get))]
  with: Vec<Reached, A>,
}

/// A part of a plan.
#[vitrina::variants(suffix = Part, view(new(const, vis = pub(crate)), get(const)))]
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Part<'a, A: Allocator = Global> {
  /// The guard of an entity whose rows are read.
  Guard {
    /// The entity.
    of: &'static Meta,
    /// What stands before its rows.
    guard: Guard<'a, A>,
  },
  /// What the server's own code asks besides.
  Scope(&'a Tree<A>),
  /// What the client asks.
  Filter(&'a Tree<A>),
  /// The rows that are named.
  Keys(&'a KeyList<A>),
  /// Where the page starts.
  Seek(&'a Seek<A>),
  /// The order.
  Order(&'a Order<A>),
  /// The members that are wanted beyond a reference.
  With(&'a [Reached]),
}

impl<A: Allocator> Plan<A> {
  /// The memory in which it lies.
  #[doc(hidden)]
  pub fn allocator(&self) -> &A {
    self.links.allocator()
  }

  /// Every part, the guards before the rest, and in no promised order among themselves: a guard is
  /// known by its entity. Whoever prints a statement, or makes a key for one, goes through
  /// this list and matches all of it, and so leaves none out.
  ///
  /// It is an error, and no part is given, where a guard, the scope or the filter says nothing, as
  /// for [`Guards::of`].
  pub fn parts(&self) -> Result<impl Iterator<Item = Part<'_, A>>, Rejection> {
    let entries = self.guards.entries.iter();
    entries.clone().try_for_each(|e| e.guard().map(drop))?;
    if self.scope.nodes.is_empty() || self.filter.nodes.is_empty() {
      return Err(Rejection::NoGuard(NoGuardRejection::new(self.meta)));
    }
    let guards = entries.filter_map(|e| {
      // none is left out here: one that is an error has ended it above
      let guard = e.guard().ok()?;
      Some(Part::Guard(GuardPart::new(e.of, guard)))
    });
    let asked = [Part::Scope(&self.scope), Part::Filter(&self.filter)];
    let named = self.keys.as_ref().map(Part::Keys);
    let seek = self.seek.as_ref().map(Part::Seek);
    let rest = [Part::Order(&self.order), Part::With(&self.with)];
    Ok(guards.chain(asked).chain(named).chain(seek).chain(rest))
  }
}
