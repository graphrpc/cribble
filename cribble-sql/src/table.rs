use crate::{
  Elements, Index, Name, Storage, TableName,
  elements::RawElements,
  index::RawIndex,
  sealed::Sealed,
  words::{Said, Words, behind},
};
use core::{fmt, marker::PhantomData};
use cribble::{Entity, Link, List, Meta, Path, Scalar, Shape, Steps, path::Stored, plan::Room};
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

/// Which table, or which view, an entity lies in, and how.
///
/// What it does not say is cribble's default: each member has a column with the member's own name, and
/// the form of [`Storage`] that its type has by itself. Under a composite both names stand, with `_`
/// between them: `home_city`.
///
/// Two things have no default, and the set does not build until they are said: the unit of an
/// instant, and how a null is told that no column shows, that of an `Option<Vec<_>>` for one.
///
/// ```
/// use cribble::Entity;
/// use cribble_sql::{Name, Sqlite, Storage, Table, Tables};
///
/// #[derive(Entity)]
/// #[cribble(unguarded)]
/// struct Project {
///   #[cribble(key)]
///   id: u64,
///   name: String,
///   size: u128,
/// }
///
/// const PROJECTS: Name<Project> = Name::new("project");
///
/// let table = Table::new(PROJECTS)
///   .column(Project::NAME, "title")
///   .stored(Project::SIZE, Storage::TextNumber);
/// let tables = Tables::builder(Sqlite).with(table).build()?;
/// # let _ = tables;
/// # Ok::<(), cribble_sql::Faults>(())
/// ```
pub struct Table<E, A: Allocator = Global> {
  raw: RawTable<A>,
  of: PhantomData<fn() -> E>,
}

/// The same without its entity.
#[derive(Debug, View)]
#[view(view = none, get(const, vis = pub(crate)))]
pub(crate) struct RawTable<A: Allocator> {
  /// Its name.
  name: TableName,
  /// The entity.
  of: &'static Meta,
  #[view(get(rename = is_view))]
  view: bool,
  /// Whether it is too large to be read whole.
  #[view(get(rename = is_large))]
  large: bool,
  /// The mapping of which it takes over what it does not say.
  like: Option<TableName>,
  /// Whether it is said to be like two.
  #[view(get(rename = is_like_two))]
  like_two: bool,
  /// What is said of its members and relations.
  #[view(get(by = ref))]
  words: Words<A>,
  #[view(skip(get))]
  elements: Vec<(Steps, RawElements<A>), A>,
  #[view(skip(get))]
  indexes: Vec<RawIndex, A>,
  #[view(skip(get))]
  lost: bool,
}

impl<A: Allocator> RawTable<A> {
  /// Each collection of which it says something.
  pub(crate) fn elements(&self) -> &[(Steps, RawElements<A>)] {
    &self.elements
  }

  /// What it says of that collection.
  pub(crate) fn elements_of(&self, list: Steps) -> Option<&RawElements<A>> {
    let found = self.elements.iter().find(|(at, _)| *at == list);
    found.map(|(_, elements)| elements)
  }

  /// Whether the elements of a collection lack that, or what it is in. It is told by what is said of
  /// them, while the word about a relation that they have stands with those about the rows.
  pub(crate) fn elements_lack(&self, at: Steps) -> bool {
    let lack = |(list, elements): &(Steps, RawElements<A>)| {
      behind(*list, at).is_some_and(|at| elements.words().lack(at))
    };
    self.elements.iter().any(lack)
  }

  pub(crate) fn indexes(&self) -> &[RawIndex] {
    &self.indexes
  }

  /// Whether there was no memory for a part of it.
  pub(crate) fn is_lost(&self) -> bool {
    let mut elements = self.elements.iter();
    self.lost || self.words.is_lost() || elements.any(|(_, elements)| elements.is_lost())
  }

  /// From here on its words are found.
  pub(crate) fn sort(&mut self) {
    self.words.sort();
    self
      .elements
      .iter_mut()
      .for_each(|(_, elements)| elements.sort())
  }
}

