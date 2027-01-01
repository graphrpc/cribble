//! The set of a service's mappings: how it is made, and its rows, which no entity's type names. What
//! prints a statement, reads a row or writes a schema looks there.
use crate::{
  Dialect, Faults, Storage, Table, TableName,
  dialect::Engine,
  form::{Form, SetWide},
  index::RawIndex,
  table::RawTable,
  words::order,
};
use core::{fmt, ops::Range};
use cribble::{Entity, Meta, OutOfMemory, Steps, plan::Room};
use packvec::Utf8BytesMut;
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

mod absence;
mod judge;
#[cfg(test)]
mod tests;

pub use absence::{Absence, Columns};
pub(crate) use judge::{inside, leaves, member, step};

/// The mappings of a service, before they are held against one another. [`Tables::builder`] makes it.
pub struct Builder<D, A: Allocator = Global> {
  dialect: D,
  tables: Vec<RawTable<A>, A>,
  wide: SetWide,
  unchecked: bool,
  lost: bool,
}

impl<D: Dialect, A: Allocator + Clone> Builder<D, A> {
  /// With one more table, or one more view.
  #[must_use]
  pub fn with<E: Entity>(mut self, table: Table<E, A>) -> Self {
    self.lost |= self.tables.give(table.into_raw()).is_err();
    self
  }

  /// The form of every instant that no table says otherwise. There is none by default: SQLite has no
  /// type for an instant, databases count seconds as well as milliseconds, and a wrong guess is told
  /// by nothing.
  #[must_use]
  pub fn with_instants(mut self, form: Storage) -> Self {
    self.wide = self.wide.with_instants(form);
    self
  }

  /// The form of every `u64` that nothing nearer speaks for: a table by [`Table::stored`], or the
  /// field or its type by `#[cribble(all_bits)]`, which is `Storage::unsigned(64)`. By default it is
  /// [`Storage::I64`], which has no room above 2^63 - 1: a larger one is refused when it is written.
  #[must_use]
  pub fn with_u64s(mut self, form: Storage) -> Self {
    self.wide = self.wide.with_u64s(form);
    self
  }

  /// No check that names a form is wanted anywhere. By default each column has one whose cells do not
  /// say what they mean: without it nothing in the database tells milliseconds from seconds. A row
  /// that is written takes about 50 nanoseconds more for each, and one that is read none.
  #[must_use]
  pub fn unchecked(mut self) -> Self {
    self.unchecked = true;
    self
  }

  /// Holds the mappings against one another, and tells everything at once that is wrong with them.
  pub fn build(self) -> Result<Tables<D, A>, Faults<A>> {
    let Self {
      dialect,
      mut tables,
      wide,
      unchecked,
      lost,
    } = self;
    if lost || tables.iter().any(RawTable::is_lost) {
      let mut faults = Faults::new_in(tables.allocator().clone());
      faults.lose();
      return Err(faults);
    }
    tables.iter_mut().for_each(RawTable::sort);
    let set = judge::judge(D::ENGINE, &tables, wide, unchecked, tables.allocator())?;
    Ok(Tables { dialect, set })
  }
}

impl<D: fmt::Debug, A: Allocator> fmt::Debug for Builder<D, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let names = fmt::from_fn(|f| {
      let names = self.tables.iter().map(RawTable::name);
      f.debug_list().entries(names).finish()
    });
    f.debug_struct("Builder")
      .field("dialect", &self.dialect)
      .field("tables", &names)
      .finish_non_exhaustive()
  }
}

/// Where a service's entities lie: a set of mappings with which nothing is wrong.
///
/// It is made once, when the program starts, and lent to whatever asks the database.
#[derive(View)]
#[view(view = none)]
pub struct Tables<D, A: Allocator = Global> {
  /// The database that they are for.
  #[view(get(by = copy, const, bound = "D: Copy"))]
  dialect: D,
  #[doc(hidden)]
  #[view(get(by = ref, const))]
  set: Set<A>,
}

impl<D: Dialect> Tables<D> {
  /// Begins with no table.
  pub fn builder(dialect: D) -> Builder<D> {
    Self::builder_in(dialect, Global)
  }
}

