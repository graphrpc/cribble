use crate::TableName;
use core::fmt;
use cribble::Meta;
use vitrina::View;

/// Why a table cannot be asked. It is for the server to mend: what a client may not ask, a gate has
/// refused before.
#[derive(Clone, Copy, Debug, PartialEq, View)]
#[view(view = copy, get(const), new(const, vis = pub(crate)))]
pub struct QueryError {
  /// The table that was asked for.
  table: TableName,
  #[view(skip(get))]
  of: &'static Meta,
  /// What is wrong.
  reason: QueryReason,
}

/// What is wrong with what was asked for.
#[derive(Clone, Copy, Debug, PartialEq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum QueryReason {
  /// The set has no such table for that entity.
  NoTable,
}

impl fmt::Display for QueryError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let (of, table) = (self.of.name(), self.table);
    match self.reason {
      QueryReason::NoTable => write!(f, "no mapping of the set has {of} in {table}"),
    }
  }
}

impl core::error::Error for QueryError {}
