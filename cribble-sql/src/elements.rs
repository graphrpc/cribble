use crate::{
  Index, Storage, Word,
  index::RawIndex,
  words::{Said, Words},
};
use core::{fmt, marker::PhantomData};
use cribble::{Path, Scalar, path::Stored, plan::Room};
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

/// The table of a collection's elements. It has a row for each, with the key of the row that has the
/// collection.
///
/// What it does not say is cribble's default. The tags of an `Issue` with the key `(project_id, no)`
/// lie in `issue_tags`, with the columns `issue_project_id`, `issue_no`, `position` and `value`. An
/// element that is a composite has the names of its own members in place of `value`, and a set has no
/// `position`.
///
/// A name that cribble makes never means the table of an entity, and is an error where it falls on
/// one. Elements that are the rows of an entity lie there if [`table`](Self::table) names it.
///
/// `C` is what an element's own paths start from: `Phone` for a `Vec<Phone>`, and for a `Vec<String>`
/// the type from which `Issue::TAGS.item()` leads. The compiler finds it by the collection.
pub struct Elements<C, A: Allocator = Global> {
  raw: RawElements<A>,
  of: PhantomData<fn() -> C>,
}

/// The same without the element's type.
#[derive(Debug, View)]
#[view(view = none, get(const, vis = pub(crate)))]
pub(crate) struct RawElements<A: Allocator> {
  /// Its name.
  table: Option<&'static str>,
  /// The columns of the key of the row that has the collection.
  #[view(skip(get))]
  parent: Option<Vec<&'static str, A>>,
  /// The column that says where an element stands.
  position: Option<&'static str>,
  /// Why the table may be that of an entity with a guard.
  with_parent: Option<&'static str>,
  /// Whether no index by an element's value is wanted.
  #[view(get(rename = is_unindexed))]
  unindexed: bool,
  /// What is said of an element's members.
  #[view(get(by = ref))]
  words: Words<A>,
  #[view(skip(get))]
  indexes: Vec<RawIndex, A>,
  #[view(skip(get))]
  lost: bool,
}

impl<A: Allocator> RawElements<A> {
  /// The columns of the parent's key, if they are said.
  pub(crate) fn parent(&self) -> Option<&[&'static str]> {
    self.parent.as_deref()
  }

  pub(crate) fn indexes(&self) -> &[RawIndex] {
    &self.indexes
  }

  /// Whether there was no memory for a part of it.
  pub(crate) const fn is_lost(&self) -> bool {
    self.lost || self.words.is_lost()
  }

  pub(crate) fn sort(&mut self) {
    self.words.sort()
  }

  /// The words that name the table and the columns which no element has.
  pub(crate) fn names(&self) -> impl Iterator<Item = Word> + use<A> {
    let names = [
      self.table.map(|_| Word::Table),
      self.parent.as_ref().map(|_| Word::Parent),
      self.position.map(|_| Word::Position),
    ];
    names.into_iter().flatten()
  }
}

impl<C> Elements<C> {
  /// As cribble has it by default.
  pub fn new() -> Self {
    Self::new_in(Global)
  }
}

impl<C> Default for Elements<C> {
  fn default() -> Self {
    Self::new()
  }
}

impl<C, A: Allocator + Clone> Elements<C, A> {
  /// The same, kept in the memory of `alloc`.
  pub fn new_in(alloc: A) -> Self {
    let raw = RawElements {
      table: None,
      parent: None,
      position: None,
      with_parent: None,
      unindexed: false,
      words: Words::new_in(alloc.clone()),
      indexes: Vec::new_in(alloc),
      lost: false,
    };
    Self {
      raw,
      of: PhantomData,
    }
  }

  /// Its name. It lies in the same part of the database as the table of the row that has the
  /// collection, and may be the table of an entity, whose rows the elements are then. A `unique` that
  /// keeps two of them from one place is wanted there, unless the key or a `unique` of that entity
  /// does it. It may be a view of an entity as well. Nothing but columns is wanted there, so a word
  /// about a check, the index by value or a `FOREIGN KEY` is an error.
  #[must_use]
  pub fn table(mut self, name: &'static str) -> Self {
    self.raw.table = Some(name);
    self
  }

