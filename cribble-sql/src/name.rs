use core::{fmt, marker::PhantomData};
use cribble::Entity;
use vitrina::View;

/// A table or a view by its name alone, without the entity that lies there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(view = copy, get(const))]
pub struct TableName {
  /// The part of the database that has it: an attached file in SQLite, a schema in Postgres.
  part: Option<&'static str>,
  /// Its name there.
  name: &'static str,
}

impl TableName {
  pub(crate) const fn both(self) -> (Option<&'static str>, &'static str) {
    (self.part, self.name)
  }
}

impl fmt::Display for TableName {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Some(part) = self.part {
      write!(f, "{part}.")?
    }
    f.write_str(self.name)
  }
}

/// The name of a table, or of a view, whose rows are values of `E`.
///
/// It is a constant of the service: what reads or writes a table says which one, by this name, and
/// what a [`Table`](crate::Table) says is about that name.
///
/// ```
/// use cribble::Entity;
/// use cribble_sql::Name;
///
/// #[derive(Entity)]
/// #[cribble(unguarded)]
/// struct Issue {
///   #[cribble(key)]
///   id: i64,
/// }
///
/// const ISSUES: Name<Issue> = Name::new("issue");
/// const ARCHIVED: Name<Issue> = Name::qualified("archive", "issue");
/// assert_eq!(ARCHIVED.to_string(), "archive.issue");
/// ```
pub struct Name<E> {
  raw: TableName,
  of: PhantomData<fn() -> E>,
}

impl<E: Entity> Name<E> {
  /// A table of the database itself.
  pub const fn new(name: &'static str) -> Self {
    Self::over(None, name)
  }

  /// A table of a named part of it: of an attached file in SQLite, of a schema in Postgres.
  pub const fn qualified(part: &'static str, name: &'static str) -> Self {
    Self::over(Some(part), name)
  }

  const fn over(part: Option<&'static str>, name: &'static str) -> Self {
    Self {
      raw: TableName { part, name },
      of: PhantomData,
    }
  }

  /// The name without its entity.
  pub const fn raw(self) -> TableName {
    self.raw
  }
}

impl<E> Clone for Name<E> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<E> Copy for Name<E> {}

impl<E> fmt::Debug for Name<E> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "Name({})", self.raw)
  }
}

impl<E> fmt::Display for Name<E> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.raw.fmt(f)
  }
}
