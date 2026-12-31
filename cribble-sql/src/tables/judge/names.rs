//! Which names are taken: no two tables have one, and no two columns or checks of a table. The
//! table of a collection may be described from several sides, and they have to say the same: it holds
//! the elements of no other collection, but may be the table of an entity if a mapping names that.
use super::{Done, Judge};
use crate::{
  Fault, Word,
  elements::RawElements,
  fault::{
    DisagreeFault, GuardedFault, OfViewFault, SameCheckFault, SameColumnFault, SameTableFault,
  },
  sqlite::constraint::{hash, is_level},
  tables::{Column, Label, ListTable, Role, Span},
  words::whole,
};
use cribble::{Steps, plan::Room};
use std::{alloc::Allocator, vec::Vec};

/// What has a name among the tables, by its place in the set.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Named {
  /// A mapping.
  Table(u32),
  /// The table of a collection.
  List(usize),
}

impl<A: Allocator + Clone> Judge<'_, A> {
  fn read(&self, name: Label) -> Done<&str> {
    Ok(name.read(self.names.as_str()?))
  }

  pub(super) fn same_tables(&mut self) -> Done {
    let (tables, lists) = (0..self.said.len() as u32, 0..self.set.lists.len());
    let mut all = Vec::new_in(self.alloc());
    all.room(tables.len().saturating_add(lists.len()))?;
    all.extend(tables.map(Named::Table));
    // the names of one that is like none of the set are not known
    let is_known = |i: &usize| self.unknown_like(self.set.lists[*i].of).is_none();
    all.extend(lists.filter(is_known).map(Named::List));

    let made = self.names.as_str()?;
    let name = |which: &Named| match which {
      Named::Table(n) => self.table(*n).name().both(),
      Named::List(i) => {
        let list = &self.set.lists[*i];
        (list.part, list.name.read(made))
      }
    };
    let engine = self.set.engine;
    let order = |a: &Named, b: &Named| engine.order_tables(name(a), name(b));
    all.sort_unstable_by(|a, b| order(a, b).then(a.cmp(b)));
    let (mut runs, mut to) = (Vec::new_in(self.alloc()), 0);
    for run in all.chunk_by(|a, b| order(a, b).is_eq()) {
      let from = to;
      to += run.len();
      runs.give(from..to)?
    }
    let mut runs = runs.into_iter();
    runs.try_for_each(|run| self.one_table(&all[run]))
  }

  /// All that has one name: mappings, and behind them collections.
  fn one_table(&mut self, run: &[Named]) -> Done {
    for (n, which) in run.iter().enumerate().skip(1) {
      match (run[0], *which) {
        (Named::Table(a), Named::Table(b)) => {
          let (place, other) = (self.place(b, Steps::NONE), self.place(a, Steps::NONE));
          self.tell(b, Fault::SameTable(SameTableFault::new(place, other)))?
        }
        (Named::Table(a), Named::List(i)) => self.in_own_table(a, i)?,
        (Named::List(_), _) => {}
      }
      if let Named::List(i) = *which {
        self.beside(self.set.lists[i], &run[..n])?
      }
    }
    Ok(())
  }

  /// A collection's table, and all that has its name and stands before it. Those of its own
  /// collection are held against it one by one, since what the first lacks two others may still say in
  /// two ways. That the name is another collection's is told of the first alone.
  fn beside(&mut self, list: ListTable, before: &[Named]) -> Done {
    let mut is_first = true;
    for which in before {
      let Named::List(i) = *which else {
        continue;
      };
      let other = self.set.lists[i];
      if other.at == list.at && self.table(other.of).of() == self.table(list.of).of() {
        self.agree(list, other.of, Some(other.at), other.columns)?
      } else if is_first {
        let (place, other) = (self.place(list.of, list.at), self.place(other.of, other.at));
        self.tell(list.of, Fault::SameTable(SameTableFault::new(place, other)))?
      }
      is_first = false
    }
    Ok(())
  }

  /// The elements of a collection in the table of an entity. Somebody has to say so: a name that was
  /// made means a table of their own.
  fn in_own_table(&mut self, n: u32, i: usize) -> Done {
    let (list, of) = (self.set.lists[i], self.table(n).of());
    if list.name.is_made() {
      let (place, other) = (self.place(list.of, list.at), self.place(n, Steps::NONE));
      return self.tell(list.of, Fault::SameTable(SameTableFault::new(place, other)));
    }
    let said = self.table(list.of).elements_of(list.at);
    if of.is_guarded() && said.and_then(RawElements::with_parent).is_none() {
      let guarded = GuardedFault::new(self.place(list.of, list.at), of);
      self.tell(list.of, Fault::Guarded(guarded))?
    }
    if let Some(said) = said
      && self.table(n).is_view()
      && !self.table(list.of).is_view()
    {
      self.in_a_view(list, said)?
    }
    self.agree(list, n, None, self.set.tables[n as usize].columns)
  }

  /// What a mapping of a view cannot say, no other says of the elements that lie there.
  fn in_a_view(&mut self, list: ListTable, said: &RawElements<A>) -> Done {
    let words = said.words().runs().map(|(at, run)| (at, run[0].1.word()));
    let unindexed = said
      .is_unindexed()
      .then_some((Steps::NONE, Word::Unindexed));
    let mut words = words
      .chain(unindexed)
      .filter(|(_, word)| word.is_about_a_table());
    words.try_for_each(|(at, word)| {
      let place = self.place(list.of, whole(Some(list.at), at));
      self.tell(list.of, Fault::OfView(OfViewFault::new(place, word)))
    })
  }

  /// Whether the columns of a collection's table are as the other side has them: another mapping's
  /// for the same collection, or that of the entity whose own table it is.
  fn agree(&mut self, list: ListTable, n: u32, at: Option<Steps>, with: Span) -> Done {
    let engine = self.set.engine;
    let is_a_view = |n: u32| self.table(n).is_view();
    let are_tables = !is_a_view(list.of) && !is_a_view(n);
    let mut differ = Vec::new_in(self.alloc());
    for one in self.set.columns(list.columns) {
      for other in self.set.columns(with) {
        let has_one_name = engine
          .order(self.read(one.name)?, self.read(other.name)?)
          .is_eq();
        let is_one = (one.role, one.at) == (other.role, other.at);
        if !has_one_name && (at.is_none() || !is_one) {
          continue;
        }
        // a row of the entity may be nobody's element
        let may_be_null = at.is_none() && matches!(one.role, Role::Parent | Role::Position);
        let is_right = (at.is_none() || (has_one_name && is_one))
          && one.form.storage() == other.form.storage()
          && (one.nullable == other.nullable || may_be_null)
          && (!are_tables
            || (one.checked, one.values_checked) == (other.checked, other.values_checked)
              && (!one.values_checked || one.form.is_checked_like(&other.form)));
        if !is_right {
          let here = self.place(list.of, way(Some(list.at), one));
          let there = self.place(n, way(at, other));
          let is_told = |f: &Fault| matches!(f, Fault::Disagree(f) if f.place() == here);
          // a word that one side owes is told by itself, and may be all that parts them
          let is_owed = |n: u32, place| {
            let is_it = |f: &Fault| matches!(f, Fault::Unsaid(f) if f.place() == place);
            at.is_some() && self.faults.has(n, is_it)
          };
          if !self.faults.has(list.of, is_told) && !is_owed(list.of, here) && !is_owed(n, there) {
            differ.give(DisagreeFault::new(here, there))?
          }
          break;
        }
      }
    }
    let mut all = differ.into_iter().map(Fault::Disagree);
    all.try_for_each(|fault| self.tell(list.of, fault))
  }

  /// The names of the columns of one mapping, and of those of its collections' tables.
  pub(super) fn same_columns(&mut self, n: u32) -> Done {
    let mapped = self.set.tables[n as usize];
    self.distinct(n, None, mapped.columns)?;
    for i in mapped.lists.range() {
      let list = self.set.lists[i];
      self.distinct(n, Some(list.at), list.columns)?
    }
    Ok(())
  }

  fn distinct(&mut self, n: u32, list: Option<Steps>, among: Span) -> Done {
    let engine = self.set.engine;
    let mut all = Vec::new_in(self.alloc());
    all.room(among.range().len())?;
    let mut alike = Vec::new_in(self.alloc());

    let (made, columns) = (self.names.as_str()?, self.set.columns(among));
    let name = |i: &usize| columns[*i].name.read(made);
    all.extend(0..columns.len());
    all.sort_unstable_by(|a, b| engine.order(name(a), name(b)).then(a.cmp(b)));
    for run in all.chunk_by(|a, b| engine.order(name(a), name(b)).is_eq()) {
      (run[1..].iter()).try_for_each(|i| alike.give((run[0], *i, Word::Column)))?
    }
    // one that stands for two is told once
    all.dedup_by(|a, b| engine.order(name(a), name(b)).is_eq());
    all.retain(|i| columns[*i].checked || columns[*i].values_checked);
    all.sort_unstable_by_key(|i| (hash(name(i)), *i));
    for run in all.chunk_by(|a, b| hash(name(a)) == hash(name(b))) {
      for (place, i) in run.iter().enumerate() {
        let before = run[..place].iter().find(|b| is_level(name(b), name(i)));
        if let Some(before) = before {
          alike.give((*before, *i, Word::Unchecked))?
        }
      }
    }
    for (a, b, what) in alike {
      let columns = self.set.columns(among);
      let (one, other) = (&columns[b], &columns[a]);
      let place = self.place(n, way(list, one));
      // a part of the key is known by its own name, and the first says of which table it is told
      let list = list.filter(|_| !other.role.is_parent());
      let other = self.field(n, way(list, other));
      let fault = match what {
        Word::Column => Fault::SameColumn(SameColumnFault::new(place, other)),
        _ => Fault::SameCheck(SameCheckFault::new(place, other)),
      };
      self.tell(n, fault)?
    }
    Ok(())
  }
}

/// The way from the entity to what a column holds, or to the collection if no element has it.
fn way(list: Option<Steps>, column: &Column) -> Steps {
  match (list, column.role) {
    (Some(list), Role::Parent | Role::Position) => list,
    _ => whole(list, column.at),
  }
}