  /// The columns that hold the key of the row that has the collection: one for each part of the key,
  /// in its order. A part that is a composite has one for each of its members.
  #[must_use]
  pub fn parent<const N: usize>(mut self, columns: [&'static str; N]) -> Self {
    let mut parent = Vec::new_in(self.raw.words.allocator().clone());
    self.raw.lost |= parent.room(N).is_err();
    if !self.raw.lost {
      parent.extend(columns);
      self.raw.parent = Some(parent)
    }
    self
  }

  /// The column that says where an element stands in its list. Only the order of its numbers counts,
  /// so there may be gaps.
  #[must_use]
  pub fn position(mut self, column: &'static str) -> Self {
    self.raw.position = Some(column);
    self
  }

  /// The name of a member's column: `column(Phone::NUMBER, "no")`. For an element that has no
  /// members, `column(Issue::TAGS.item(), "tag")`.
  #[must_use]
  pub fn column<K: Scalar, N: Stored>(mut self, member: Path<C, K, N>, name: &'static str) -> Self {
    self.raw.words.say(member.steps(), Said::Column(name));
    self
  }

  /// The form of a member's column.
  #[must_use]
  pub fn stored<K: Scalar, N: Stored>(mut self, member: Path<C, K, N>, form: Storage) -> Self {
    self.raw.words.say(member.steps(), Said::Stored(form));
    self
  }

  /// A composite in the element, or the element itself, has a column that says whether it is there:
  /// 0 or 1. Where what is around it is not there, the column is null.
  #[must_use]
  pub fn presence<T, N: Stored>(mut self, member: Path<C, T, N>, column: &'static str) -> Self {
    self.raw.words.say(member.steps(), Said::Presence(column));
    self
  }

  /// A composite in the element, or the element itself, is null where nothing is in it, as
  /// [`Table::null_when_empty`] says.
  ///
  /// [`Table::null_when_empty`]: crate::Table::null_when_empty
  #[must_use]
  pub fn null_when_empty<T, N: Stored>(mut self, member: Path<C, T, N>) -> Self {
    self.raw.words.say(member.steps(), Said::NullWhenEmpty);
    self
  }

  /// This table does not have a member of the element: a collection in it, for one, which has no
  /// table. A query that asks for it is refused, by its name.
  #[must_use]
  pub fn lacks<T, N: Stored>(mut self, member: Path<C, T, N>) -> Self {
    self.raw.words.say(member.steps(), Said::Lacks);
    self
  }

  /// No check that names the form is wanted for this column.
  #[must_use]
  pub fn unchecked<K: Scalar, N: Stored>(mut self, member: Path<C, K, N>) -> Self {
    self.raw.words.say(member.steps(), Said::Unchecked);
    self
  }

  /// A check of the values is wanted for this column, as [`Table::values_checked`] says.
  ///
  /// [`Table::values_checked`]: crate::Table::values_checked
  #[must_use]
  pub fn values_checked<K: Scalar, N: Stored>(mut self, member: Path<C, K, N>) -> Self {
    self.raw.words.say(member.steps(), Said::ValuesChecked);
    self
  }

  /// An index of this table is wanted. The key of the row that has the collection comes behind it by
  /// itself. Of a view it is a promise, as with [`Table::index`].
  ///
  /// [`Table::index`]: crate::Table::index
  #[must_use]
  pub fn index(mut self, index: Index<C>) -> Self {
    self.raw.lost |= self.raw.indexes.give(*index.raw()).is_err();
    self
  }

  /// No index by the element's value is wanted. By default a collection of values has one, and one
  /// of composites has none.
  #[must_use]
  pub fn unindexed(mut self) -> Self {
    self.raw.unindexed = true;
    self
  }

  /// The table is that of an entity with a guard, and here its rows are read with the row that has
  /// the collection, past that guard. This says why that is right.
  #[must_use]
  pub fn seen_with_parent(mut self, why: &'static str) -> Self {
    self.raw.with_parent = Some(why);
    self
  }

  pub(crate) fn into_raw(self) -> RawElements<A> {
    self.raw
  }
}

impl<C, A: Allocator> fmt::Debug for Elements<C, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Elements")
      .field("table", &self.raw.table)
      .finish_non_exhaustive()
  }
}
