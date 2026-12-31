//! What a mapping says of a member or of a relation: a word for each, without the types that made
//! sure of it.
use crate::{Storage, TableName};
use core::cmp::Ordering;
use cribble::{Steps, path::Hop, plan::Room};
use cribble_model::MAX_STEPS;
use std::{alloc::Allocator, vec::Vec};
use vitrina::View;

#[cfg(test)]
mod tests;

/// A word that a mapping is written with: the method of that name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(view = copy, as_str(const), display, rename_all = "snake_case")]
#[non_exhaustive]
pub enum Word {
  /// `column`.
  Column,
  /// `stored`.
  Stored,
  /// `presence`.
  Presence,
  /// `null_when_empty`.
  NullWhenEmpty,
  /// `lacks`.
  Lacks,
  /// `unchecked`.
  Unchecked,
  /// `values_checked`.
  ValuesChecked,
  /// `reads`.
  Reads,
  /// `enforced`.
  Enforced,
  /// `unindexed`.
  Unindexed,
  /// `like`.
  Like,
  /// `elements`.
  Elements,
  /// `table`.
  Table,
  /// `index`.
  Index,
  /// `parent`.
  Parent,
  /// `position`.
  Position,
  /// `with_instants`.
  WithInstants,
  /// `with_u64s`.
  WithU64s,
}

impl Word {
  /// Whether it is about what only a table has.
  pub(crate) const fn is_about_a_table(self) -> bool {
    matches!(
      self,
      Self::Unchecked | Self::ValuesChecked | Self::Enforced | Self::Unindexed
    )
  }
}

/// A word with what it says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Said {
  Column(&'static str),
  Stored(Storage),
  Presence(&'static str),
  NullWhenEmpty,
  Lacks,
  Unchecked,
  ValuesChecked,
  Reads(TableName),
  Enforced,
  Unindexed,
}

impl Said {
  pub(crate) const fn word(&self) -> Word {
    match self {
      Self::Column(_) => Word::Column,
      Self::Stored(_) => Word::Stored,
      Self::Presence(_) => Word::Presence,
      Self::NullWhenEmpty => Word::NullWhenEmpty,
      Self::Lacks => Word::Lacks,
      Self::Unchecked => Word::Unchecked,
      Self::ValuesChecked => Word::ValuesChecked,
      Self::Reads(_) => Word::Reads,
      Self::Enforced => Word::Enforced,
      Self::Unindexed => Word::Unindexed,
    }
  }
}

/// Two words with one number answer one question.
const fn question(word: Word) -> u8 {
  match word {
    Word::NullWhenEmpty => Word::Presence as u8,
    word => word as u8,
  }
}

/// The order in which a type is gone through: its members, each before what is inside it, and its
/// relations behind them.
pub(crate) fn order(a: &Steps, b: &Steps) -> Ordering {
  let place = |hop| match hop {
    Hop::Member(n) => (false, n),
    Hop::Relation(n) => (true, n),
  };
  a.iter().map(place).cmp(b.iter().map(place))
}

/// The one way, and then the other. `None`: they are more than eight steps, and no path is so long.
pub(crate) fn join(a: Steps, b: Steps) -> Option<Steps> {
  (a.len() + b.len() <= MAX_STEPS).then(|| a.then(b))
}

/// The way from the entity to a member, through the collection in whose elements it is. One of more
/// than eight steps ends at the collection: it is for telling, and nothing is looked up by it.
pub(crate) fn whole(list: Option<Steps>, at: Steps) -> Steps {
  list.map_or(at, |list| join(list, at).unwrap_or(list))
}

/// What of a way lies in the elements of that collection. `None`: it does not lead into them.
pub(crate) fn behind(list: Steps, at: Steps) -> Option<Steps> {
  let hops = at.iter().skip(list.len());
  at.starts_with(&list)
    .then(|| hops.fold(Steps::NONE, |way, hop| way.then(Steps::one(hop))))
}

/// Each way with which this one begins, the shortest first, and itself last.
pub(crate) fn begins(at: Steps) -> impl Iterator<Item = Steps> {
  (0..at.len()).scan(Steps::NONE, move |way, i| {
    *way = way.then(Steps::one(at.get(i)?));
    Some(*way)
  })
}

/// All that a mapping says of its members and relations.
#[derive(Debug)]
pub(crate) struct Words<A: Allocator> {
  all: Vec<(Steps, Said), A>,
  lost: bool,
}

impl<A: Allocator> Words<A> {
  pub(crate) fn new_in(alloc: A) -> Self {
    Self {
      all: Vec::new_in(alloc),
      lost: false,
    }
  }

  pub(crate) fn allocator(&self) -> &A {
    self.all.allocator()
  }

  pub(crate) fn say(&mut self, at: Steps, said: Said) {
    self.lost |= self.all.give((at, said)).is_err()
  }

  /// Whether there was no memory for one of them.
  pub(crate) const fn is_lost(&self) -> bool {
    self.lost
  }

  fn place((at, said): &(Steps, Said), to: &Steps, word: Word) -> Ordering {
    order(at, to).then(question(said.word()).cmp(&question(word)))
  }

  /// From here on [`find`](Self::find) finds them.
  pub(crate) fn sort(&mut self) {
    let place = |a: &(Steps, Said), b: &(Steps, Said)| Self::place(a, &b.0, b.1.word());
    self.all.sort_unstable_by(place)
  }

  /// What was said of that member with this word, or with one that answers the same question.
  pub(crate) fn find(&self, at: Steps, word: Word) -> Option<Said> {
    let found = (self.all).binary_search_by(|said| Self::place(said, &at, word));
    Some(self.all[found.ok()?].1)
  }

  /// Whether anything is said of that member, or of one that is in it.
  pub(crate) fn speak_of(&self, at: Steps) -> bool {
    self.all.iter().any(|(way, _)| way.starts_with(&at))
  }

  pub(crate) fn iter(&self) -> impl Iterator<Item = (Steps, Said)> {
    self.all.iter().copied()
  }

  /// Each answer to one question, once and more than once.
  pub(crate) fn runs(&self) -> impl Iterator<Item = (Steps, &[(Steps, Said)])> {
    let same = |a: &(Steps, Said), b: &(Steps, Said)| Self::place(a, &b.0, b.1.word()).is_eq();
    self.all.chunk_by(same).map(|run| (run[0].0, run))
  }

  /// Whether the member, or one that it is in, is not there.
  pub(crate) fn lack(&self, at: Steps) -> bool {
    begins(at).any(|way| self.find(way, Word::Lacks).is_some())
  }
}