/// What a table may lack: a member of `E`, or a relation. cribble implements it for their constants.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no part of `{E}`",
  note = "a table lacks a member or a relation of its own entity: `lacks(Issue::TAGS)`, `lacks(Issue::PROJECT)`"
)]
pub trait Part<E>: Sealed {
  #[doc(hidden)]
  fn at(&self) -> Steps;
}

impl<E, T, N: Stored> Sealed for Path<E, T, N> {}

impl<E, T, N: Stored> Part<E> for Path<E, T, N> {
  fn at(&self) -> Steps {
    self.steps()
  }
}

impl<E, T, M> Sealed for Link<E, T, M> {}

impl<E, T, M> Part<E> for Link<E, T, M> {
  fn at(&self) -> Steps {
    self.steps()
  }
}

impl<E: Entity> Table<E> {
  /// The table of that name.
  pub fn new(name: Name<E>) -> Self {
    Self::new_in(name, Global)
  }

  /// The view of that name. It is read as a table is. It has the same defaults, but nothing is
  /// wanted of it beyond its columns: no key, no check and no index. Nor does it want anything of
  /// another table: if the elements of its collections are the rows of an entity, no `unique` is
  /// wanted there that keeps two of them from one place.
  pub fn view(name: Name<E>) -> Self {
    Self::view_in(name, Global)
  }
}

impl<E: Entity, A: Allocator + Clone> Table<E, A> {
  /// [`Table::new`], kept in the memory of `alloc`.
  pub fn new_in(name: Name<E>, alloc: A) -> Self {
    Self::over(name, false, alloc)
  }

  /// [`Table::view`], kept in the memory of `alloc`.
  pub fn view_in(name: Name<E>, alloc: A) -> Self {
    Self::over(name, true, alloc)
  }

  fn over(name: Name<E>, view: bool, alloc: A) -> Self {
    let raw = RawTable {
      name: name.raw(),
      of: Meta::of::<E>(),
      view,
      large: false,
      like: None,
      like_two: false,
      words: Words::new_in(alloc.clone()),
      elements: Vec::new_in(alloc.clone()),
      indexes: Vec::new_in(alloc),
      lost: false,
    };
    Self {
      raw,
      of: PhantomData,
    }
  }

  fn say(mut self, at: Steps, said: Said) -> Self {
    self.raw.words.say(at, said);
    self
  }

  /// The name of a member's column.
  #[must_use]
  pub fn column<K: Scalar, N: Stored>(self, member: Path<E, K, N>, name: &'static str) -> Self {
    self.say(member.steps(), Said::Column(name))
  }

  /// The form of a member's column, where it is not the one that its type has by itself.
  #[must_use]
  pub fn stored<K: Scalar, N: Stored>(self, member: Path<E, K, N>, form: Storage) -> Self {
    self.say(member.steps(), Said::Stored(form))
  }

  /// A composite or a collection has a column that says whether it is there: 0 or 1. Where what is
  /// around it is not there, the column is null.
  ///
  /// It is for a null that no other column shows: that of an `Option<Vec<_>>`, or of a composite whose
  /// members can all be null. A `derived` member shows none, since the database may fill its column
  /// also where the composite is not there.
  ///
  /// A row that says 0 and has a value there all the same, other than a derived member's, is an error
  /// when it is read.
  #[must_use]
  pub fn presence<T, N: Stored>(self, member: Path<E, T, N>, column: &'static str) -> Self {
    self.say(member.steps(), Said::Presence(column))
  }

  /// A composite or a collection is null where nothing is in it, whatever its derived members hold.
  /// One that is there and empty comes back as a null then. A composite of which this table has
  /// nothing but derived members needs [`presence`](Self::presence).
  #[must_use]
  pub fn null_when_empty<T, N: Stored>(self, member: Path<E, T, N>) -> Self {
    self.say(member.steps(), Said::NullWhenEmpty)
  }

