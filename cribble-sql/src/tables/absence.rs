//! How a row tells that a member of it is null. A composite or a collection has no cell that says so.
use super::{Column, Mapped, Set, member};
use crate::words::{begins, order};
use cribble::{MemberMeta, Meta, Steps};
use std::alloc::Allocator;
use vitrina::View;

#[cfg(test)]
mod tests;

/// What a row is asked whether a member is null.
#[derive(Clone, Copy, Debug, View)]
#[view(view = copy, unwrap, try_unwrap)]
pub enum Absence<'s> {
  /// Nothing: by the mapping it never is. A view can have a null there all the same, and whoever is to
  /// leave such a row out asks the member's own column.
  Never,
  /// The column that says whether it is there. It is, where that is 1.
  Presence(&'s Column),
  /// A column of it, which is null only where the whole is.
  Within(&'s Column),
  /// All columns of it: it is null where each of them is.
  All(Columns<'s>),
  /// The row does not tell: there may be something of it in the table of a collection.
  Rows,
}

/// The columns of a composite, one at least. Those of its derived members are not among them.
#[derive(Clone, Copy, Debug)]
pub struct Columns<'s> {
  of: &'static Meta,
  way: Steps,
  all: &'s [Column],
}

impl<'s> Columns<'s> {
  /// Each of them.
  pub fn iter(self) -> impl Iterator<Item = &'s Column> {
    let Self { of, way, all } = self;
    all.iter().filter(move |column| is_part(of, way, column.at))
  }
}

/// Whether what lies at the end of a way is a part of the value at `whole`, with which the way begins.
/// What a derived member holds is none: the database may fill it also where that value is not there.
fn is_part(of: &'static Meta, whole: Steps, at: Steps) -> bool {
  let mut inner = begins(at).skip(whole.len());
  inner.all(|way| member(of, way).is_some_and(|m| m.derived().is_empty()))
}

impl<A: Allocator> Set<A> {
  /// How a row of that table tells the null of a member. What is never null by itself is null where
  /// the nearest around it is that can be.
  ///
  /// `None`: the table has nothing of it.
  pub fn absence(&self, of: &Mapped, at: Steps) -> Option<Absence<'_>> {
    // the columns lie in the order of their ways
    let within = |way: Steps| {
      let all = self.columns(of.columns);
      let all = &all[all.partition_point(|column| order(&column.at, &way).is_lt())..];
      &all[..all.partition_point(|column| column.at.starts_with(&way))]
    };
    let lists = |way: Steps| {
      let all = self.lists(of.lists).iter().map(|list| list.at);
      all.filter(move |at| at.starts_with(&way))
    };
    if within(at).is_empty() && lists(at).next().is_none() {
      return None;
    }
    let can_be_null = |way: &Steps| member(of.of, *way).is_some_and(MemberMeta::is_nullable);
    let Some(way) = begins(at).filter(can_be_null).last() else {
      return Some(Absence::Never);
    };
    let all = within(way);
    let is_presence = |column: &Column, way| column.role.is_presence() && column.at == way;
    if let Some(presence) = all.first().filter(|column| is_presence(column, way)) {
      return Some(Absence::Presence(presence));
    }
    let columns = Columns {
      of: of.of,
      way,
      all,
    };
    // What can be null by itself tells nothing of what is around it. Only a column that says whether
    // it is there does, which has a value wherever the whole has one.
    let tells = |column: &&Column| {
      let inner = begins(column.at).skip(way.len()).find(can_be_null);
      inner.is_none_or(|inner| is_presence(column, inner))
    };
    if let Some(column) = columns.iter().find(tells) {
      return Some(Absence::Within(column));
    }
    Some(if lists(way).any(|at| is_part(of.of, way, at)) {
      Absence::Rows
    } else {
      Absence::All(columns)
    })
  }
}