impl<D: Dialect, A: Allocator + Clone> Tables<D, A> {
  /// The same, kept in the memory of `alloc`.
  pub fn builder_in(dialect: D, alloc: A) -> Builder<D, A> {
    Builder {
      dialect,
      tables: Vec::new_in(alloc),
      wide: SetWide::new(),
      unchecked: false,
      lost: false,
    }
  }
}

impl<D: fmt::Debug, A: Allocator> fmt::Debug for Tables<D, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let names = fmt::from_fn(|f| {
      let names = self.set.tables.iter().map(Mapped::name);
      f.debug_list().entries(names).finish()
    });
    f.debug_struct("Tables")
      .field("dialect", &self.dialect)
      .field("tables", &names)
      .finish()
  }
}

/// A stretch of one of the lists of a set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
  from: u32,
  to: u32,
}

impl Span {
  /// From that place to where a list of so many ends.
  fn behind(from: usize, len: usize) -> Result<Self, OutOfMemory> {
    let place = |n| u32::try_from(n).map_err(|_| OutOfMemory);
    Ok(Self {
      from: place(from)?,
      to: place(len)?,
    })
  }

  /// Its places.
  pub const fn range(self) -> Range<usize> {
    self.from as usize..self.to as usize
  }
}

/// A name: one that a mapping or a type states, or one that was made for what nobody named.
#[derive(Clone, Copy, Debug, View)]
#[view(view = copy, unwrap, try_unwrap)]
pub enum Label {
  /// It was stated.
  Stated(&'static str),
  /// It lies among the names of the set.
  Made(Span),
}

impl Label {
  fn read(self, made: &str) -> &str {
    match self {
      Self::Stated(name) => name,
      Self::Made(at) => &made[at.range()],
    }
  }
}

/// What a column holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
pub enum Role {
  /// A member.
  Member,
  /// Whether a composite or a collection is there.
  Presence,
  /// A part of the key of the row that has the collection.
  Parent,
  /// Where an element stands.
  Position,
}

/// A column.
#[derive(Clone, Copy, Debug, View)]
#[view(view = none, get(by = copy, const))]
pub struct Column {
  /// What it holds.
  role: Role,
  /// The way to that: of an element's members from the element, of all else from the entity.
  at: Steps,
  /// Its name.
  name: Label,
  /// How its cells lie.
  form: Form,
  /// Whether it can be null.
  #[view(get(rename = is_nullable))]
  nullable: bool,
  /// Whether a check that names its form is wanted.
  #[view(get(rename = is_checked))]
  checked: bool,
  /// Whether a check of its values is wanted.
  #[view(get(rename = has_checked_values))]
  values_checked: bool,
}

/// The table of a collection, as one mapping has it.
#[derive(Clone, Copy, Debug, View)]
#[view(view = none, get(by = copy, const))]
pub struct ListTable {
  /// That mapping, by its place in the set.
  of: u32,
  /// The collection.
  at: Steps,
  /// The part of the database that has it.
  part: Option<&'static str>,
  /// Its name.
  name: Label,
  /// Whether the collection is a set.
  #[view(get(rename = is_set))]
  set: bool,
  /// Its columns: the key of the row that has the collection, the place, and the element's.
  columns: Span,
  /// The element's alone.
  own: Span,
  /// The indexes that are declared.
  indexes: Span,
  /// Whether no index by an element's value is wanted.
  #[view(get(rename = is_unindexed))]
  unindexed: bool,
}

/// Where the other end of a relation is read.
#[derive(Clone, Copy, Debug, View)]
#[view(view = none, get(by = copy, const))]
pub struct End {
  /// The relation.
  at: Steps,
  /// The mapping that is read, by its place in the set.
  to: u32,
  /// Whether a `FOREIGN KEY` is wanted.
  #[view(get(rename = is_enforced))]
  enforced: bool,
  /// Whether no index is wanted.
  #[view(get(rename = is_unindexed))]
  unindexed: bool,
}

/// A table or a view that holds an entity.
#[derive(Clone, Copy, Debug, View)]
#[view(view = none, get(by = copy, const))]
pub struct Mapped {
  /// Its name.
  name: TableName,
  /// The entity.
  of: &'static Meta,
  /// Whether it is a view.
  #[view(get(rename = is_view))]
  view: bool,
  /// Whether it is too large to be read whole.
  #[view(get(rename = is_large))]
  large: bool,
  /// Its columns.
  columns: Span,
  /// The tables of its collections.
  lists: Span,
  /// The relations that can be asked for here.
  ends: Span,
  /// The indexes that are declared.
  indexes: Span,
}

/// Every table of a set, and what belongs to each.
#[derive(Debug)]
pub struct Set<A: Allocator = Global> {
  engine: Engine,
  tables: Vec<Mapped, A>,
  columns: Vec<Column, A>,
  lists: Vec<ListTable, A>,
  ends: Vec<End, A>,
  indexes: Vec<RawIndex, A>,
  // the places of the tables, in the order of their names
  by_name: Vec<u32, A>,
  // the names that were made, one behind the other
  names: Utf8BytesMut<A>,
}

/// The place of what stands at the end of a way, in a list that has the order of its ways.
fn search<T>(all: &[T], at: Steps, way: impl Fn(&T) -> Steps) -> Option<usize> {
  all.binary_search_by(|one| order(&way(one), &at)).ok()
}

impl<A: Allocator> Set<A> {
  fn new_in(engine: Engine, alloc: A) -> Self
  where
    A: Clone,
  {
    Self {
      engine,
      tables: Vec::new_in(alloc.clone()),
      columns: Vec::new_in(alloc.clone()),
      lists: Vec::new_in(alloc.clone()),
      ends: Vec::new_in(alloc.clone()),
      indexes: Vec::new_in(alloc.clone()),
      by_name: Vec::new_in(alloc.clone()),
      names: Utf8BytesMut::new_in(alloc),
    }
  }