  /// This table does not have a member, or the rows of a relation. A query that asks for it here is
  /// refused, by its name.
  ///
  /// A `unique` over such a member goes with it: the database no longer keeps two rows of this table
  /// from having the same values there. A relation that compares it goes by a word of its own alone:
  /// `lacks(Issue::PROJECT)`.
  #[must_use]
  pub fn lacks(self, what: impl Part<E>) -> Self {
    self.say(what.at(), Said::Lacks)
  }

  /// What is not said here of columns, forms, nulls and collections is as that mapping has it: a view
  /// is like its table. A table that is `like` another in the same part shares the tables of its
  /// collections with it, until `elements(..)` names its own; in another part it has them there.
  ///
  /// It lacks what that one lacks, until this one names the member or the relation in a word of its
  /// own, an index too. Checks, indexes, `large`, and what is said of a relation are each mapping's
  /// own.
  #[must_use]
  pub fn like(mut self, other: Name<E>) -> Self {
    let other = Some(other.raw());
    self.raw.like_two |= self.raw.like.is_some() && self.raw.like != other;
    self.raw.like = other;
    self
  }

  /// No check that names the form is wanted for this column. By default one is, for every form whose
  /// cells do not say what they mean: `CONSTRAINT "cribble seen unix-ms" CHECK (..)`.
  #[must_use]
  pub fn unchecked<K: Scalar, N: Stored>(self, member: Path<E, K, N>) -> Self {
    self.say(member.steps(), Said::Unchecked)
  }

  /// A check of the values is wanted for this column as well: the numbers or the names of an enum, the
  /// range of an integer, the `max` of a text. By default none is, since each widening of the type
  /// would be a migration.
  #[must_use]
  pub fn values_checked<K: Scalar, N: Stored>(self, member: Path<E, K, N>) -> Self {
    self.say(member.steps(), Said::ValuesChecked)
  }

  /// The table of a collection's elements, where it is not as [`Elements`] says it is by default.
  #[must_use]
  pub fn elements<S: Shape, O, N: Stored>(
    mut self,
    list: Path<E, List<S, O>, N>,
    table: Elements<S::About, A>,
  ) -> Self {
    let elements = (list.steps(), table.into_raw());
    self.raw.lost |= self.raw.elements.give(elements).is_err();
    self
  }

  /// Which table a relation's other end is read from. It has to be said where several hold that
  /// entity.
  #[must_use]
  pub fn reads<T: Entity, M>(self, link: Link<E, T, M>, from: Name<T>) -> Self {
    self.say(link.steps(), Said::Reads(from.raw()))
  }

  /// A `FOREIGN KEY` is wanted for this reference. By default none is.
  #[must_use]
  pub fn enforced<T: Entity, M>(self, link: Link<E, T, M>) -> Self {
    self.say(link.steps(), Said::Enforced)
  }

  /// No index is wanted for this relation. By default one is, unless the rows that are looked up lie
  /// in a view: there this word is an error.
  #[must_use]
  pub fn unindexed<T: Entity, M>(self, link: Link<E, T, M>) -> Self {
    self.say(link.steps(), Said::Unindexed)
  }

  /// An index of this table is wanted, unless the key, a `unique` or another index does all that it
  /// would. Of a view it is a promise: the table beneath has one that serves.
  #[must_use]
  pub fn index(mut self, index: Index<E>) -> Self {
    self.raw.lost |= self.raw.indexes.give(*index.raw()).is_err();
    self
  }

  /// It is too large to be read whole: a query that no index serves is refused.
  #[must_use]
  pub fn large(mut self) -> Self {
    self.raw.large = true;
    self
  }

  pub(crate) fn into_raw(self) -> RawTable<A> {
    self.raw
  }
}

impl<E, A: Allocator> fmt::Debug for Table<E, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct(if self.raw.view { "View" } else { "Table" })
      .field("name", &self.raw.name)
      .field("of", &self.raw.of)
      .finish_non_exhaustive()
  }
}
