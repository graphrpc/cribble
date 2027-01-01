//! Which questions a table answers.
use crate::{
  Dialect, Name, QueryError, QueryReason, Tables,
  tables::{Absence, Mapped, Set, member},
  words::begins,
};
use core::fmt;
use cribble::{Answer, Entity, FieldPath, Meta, Op, Profile, Reason, Use};
use std::alloc::{Allocator, Global};

#[cfg(test)]
mod tests;

/// Which questions a table answers, each exactly as cribble does in memory where the database is in
/// UTF-8: [`Schema::check_text`](crate::Schema::check_text) tells of one that is not.
/// [`Tables::profile`] makes it, for [`Gate::with_profile`](cribble::Gate::with_profile).
pub struct TableProfile<'t, A: Allocator = Global> {
  set: &'t Set<A>,
  table: &'t Mapped,
}

impl<D: Dialect, A: Allocator> Tables<D, A> {
  /// Which questions that table answers. A gate that holds this refuses every other, by name and with
  /// the reason, before anything runs:
  ///
  /// - one on a member that the table [`lacks`](crate::Table::lacks);
  /// - the order of numbers that lie as texts, and ranges over them. Each list ends its order in the
  ///   entity's key, and so does [`Request::by_id`](cribble::Request::by_id): where a part of the key
  ///   lies so, neither is answered;
  /// - the bits of a number in any form but [`Storage::I64`](crate::Storage::I64);
  /// - and for now whatever asks for the rows of a second table: those beyond a relation, or the
  ///   elements of a collection.
  ///
  /// The others are answered as in memory where the database is in UTF-8:
  /// [`Schema::check_text`](crate::Schema::check_text) tells of one that is not.
  ///
  /// ```
  /// use cribble::{Entity, Gate, Settings};
  /// use cribble_sql::{Name, Sqlite, Storage, Table, Tables};
  ///
  /// #[derive(Entity)]
  /// #[cribble(unguarded)]
  /// struct Project {
  ///   #[cribble(key)]
  ///   id: u64,
  ///   size: u128,
  /// }
  ///
  /// const PROJECTS: Name<Project> = Name::new("project");
  /// const SETTINGS: Settings = Settings::new();
  ///
  /// let table = Table::new(PROJECTS).stored(Project::SIZE, Storage::TextNumber);
  /// let tables = Tables::builder(Sqlite).with(table).build()?;
  ///
  /// let profile = tables.profile(PROJECTS)?;
  /// let gate = Gate::untrusted(&SETTINGS).with_profile(&profile);
  /// assert!(gate.check(Project::SIZE.eq(12)).is_ok());
  /// let why = gate.check(Project::SIZE.gt(12)).unwrap_err();
  /// assert_eq!(
  ///   why.to_string(),
  ///   "the backend does not answer a range on `Project.size`: the stored form keeps no order"
  /// );
  /// # Ok::<(), Box<dyn core::error::Error>>(())
  /// ```
  pub fn profile<E: Entity>(&self, table: Name<E>) -> Result<TableProfile<'_, A>, QueryError> {
    let (set, name, of) = (self.set(), table.raw(), Meta::of::<E>());
    let table = set.table(name, of);
    let table = table.ok_or(QueryError::new(name, of, QueryReason::NoTable))?;
    Ok(TableProfile { set, table })
  }
}

impl<A: Allocator> Profile for TableProfile<'_, A> {
  fn answers(&self, via: &[FieldPath], field: FieldPath, usage: Use) -> Answer {
    let answer = if via.is_empty() {
      self.set.answers(self.table, field, usage)
    } else {
      Err(Reason::Relation)
    };
    answer.map_or_else(Answer::Refused, |()| Answer::Exact)
  }
}

impl<A: Allocator> fmt::Debug for TableProfile<'_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let table = self.table.name();
    f.debug_tuple("TableProfile").field(&table).finish()
  }
}

impl<A: Allocator> Set<A> {
  /// Whether a row of that table tells it, exactly as cribble does in memory. A profile says this to
  /// a gate, and whatever prints a query asks it again: a gate need not have a profile.
  pub(crate) fn answers(&self, of: &Mapped, field: FieldPath, usage: Use) -> Result<(), Reason> {
    let at = field.at();
    if field.of() != of.of() {
      return Err(Reason::Unknown);
    }
    let op = match usage {
      Use::Test(test) => Some(test.op()),
      // both compare its values
      Use::Order | Use::Cursor(_) => Some(Op::Range),
      _ => None,
    };
    let asks_for_null = op.is_some_and(|op| op.is_null());
    for way in begins(at) {
      let has_table = match member(of.of(), way) {
        // the null of a collection is told by the row that has it
        Some(m) if m.list().is_no() || (asks_for_null && way == at) => continue,
        Some(_) => self.list(of, way).is_some(),
        None => self.end(of, way).is_some(),
      };
      return Err(if has_table {
        Reason::Relation
      } else {
        Reason::Unmapped
      });
    }
    if asks_for_null {
      return match self.absence(of, at) {
        Some(Absence::Rows) => Err(Reason::Relation),
        Some(_) => Ok(()),
        None => Err(Reason::Unmapped),
      };
    }
    let column = self.column(of.columns(), at).ok_or(Reason::Unmapped)?;
    let op = op.ok_or(Reason::Unknown)?;
    self.engine().answers(column.form().storage(), op)
  }
}