  /// Where it lies.
  pub fn allocator(&self) -> &A {
    self.tables.allocator()
  }

  /// The database that it is for.
  pub const fn engine(&self) -> Engine {
    self.engine
  }

  /// Every mapping, in the order in which they were added.
  pub fn tables(&self) -> &[Mapped] {
    &self.tables
  }

  /// Those columns.
  pub fn columns(&self, which: Span) -> &[Column] {
    &self.columns[which.range()]
  }

  /// Those tables of collections.
  pub fn lists(&self, which: Span) -> &[ListTable] {
    &self.lists[which.range()]
  }

  /// Those ends of relations.
  pub fn ends(&self, which: Span) -> &[End] {
    &self.ends[which.range()]
  }

  /// Those indexes.
  pub fn indexes(&self, which: Span) -> &[RawIndex] {
    &self.indexes[which.range()]
  }

  /// A name as it is written.
  pub fn name(&self, name: Label) -> &str {
    name.read(self.names.as_str())
  }

  /// The mapping of that name, if it holds that entity.
  pub fn table(&self, name: TableName, of: &'static Meta) -> Option<&Mapped> {
    let table = |n: &u32| &self.tables[*n as usize];
    let order = |n: &u32| self.engine.order_tables(table(n).name.both(), name.both());
    let found = table(&self.by_name[self.by_name.binary_search_by(order).ok()?]);
    (found.of == of).then_some(found)
  }

  /// The column of a member, among the columns of a table or of an element.
  pub fn column(&self, among: Span, at: Steps) -> Option<&Column> {
    let all = self.columns(among);
    let found = &all[search(all, at, Column::at)?];
    found.role.is_member().then_some(found)
  }

  /// The table of a collection.
  pub fn list(&self, of: &Mapped, at: Steps) -> Option<&ListTable> {
    let all = self.lists(of.lists);
    search(all, at, ListTable::at).map(|n| &all[n])
  }

  /// Where the other end of a relation is read.
  pub fn end(&self, of: &Mapped, at: Steps) -> Option<&End> {
    let all = self.ends(of.ends);
    search(all, at, End::at).map(|n| &all[n])
  }
}
