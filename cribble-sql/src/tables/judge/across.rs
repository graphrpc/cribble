//! What no mapping can know by itself: how the tables of one entity stand to one another, and where
//! a relation leads.
use super::{Done, Judge, inside, leaves, leaves_of};
use crate::{
  Fault, Lies, Word,
  elements::RawElements,
  fault::{
    LackedFault, NoTableFault, OfViewFault, SharedFault, UnknownFault, UnlikeFault, UnsaidFault,
    WhichTableFault,
  },
  index::RawIndex,
  tables::{Column, Label, ListTable, Span},
  words::{Said, order, whole},
};
use cribble::{
  Limit, Meta, NullOrder, OutOfMemory, RawSortKey, Rejection, Steps,
  plan::{Order, Reach, Room},
};
use std::{alloc::Allocator, vec::Vec};

/// Where the members of one side of a relation lie: a mapping, and the collection in it, if they are
/// in its elements.
#[derive(Clone, Copy)]
struct Side {
  table: u32,
  list: Option<Steps>,
}

impl Side {
  /// The way to a member, from the entity.
  fn whole(self, at: Steps) -> Steps {
    whole(self.list, at)
  }
}

impl<'s, A: Allocator + Clone> Judge<'s, A> {
  /// Each other mapping of the entity.
  fn others(&self, n: u32) -> impl Iterator<Item = u32> + use<'s, A> {
    let (of, said) = (self.table(n).of(), self.said);
    let all = (0..)
      .zip(said)
      .filter(move |(m, t)| *m != n && t.of() == of);
    all.map(|(m, _)| m)
  }

  /// What another mapping of the entity says by hand, and this one leaves to the default. One that is
  /// like another owes nothing, and is owed nothing: what it says is about itself.
  pub(super) fn silence(&mut self, n: u32) -> Done {
    let table = self.table(n);
    if table.like().is_some() {
      return self.shared(n);
    }
    let is_owed = |said: &Said| matches!(said.word(), Word::Column | Word::Stored);
    for m in self.others(n) {
      let other = self.table(m);
      if other.like().is_some() {
        continue;
      }
      for (at, said) in other.words().iter().filter(|(_, said)| is_owed(said)) {
        let is_said = table.words().find(at, said.word()).is_some();
        if !is_said && !table.words().lack(at) {
          self.unsaid(n, m, at, said.word())?
        }
      }
      for (list, elements) in other.elements() {
        let own = table.elements_of(*list);
        let is_lacked = |at| own.is_some_and(|own| own.words().lack(at));
        if table.words().lack(*list) {
          continue;
        }
        for word in elements.names() {
          if !own.is_some_and(|own| own.names().any(|said| said == word)) {
            self.unsaid(n, m, *list, word)?
          }
        }
        for (at, said) in elements.words().iter().filter(|(_, said)| is_owed(said)) {
          let is_said = own.is_some_and(|own| own.words().find(at, said.word()).is_some());
          if !is_said && !is_lacked(at) {
            self.unsaid(n, m, whole(Some(*list), at), said.word())?
          }
        }
      }
    }
    self.shared(n)
  }

  /// Once for each word, however many say it.
  fn unsaid(&mut self, n: u32, m: u32, at: Steps, word: Word) -> Done {
    let place = self.place(n, at);
    let is_this =
      |f: &Fault| matches!(f, Fault::Unsaid(f) if f.place() == place && f.word() == word);
    if self.faults.has(n, is_this) {
      return Ok(());
    }
    let other = self.table(m).name();
    self.tell(n, Fault::Unsaid(UnsaidFault::new(place, word, other)))
  }

  /// The elements of a collection lie by the name that is there by default, and those of another
  /// table lie there too. Each of the two is told, but for one that says that name by hand. A view
  /// is told if two have it by default: whose elements it shows, nobody says.
  fn shared(&mut self, n: u32) -> Done {
    let is_view = self.table(n).is_view();
    if self.unknown_like(n).is_some() {
      return Ok(());
    }
    for i in self.set.tables[n as usize].lists.range() {
      let (list, made) = (self.set.lists[i], self.names.as_str()?);
      if !list.name.is_made() || self.owner(&list, made) != n || self.owes_table(n, list.at) {
        continue;
      }
      let owner = |m: u32| {
        let there = self.set.list(&self.set.tables[m as usize], list.at)?;
        let is_here = self.is_one_table(there, &list, made) && (there.name.is_made() || !is_view);
        if !is_here || self.unknown_like(m).is_some() {
          return None;
        }
        let owner = self.owner(there, made);
        // whether it owes a name is asked last: that goes through every mapping
        let is_owner = !self.table(owner).is_view() && !self.owes_table(owner, list.at);
        is_owner.then_some(owner)
      };
      let mut others = self.others(n).filter_map(owner).filter(|m| *m != n);
      let Some(other) = others.next() else {
        continue;
      };
      if !is_view || others.any(|m| m != other) {
        let other = self.table(other).name();
        let fault = SharedFault::new(self.place(n, list.at), other);
        self.tell(n, Fault::Shared(fault))?
      }
    }
    Ok(())
  }

  /// The mapping whose elements a collection's table has: the one that this is like, if the two have
  /// them in one table, or else this one. A table that is like a view has them by itself.
  fn owner(&self, list: &ListTable, made: &str) -> u32 {
    let is_owner = |m: &u32| {
      let there = self.set.list(&self.set.tables[*m as usize], list.at);
      there.is_some_and(|there| self.is_one_table(there, list, made))
        && (!self.table(*m).is_view() || self.table(list.of).is_view())
    };
    self.like(list.of).filter(is_owner).unwrap_or(list.of)
  }

  fn is_one_table(&self, a: &ListTable, b: &ListTable, made: &str) -> bool {
    let engine = self.set.engine;
    let order = engine.order_tables((a.part, a.name.read(made)), (b.part, b.name.read(made)));
    order.is_eq()
  }

  /// Whether another mapping names the table of a collection, and this one is told that it has to.
  fn owes_table(&self, n: u32, at: Steps) -> bool {
    let names = |m: u32| {
      let own = self.table(m).elements_of(at);
      self.table(m).like().is_none() && own.is_some_and(|own| own.table().is_some())
    };
    self.table(n).like().is_none() && !names(n) && self.others(n).any(names)
  }

  /// Where each relation of one mapping leads, and whether what it compares lies alike.
  pub(super) fn relations(&mut self, n: u32) -> Done {
    let table = self.table(n);
    for i in self.set.tables[n as usize].ends.range() {
      let at = self.set.ends[i].at;
      let Ok(reach) = Reach::new(table.of(), at) else {
        continue;
      };
      let says = |word| table.words().find(at, word).is_some();
      let (is_enforced, is_unindexed) = (says(Word::Enforced), says(Word::Unindexed));
      let Some(to) = self.end(n, at, reach.far())? else {
        continue;
      };
      let end = &mut self.set.ends[i];
      end.to = to;
      end.enforced = is_enforced;
      end.unindexed = is_unindexed;
      let is_back = reach.raw().is_back();
      let (holds, named) = if is_back { (to, n) } else { (n, to) };
      let holds = Side {
        table: holds,
        list: reach.list(),
      };
      let named = Side {
        table: named,
        list: None,
      };
      self.compared(n, at, &reach, holds, named)?;
      // of a view these words are told already
      if table.is_view() {
        continue;
      }
      let place = self.place(n, at);
      if is_enforced && !self.can_be_enforced(&reach, holds, named)? {
        self.tell(n, Fault::Unenforceable(place))?
      }
      if is_unindexed {
        let is_by_key = self.names_a_key(&reach, holds, named)? == Some(0);
        let looked_up = if is_back || is_by_key { holds } else { named };
        if self.is_in_a_view(looked_up)? {
          self.tell(n, Fault::OfView(OfViewFault::new(place, Word::Unindexed)))?
        }
      }
    }
    Ok(())
  }

  /// The mapping that has the rows to which a relation leads.
  fn end(&mut self, n: u32, at: Steps, to: &'static Meta) -> Done<Option<u32>> {
    let place = self.place(n, at);
    let is_right = |m: &u32| self.table(*m).of() == to;
    if let Some(Said::Reads(name)) = self.table(n).words().find(at, Word::Reads) {
      let found = self.find(name).filter(is_right);
      if found.is_none() {
        let unknown = UnknownFault::new(place, Word::Reads, name);
        self.tell(n, Fault::Unknown(unknown))?
      }
      return Ok(found);
    }
    let mut all = (0..self.set.tables.len() as u32).filter(is_right);
    let (first, more) = (all.next(), all.next().is_some());
    if first.is_none() {
      let no_table = NoTableFault::new(place, to);
      self.tell(n, Fault::NoTable(no_table))?
    } else if more {
      let which = WhichTableFault::new(place, to);
      self.tell(n, Fault::WhichTable(which))?
    }
    Ok(first.filter(|_| !more))
  }

  /// The column of a member, if there is one.
  fn column(&self, side: Side, at: Steps) -> Option<&Column> {
    let table = &self.set.tables[side.table as usize];
    let among = match side.list {
      Some(list) => self.set.list(table, list)?.own,
      None => table.columns,
    };
    self.set.column(among, at)
  }

  /// Whether a mapping has no column for a member, and that was not told in other words.
  fn lacks(&self, side: Side, at: Steps) -> bool {
    let member = self.field(side.table, side.whole(at));
    let is_told = |fault: &Fault| fault.takes_column(member);
    self.column(side, at).is_none() && !self.faults.has(side.table, is_told)
  }

  /// A relation compares these members, each with its other: all have to be there, and to lie alike.
  fn compared(&mut self, n: u32, at: Steps, reach: &Reach, holds: Side, named: Side) -> Done {
    // how the members lie in one of them is not known
    if [holds, named]
      .iter()
      .any(|side| self.unknown_like(side.table).is_some())
    {
      return Ok(());
    }
    let relation = self.field(n, at);
    for (leaf, other) in self.pairs(reach, holds, named)? {
      let mut both = [(holds, leaf), (named, other)].into_iter();
      if let Some((side, leaf)) = both.find(|(side, leaf)| self.lacks(*side, *leaf)) {
        let place = self.place(side.table, side.whole(leaf));
        let lacked = LackedFault::new(place, Word::Lacks, Some(relation));
        self.tell(n, Fault::Lacked(lacked))?;
        continue;
      }
      let (Some(a), Some(b)) = (self.column(holds, leaf), self.column(named, other)) else {
        continue;
      };
      let (a, b) = (a.form.storage(), b.form.storage());
      if a == b {
        continue;
      }
      let lies = |side: Side, at, form| Lies::new(self.field(side.table, side.whole(at)), form);
      let (mine, its) = (lies(holds, leaf, a), lies(named, other, b));
      let unlike = UnlikeFault::new(self.place(n, at), mine, its);
      self.tell(n, Fault::Unlike(unlike))?
    }
    Ok(())
  }

  /// The values that a relation compares, each with its other, and each two of them once.
  fn pairs(&self, reach: &Reach, holds: Side, named: Side) -> Done<Vec<(Steps, Steps), A>> {
    let mut all = Vec::new_in(self.alloc());
    for (mine, its) in reach.held().zip(reach.named()) {
      let inside = |side: Side, at| inside(self.table(side.table).of(), side.list, at);
      let mut there = Vec::new_in(self.alloc());
      leaves(inside(named, its), its, &mut |leaf| there.give(leaf))?;
      let mut its = there.into_iter();
      leaves(inside(holds, mine), mine, &mut |leaf| match its.next() {
        Some(other) if !all.contains(&(leaf, other)) => all.give((leaf, other)),
        _ => Ok(()),
      })?
    }
    Ok(all)
  }

  /// Whether a database can hold a reference to what it says: it lies in a table, and names the key
  /// or a `unique` of a table beside its own.
  fn can_be_enforced(&self, reach: &Reach, holds: Side, named: Side) -> Done<bool> {
    let to = self.table(named.table);
    let mapped = &self.set.tables[holds.table as usize];
    let list = holds.list.and_then(|list| self.set.list(mapped, list));
    let part = list.map_or(mapped.name.part(), |list| list.part);
    let is_beside = self.set.engine.order_parts(part, to.name().part()).is_eq();
    if reach.raw().is_back() || to.is_view() || !is_beside || self.is_in_a_view(holds)? {
      return Ok(false);
    }
    Ok(self.names_a_key(reach, holds, named)?.is_some())
  }

  /// Which key of its other end a relation names, all of it, each member once and by another of its
  /// own. The first is the entity's key, and behind it stand those that are `unique`.
  fn names_a_key(&self, reach: &Reach, holds: Side, named: Side) -> Done<Option<usize>> {
    let pairs = self.pairs(reach, holds, named)?;
    let (mut mine, mut its) = (Vec::new_in(self.alloc()), Vec::new_in(self.alloc()));
    (pairs.iter()).try_for_each(|(one, other)| mine.give(*one).and_then(|()| its.give(*other)))?;
    [&mut mine, &mut its].into_iter().for_each(once);
    if mine.len() < pairs.len() || its.len() < pairs.len() {
      return Ok(None);
    }
    let to = self.table(named.table).of();
    for (n, set) in [to.key()]
      .into_iter()
      .chain(to.unique().iter().copied())
      .enumerate()
    {
      let mut all = Vec::new_in(self.alloc());
      leaves_of(to, set, &mut |leaf| all.give(leaf))?;
      once(&mut all);
      if all == its {
        return Ok(Some(n));
      }
    }
    Ok(None)
  }

  /// Whether one side of a relation lies in a view. Of a collection's elements their own mapping says
  /// it, if the set has one, and else every mapping that has them there.
  fn is_in_a_view(&self, side: Side) -> Done<bool> {
    let mapped = &self.set.tables[side.table as usize];
    let Some(list) = side.list.and_then(|list| self.set.list(mapped, list)) else {
      return Ok(self.table(side.table).is_view());
    };
    if let Label::Stated(name) = list.name
      && let Some(n) = self.mapped((list.part, name))
    {
      return Ok(self.table(n).is_view());
    }
    let made = self.names.as_str()?;
    let mut there = self.set.lists.iter();
    Ok(there.all(|other| !self.is_one_table(other, list, made) || self.table(other.of).is_view()))
  }

  /// The indexes that a mapping declares, for its rows and for the elements of its collections.
  pub(super) fn indexes(&mut self, n: u32) -> Done {
    let table = self.table(n);
    let row = Side {
      table: n,
      list: None,
    };
    self.set.tables[n as usize].indexes = self.declared(row, table.indexes())?;
    for i in self.set.tables[n as usize].lists.range() {
      let at = self.set.lists[i].at;
      let side = Side {
        table: n,
        list: Some(at),
      };
      let own = table.elements_of(at).map(RawElements::indexes);
      self.set.lists[i].indexes = self.declared(side, own.unwrap_or_default())?
    }
    Ok(())
  }

  fn declared(&mut self, side: Side, all: &[RawIndex]) -> Done<Span> {
    let from = self.set.indexes.len();
    for index in all {
      if index.is_long() || self.has_long_order(side, index)? {
        let place = self.place(side.table, side.whole(Steps::NONE));
        self.tell(side.table, Fault::LongIndex(place))?
      }
      for at in index.members() {
        // of another table's member no index can be made, and this one lacks that too
        if self.lacks(side, at) {
          let place = self.place(side.table, side.whole(at));
          let lacked = LackedFault::new(place, Word::Index, None);
          self.tell(side.table, Fault::Lacked(lacked))?
        }
      }
      for key in index.keys() {
        let why = self.refusal(side, [key])?;
        // a limit that is passed is told in other words
        if why.is_some_and(|why| !why.is_limit()) {
          let place = self.place(side.table, side.whole(key.at()));
          self.tell(side.table, Fault::Unsortable(place))?
        }
      }
      self.set.indexes.give(*index)?
    }
    Span::behind(from, self.set.indexes.len())
  }

  /// Whether the entity's key makes the order of an index longer than one can be.
  fn has_long_order(&self, side: Side, index: &RawIndex) -> Done<bool> {
    if side.list.is_some() {
      return Ok(false);
    }
    let why = self.refusal(side, index.keys())?;
    Ok(matches!(why, Some(Rejection::Limit(over)) if over.which() == Limit::SortKeys))
  }

  /// Why no query may sort by these keys, wherever the settings put nulls. An element that is one
  /// value is pinned by each of its indexes, which leaves nothing of a key.
  fn refusal(
    &self,
    side: Side,
    keys: impl IntoIterator<Item = RawSortKey>,
  ) -> Done<Option<Rejection>> {
    let Some(of) = inside(self.table(side.table).of(), side.list, Steps::NONE) else {
      return Ok(None);
    };
    let mut links = Vec::new_in(self.alloc());
    match Order::resolve(of, keys, NullOrder::Smallest, &mut links) {
      Err(Rejection::OutOfMemory) => Err(OutOfMemory),
      order => Ok(order.err()),
    }
  }
}

/// In their order, and each of them once.
fn once<A: Allocator>(all: &mut Vec<Steps, A>) {
  all.sort_unstable_by(order);
  all.dedup()
}
