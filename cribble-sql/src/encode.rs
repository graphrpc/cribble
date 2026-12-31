use crate::{Dialect, Encoded, Misfit, Name, TableName, Tables, tables::Set, words::join};
use core::fmt;
use cribble::{
  Borrows, Entity, FieldPath, List, Meta, Path, Shape, Steps, Unstorable, ValueRef, path::Stored,
};
use std::alloc::Allocator;
use vitrina::View;

#[cfg(test)]
mod tests;

/// Why a value was not encoded. It shows no value, which may be a secret, but for one: a number that
/// an enum does not know, as [`Unstorable`] has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy, get(const))]
pub struct EncodeError {
  /// The table that was asked for.
  table: TableName,
  /// The member, or the element of a collection.
  member: FieldPath,
  /// What is wrong.
  reason: EncodeReason,
}

/// What is wrong with a value, or with where it was to go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy, unwrap, try_unwrap)]
#[non_exhaustive]
pub enum EncodeReason {
  /// The set has no such table for that entity.
  NoTable,
  /// The table lacks the member.
  Lacked,
  /// The value has no place in the member's column.
  Misfit(Misfit),
}

impl fmt::Display for EncodeError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let Self {
      table,
      member,
      reason,
    } = self;
    match reason {
      EncodeReason::NoTable => write!(f, "no mapping of the set has {member} in {table}"),
      EncodeReason::Lacked => write!(f, "{table}: {member} is lacked by this table"),
      EncodeReason::Misfit(why) => write!(f, "{table}: {member}: {why}"),
    }
  }
}

impl core::error::Error for EncodeError {}

/// What a caller gives, as the column takes it. `None` is a null.
type Given<'v> = Option<Result<ValueRef<'v>, Unstorable>>;

fn lowered<'v, K: Borrows<V>, V: ?Sized>(value: Option<&'v V>) -> Given<'v> {
  value.map(|v| K::storable_borrowed(v).map(|()| K::lower_borrowed(v).into()))
}

impl<D: Dialect, A: Allocator + Clone> Tables<D, A> {
  /// One value as that table keeps the member, for a statement that you write yourself. Give a
  /// reference, or an `Option` of one: `None` is a null.
  ///
  /// A value never becomes a cell by another way: what a column holds is this set's to say.
  ///
  /// ```
  /// use cribble::Entity;
  /// use cribble_sql::{Name, Param, Sqlite, Storage, Table, Tables};
  ///
  /// #[derive(Entity)]
  /// #[cribble(unguarded)]
  /// struct Project {
  ///   #[cribble(key)]
  ///   id: u64,
  ///   name: Option<String>,
  ///   size: u128,
  /// }
  ///
  /// const PROJECTS: Name<Project> = Name::new("project");
  ///
  /// let table = Table::new(PROJECTS).stored(Project::SIZE, Storage::TextNumber);
  /// let tables = Tables::builder(Sqlite).with(table).build()?;
  ///
  /// let size = tables.encode(PROJECTS, Project::SIZE, &12)?;
  /// assert_eq!(size.param(), Param::Text("12"));
  /// let name = tables.encode(PROJECTS, Project::NAME, None::<&str>)?;
  /// assert_eq!(name.param(), Param::Null);
  /// # Ok::<(), Box<dyn core::error::Error>>(())
  /// ```
  pub fn encode<'v, E: Entity, K: Borrows<V>, N: Stored, V: ?Sized + 'v>(
    &self,
    table: Name<E>,
    member: Path<E, K, N>,
    value: impl Into<Option<&'v V>>,
  ) -> Result<Encoded<'v, A>, EncodeError> {
    let value = lowered::<K, V>(value.into());
    let whole = (Meta::of::<E>(), None);
    self.set().encode(table.raw(), whole, member.steps(), value)
  }

  /// The same for a member of an element, in the table of its collection: `Phone::NUMBER` of
  /// `Person::PHONES`. For an element without members it is `Issue::TAGS.item()` of `Issue::TAGS`.
  ///
  /// The columns with the key of its row take what [`encode`](Self::encode) gives for that row. Its
  /// place in a list is any integer, and a column that says whether something is there has 0 or 1.
  pub fn encode_element<
    'v,
    E: Entity,
    S: Shape,
    O,
    M: Stored,
    K: Borrows<V>,
    N: Stored,
    V: ?Sized + 'v,
  >(
    &self,
    table: Name<E>,
    list: Path<E, List<S, O>, M>,
    member: Path<S::About, K, N>,
    value: impl Into<Option<&'v V>>,
  ) -> Result<Encoded<'v, A>, EncodeError> {
    let value = lowered::<K, V>(value.into());
    let whole = (Meta::of::<E>(), Some(list.steps()));
    self.set().encode(table.raw(), whole, member.steps(), value)
  }
}

impl<A: Allocator + Clone> Set<A> {
  /// A value for the column of a member, which is found from the entity, or from the element of a
  /// collection in it.
  fn encode<'v>(
    &self,
    table: TableName,
    (of, list): (&'static Meta, Option<Steps>),
    at: Steps,
    value: Given<'v>,
  ) -> Result<Encoded<'v, A>, EncodeError> {
    let no = |reason| {
      let whole = list.and_then(|list| join(list, at)).unwrap_or(at);
      EncodeError {
        table,
        member: FieldPath::new(of, whole),
        reason,
      }
    };
    let mapped = self.table(table, of).ok_or(no(EncodeReason::NoTable))?;
    let among = match list {
      Some(list) => self.list(mapped, list).map(|list| list.own()),
      None => Some(mapped.columns()),
    };
    let column = among.and_then(|among| self.column(among, at));
    let column = column.ok_or(no(EncodeReason::Lacked))?;
    let misfit = |why| no(EncodeReason::Misfit(why));
    let value = value
      .transpose()
      .map_err(|why| misfit(Misfit::Unstorable(why)))?;
    if value.is_none() && !column.is_nullable() {
      return Err(misfit(Misfit::Null));
    }
    let cell = column.form().write(value, self.allocator().clone());
    cell.map_err(misfit)
  }
}
