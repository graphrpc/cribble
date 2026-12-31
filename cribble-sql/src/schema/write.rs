//! What a set of mappings needs, as the lines of a schema. What has one name is one table, however
//! many mappings tell of it.
use super::{
  NeedsError,
  line::{Held, Index, Keys, Line, Shown, Spelled, VERSION, Way, earlier, listed, path},
};
use crate::{
  dialect::Engine,
  form::{Text, as_stored, is_checked},
  index::RawIndex,
  tables::{Column, End, ListTable, Mapped, Role, Set, Span, inside, leaves, member},
  words::whole,
};
use core::{
  cmp::Reverse,
  fmt::{self, Write as _},
  iter,
  ops::Range,
  ptr,
};
use cribble::{
  EnumMeta, FieldPath, MemberMeta, Meta, NullOrder, NullPlace, Rejection, Settings, Steps,
  enums::EnumValue,
  plan::{Order, Reach, Room},
};
use packvec::Utf8BytesMut;
use std::{alloc::Allocator, vec::Vec};

type Done<T = ()> = Result<T, NeedsError>;

/// What one mapping tells of a table: it has the rows of its entity there, or the elements of one of
/// their collections.
#[derive(Clone, Copy)]
struct Side<'s> {
  table: &'s Mapped,
  list: Option<&'s ListTable>,
}

impl<'s> Side<'s> {
  fn name<A: Allocator>(self, set: &'s Set<A>) -> (Option<&'s str>, &'s str) {
    match self.list {
      Some(list) => (list.part(), set.name(list.name())),
      None => self.table.name().both(),
    }
  }

  /// Of several the first gives the words: whoever has the rows, and of a table before of a view.
  fn rank(self) -> (bool, bool) {
    (self.list.is_some(), self.table.is_view())
  }

  /// The columns of its members, without those that say whose an element is.
  fn own(self) -> Span {
    self.list.map_or(self.table.columns(), ListTable::own)
  }

  /// The way from the entity.
  fn whole(self, at: Steps) -> Steps {
    whole(self.list.map(ListTable::at), at)
  }

  /// What is in one of its members, if that is a composite.
  fn inside(self, at: Steps) -> Option<&'static Meta> {
    inside(self.table.of(), self.list.map(ListTable::at), at)
  }
}

/// What has one name in the database.
struct Section<'s> {
  name: (Option<&'s str>, &'s str),
  /// Who has the rows of an entity there.
  rows: Option<Side<'s>>,
  /// Who has elements there: the first of them. The others have those of the same collection.
  list: Option<Side<'s>>,
  view: bool,
  /// Its columns, among all.
  columns: Range<usize>,
}

/// A column, as both sides tell of it.
#[derive(Clone, Copy)]
struct Both<'s> {
  /// Whose name and form are written.
  first: &'s Column,
  row: Option<&'s Column>,
  element: Option<&'s Column>,
}

/// A key of an index. Its nulls stand there, if it has any.
#[derive(Clone, Copy)]
struct Key<'s> {
  column: &'s Column,
  descending: bool,
  nulls: NullPlace,
}

/// The lines behind the columns of a table, in their order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
  Key,
  Unique,
  Index,
  Reference,
}

impl Kind {
  fn word(self) -> &'static str {
    match self {
      Self::Key => "key",
      Self::Unique => "unique",
      Self::Index => "index",
      Self::Reference => "reference",
    }
  }
}

/// One of those lines.
struct Want {
  section: usize,
  kind: Kind,
  /// How many columns it has, and how many of them an index pins.
  columns: usize,
  pins: usize,
  line: Range<usize>,
}

/// All of them, as they come. Some come twice, and one can make another needless.
struct Wants<A: Allocator> {
  all: Vec<Want, A>,
  text: Text<A>,
}

impl<A: Allocator + Clone> Wants<A> {
  fn add(
    &mut self,
    section: usize,
    kind: Kind,
    [columns, pins]: [usize; 2],
    line: impl fmt::Display,
  ) -> Done {
    let from = self.text.as_str()?.len();
    write!(self.text, "  {} {line}", kind.word()).map_err(no_room)?;
    self.all.give(Want {
      section,
      kind,
      columns,
      pins,
      line: from..self.text.as_str()?.len(),
    })?;
    Ok(())
  }
}

fn no_room(_: fmt::Error) -> NeedsError {
  NeedsError::OutOfMemory
}

/// The text of what a set needs.
pub(super) fn write<A: Allocator + Clone>(
  set: &Set<A>,
  settings: &Settings,
) -> Done<Utf8BytesMut<A>> {
  let alloc = || set.allocator().clone();
  let mut all = Sections {
    set,
    nulls: settings.null_order(),
    all: Vec::new_in(alloc()),
    columns: Vec::new_in(alloc()),
  };
  let mut wants = Wants {
    all: Vec::new_in(alloc()),
    text: Text::new_in(alloc()),
  };
  all.find()?;
  for section in 0..all.all.len() {
    all.key(section, &mut wants)?
  }
  // a mapping of a view asks for nothing but its columns
  for table in set.tables().iter().filter(|table| !table.is_view()) {
    all.wants(table, &mut wants)?
  }
  all.text(&mut wants)
}

/// Everything that the mappings of a set tell of, in the order of its names as the database reads
/// them.
struct Sections<'s, A: Allocator> {
  set: &'s Set<A>,
  nulls: NullOrder,
  all: Vec<Section<'s>, A>,
  /// The columns of each stand together, in the same order.
  columns: Vec<Both<'s>, A>,
}

impl<'s, A: Allocator + Clone> Sections<'s, A> {
  fn vec<T>(&self) -> Vec<T, A> {
    Vec::new_in(self.set.allocator().clone())
  }

  fn engine(&self) -> Engine {
    self.set.engine()
  }

  fn name(&self, column: &Column) -> &'s str {
    self.set.name(column.name())
  }

  /// Which mapping was added first makes no difference.
  fn find(&mut self) -> Done {
    let (set, engine) = (self.set, self.engine());
    let mut sides = self.vec();
    for table in set.tables() {
      let lists = set.lists(table.lists()).iter().map(Some);
      for list in iter::once(None).chain(lists) {
        sides.give(Side { table, list })?
      }
    }
    sides.sort_unstable_by(|a, b| {
      let names = (a.name(set), b.name(set));
      let by_name = engine.order_tables(names.0, names.1);
      by_name.then_with(|| (a.rank(), names.0).cmp(&(b.rank(), names.1)))
    });
    let is_one = |a: &Side<'s>, b: &Side<'s>| {
      let order = engine.order_tables(a.name(set), b.name(set));
      order.is_eq()
    };
    for sides in sides.chunk_by(is_one) {
      let from = self.columns.len();
      self.columns(sides)?;
      let (first, columns) = (sides[0], from..self.columns.len());
      self.all.give(Section {
        name: first.name(set),
        rows: first.list.is_none().then_some(first),
        list: sides.iter().find(|side| side.list.is_some()).copied(),
        view: first.table.is_view(),
        columns,
      })?
    }
    Ok(())
  }

  /// The columns of what these tell of.
  fn columns(&mut self, sides: &[Side<'s>]) -> Done {
    let engine = self.engine();
    let mut all = self.vec();
    for side in sides {
      let span = side.list.map_or(side.table.columns(), ListTable::columns);
      for column in self.set.columns(span) {
        all.give((side.rank(), self.name(column), column))?
      }
    }
    all.sort_unstable_by(|a, b| {
      let by_name = engine.order(a.1, b.1);
      by_name.then_with(|| (a.0, a.1).cmp(&(b.0, b.1)))
    });
    for same in all.chunk_by(|a, b| engine.order(a.1, b.1).is_eq()) {
      let of = |is_list: bool| {
        let found = same.iter().find(|(rank, ..)| rank.0 == is_list);
        found.map(|(.., column)| *column)
      };
      self.columns.give(Both {
        first: same[0].2,
        row: of(false),
        element: of(true),
      })?
    }
    Ok(())
  }

  /// The table that a side tells of. Of a view nothing is wanted.
  fn table(&self, side: Side<'s>) -> Option<usize> {
    let (engine, name) = (self.engine(), side.name(self.set));
    let order = |section: &Section<'s>| engine.order_tables(section.name, name);
    let found = self.all.binary_search_by(order).ok();
    found.filter(|section| !self.all[*section].view)
  }

  /// A column of that table, as both sides tell of it.
  fn both(&self, section: usize, column: &Column) -> Option<&Both<'s>> {
    let (engine, name) = (self.engine(), self.name(column));
    let all = &self.columns[self.all[section].columns.clone()];
    let order = |both: &Both<'s>| engine.order(self.name(both.first), name);
    all.binary_search_by(order).ok().map(|n| &all[n])
  }

  /// In the table of an entity a row may be nobody's element.
  fn is_nullable(&self, section: &Section<'s>, both: &Both<'s>) -> bool {
    both.first.is_nullable() || (section.rows.is_some() && both.row.is_none())
  }

  /// The columns of those members, in their order, and of a composite those of its parts but for what
  /// follows from others. `None`: one of them is not there.
  fn over(
    &self,
    side: Side<'s>,
    members: impl IntoIterator<Item = Steps>,
  ) -> Done<Option<Vec<&'s Column, A>>> {
    let (mut all, mut is_whole) = (self.vec(), true);
    for at in members {
      leaves(side.inside(at), at, &mut |leaf| {
        let column = self.set.column(side.own(), leaf);
        is_whole &= column.is_some();
        column.map_or(Ok(()), |column| all.give(column))
      })?
    }
    Ok(is_whole.then_some(all))
  }

  /// The columns of an element's table that say whose it is, and where it stands.
  fn place(&self, list: &ListTable, role: Role) -> impl Iterator<Item = &'s Column> + Clone {
    let columns = self.set.columns(list.columns()).iter();
    columns.filter(move |column| column.role() == role)
  }

  /// The entity's own key where its rows lie. Else that of the elements: whose they are, and then the
  /// place in a list, or in a set all of which an element consists.
  fn key(&self, section: usize, wants: &mut Wants<A>) -> Done {
    let here = &self.all[section];
    let list = here.list.and_then(|side| Some((side, side.list?)));
    let columns = match (here.rows, list) {
      _ if here.view => None,
      (Some(side), _) => self.over(side, side.table.of().key().iter().copied())?,
      (None, Some((side, list))) => {
        let mut all = self.vec();
        let is_place = |column: &&Column| matches!(column.role(), Role::Parent | Role::Position);
        let mut place = self.set.columns(list.columns()).iter().filter(is_place);
        place.try_for_each(|column| all.give(column))?;
        if list.is_set() {
          let element = self.over(side, [Steps::NONE])?;
          let mut element = element.iter().flatten();
          element.try_for_each(|column| all.give(column))?
        }
        Some(all)
      }
      _ => None,
    };
    match columns {
      Some(columns) => self.index(section, Kind::Key, &columns, &[], wants),
      None => Ok(()),
    }
  }

  /// Its name, as that table's own line has it.
  fn spelled(&self, section: usize, column: &Column) -> &'s str {
    let both = self.both(section, column);
    self.name(both.map_or(column, |both| both.first))
  }

  /// All that one table asks for beside its columns and its key, of itself and of others.
  fn wants(&self, table: &'s Mapped, wants: &mut Wants<A>) -> Done {
    let (set, side) = (self.set, Side { table, list: None });
    if let Some(section) = self.table(side) {
      for unique in table.of().unique() {
        // one over a member that this table lacks goes with it
        if let Some(columns) = self.over(side, unique.iter().copied())? {
          self.index(section, Kind::Unique, &columns, &[], wants)?
        }
      }
    }
    for index in set.indexes(table.indexes()) {
      self.declared(side, index, wants)?
    }
    for end in set.ends(table.ends()) {
      self.relation(table, end, wants)?
    }
    for list in set.lists(table.lists()) {
      self.elements(table, list, wants)?
    }
    Ok(())
  }

  /// An index that a mapping declares. Its order goes on as that of a page does: by the key, and
  /// where elements lie by the key of the row that has them.
  fn declared(&self, side: Side<'s>, index: &RawIndex, wants: &mut Wants<A>) -> Done {
    let of = side.table.of();
    let pins = self.over(side, index.pins().iter().copied())?;
    let (Some(section), Some(pins)) = (self.table(side), pins) else {
      return Ok(());
    };
    let mut keys = self.vec::<Key<'s>>();
    if let Some(list) = side.list {
      let mut descending = false;
      for key in index.keys() {
        let Some(column) = self.set.column(list.own(), key.at()) else {
          continue;
        };
        // the last word on the way from the collection
        let way = side.inside(Steps::NONE).map(|of| Way(of, key.at()));
        let way = way.iter().flat_map(Way::members);
        let way = member(of, list.at()).into_iter().chain(way);
        let said = way.filter_map(MemberMeta::nulls).last();
        let nulls = key.nulls().or(said).or(self.nulls_in(key.is_descending()));
        let nulls = nulls.or((!column.is_nullable()).then_some(NullPlace::First));
        let owed = || NeedsError::Nulls(FieldPath::new(of, side.whole(key.at())));
        let nulls = nulls.ok_or_else(owed)?;
        // one that stands there already is asked the same, and adds nothing
        if !keys.iter().any(|known| ptr::eq(known.column, column)) {
          descending = key.is_descending();
          keys.give(Key {
            column,
            descending,
            nulls,
          })?
        }
      }
      for column in self.place(list, Role::Parent) {
        keys.give(self.behind(column, descending))?
      }
    } else {
      let mut links = self.vec();
      let order = Order::resolve(of, index.keys(), self.nulls, &mut links);
      let order = order.map_err(|why| match why {
        Rejection::OutOfMemory => NeedsError::OutOfMemory,
        Rejection::UnsaidNulls(why) => NeedsError::Nulls(why.field()),
        why => NeedsError::Refused(why),
      })?;
      for key in order.keys() {
        if let Some(column) = self.set.column(side.own(), key.member().at()) {
          keys.give(Key {
            column,
            descending: key.is_descending(),
            nulls: key.nulls(),
          })?
        }
      }
    }
    self.index(section, Kind::Index, &pins, &keys, wants)
  }

  /// A key that nobody wrote. It has nulls only where an entity's table has elements as well, in the
  /// rows that are none.
  fn behind(&self, column: &'s Column, descending: bool) -> Key<'s> {
    let nulls = self.nulls_in(descending);
    Key {
      column,
      descending,
      nulls: nulls.unwrap_or(NullPlace::First),
    }
  }

  /// Where the settings put the nulls of an order.
  fn nulls_in(&self, descending: bool) -> Option<NullPlace> {
    let places = self.nulls.places()?;
    Some(places[usize::from(descending)])
  }

  /// The other end of a relation is looked up by the columns that hold it, or for two that only have
  /// something in common by those of the far side.
  fn relation(&self, table: &'s Mapped, end: &End, wants: &mut Wants<A>) -> Done {
    let far = self.set.tables().get(end.to() as usize);
    let (Ok(reach), Some(far)) = (Reach::new(table.of(), end.at()), far) else {
      return Ok(());
    };
    let is_back = reach.raw().is_back();
    let (holder, named) = if is_back { (far, table) } else { (table, far) };
    let list = match reach.list().map(|at| self.set.list(holder, at)) {
      // the elements that hold it are not there
      Some(None) => return Ok(()),
      list => list.flatten(),
    };
    let holds = Side {
      table: holder,
      list,
    };
    let named = Side {
      table: named,
      list: None,
    };
    let (mine, its) = (
      self.over(holds, reach.held())?,
      self.over(named, reach.named())?,
    );
    let key = self.over(named, named.table.of().key().iter().copied())?;
    let (Some(mut mine), Some(mut its), Some(key)) = (mine, its, key) else {
      return Ok(());
    };
    // two of its pairs can have two columns in common, and then say one thing of them
    let is_one = |(a, b): (&&Column, &&Column)| ptr::eq(*a, *b);
    for n in (1..mine.len().min(its.len())).rev() {
      let mut before = (0..n).map(|m| is_one((&mine[m], &mine[n])) && is_one((&its[m], &its[n])));
      if before.any(|is_there| is_there) {
        mine.remove(n);
        its.remove(n);
      }
    }
    let is_in = |all: &[&Column], one: &&Column| all.iter().any(|other| is_one((other, one)));
    let are_apart = |all: &[&Column]| (1..all.len()).all(|n| !is_in(&all[..n], &all[n]));
    let is_key = key.iter().all(|one| is_in(&its, one)) && its.iter().all(|one| is_in(&key, one));
    let is_reference =
      are_apart(&mine) && are_apart(&its) && (is_key || end.is_enforced()) && !is_back;
    if let Some(section) = self.table(holds)
      && is_reference
    {
      let line = fmt::from_fn(|f| {
        let (part, name) = named.name(self.set);
        let mine = mine.iter().map(|column| self.spelled(section, column));
        write!(f, "{} to {} ", listed(mine), path(part, name))?;
        write!(f, "{}", listed(its.iter().map(|column| self.name(column))))?;
        f.write_str(if end.is_enforced() { " enforced" } else { "" })
      });
      wants.add(section, Kind::Reference, [0; 2], line)?
    }
    let (side, columns) = if is_back || is_reference {
      (holds, mine)
    } else {
      (named, its)
    };
    match self.table(side) {
      Some(section) if !end.is_unindexed() => {
        self.index(section, Kind::Index, &columns, &[], wants)
      }
      _ => Ok(()),
    }
  }

  /// What a collection asks of the table that has its elements.
  fn elements(&self, table: &'s Mapped, list: &'s ListTable, wants: &mut Wants<A>) -> Done {
    let side = Side {
      table,
      list: Some(list),
    };
    let (mut parent, mut keys) = (self.vec(), self.vec());
    for column in self.place(list, Role::Parent) {
      parent.give(column)?;
      keys.give(self.behind(column, false))?
    }
    if let Some(section) = self.table(side) {
      // there the key is another one, which does not begin with whose they are
      if let Some(rows) = self.all[section].rows {
        let mut place = self.vec();
        if list.is_set() {
          for column in self.over(side, [Steps::NONE])?.iter().flatten() {
            place.give(self.behind(column, false))?
          }
        } else {
          for column in self.place(list, Role::Position) {
            place.give(self.behind(column, false))?
          }
        }
        let (kind, order) = match self.is_told(section, rows, &parent, &place)? {
          false => (Kind::Unique, &place[..]),
          // those of a set stand in no order
          true if list.is_set() => (Kind::Index, &[][..]),
          true => (Kind::Index, &place[..]),
        };
        self.index(section, kind, &parent, order, wants)?
      }
      let value = self.set.column(list.own(), Steps::NONE);
      if let Some(value) = value.filter(|_| !list.is_unindexed()) {
        self.index(section, Kind::Index, &[value], &keys, wants)?
      }
    }
    let mut indexes = self.set.indexes(list.indexes()).iter();
    indexes.try_for_each(|index| self.declared(side, index, wants))
  }

  /// Whether the key of the rows, or a narrower `unique` of theirs, says already that no two of them
  /// have the same in those columns.
  fn is_told(
    &self,
    section: usize,
    rows: Side<'s>,
    parent: &[&Column],
    place: &[Key<'_>],
  ) -> Done<bool> {
    let mut all = self.vec();
    for column in parent
      .iter()
      .copied()
      .chain(place.iter().map(|key| key.column))
    {
      all.give(self.both(section, column))?
    }
    let of = rows.table.of();
    let mut told = false;
    for (n, set) in iter::once(of.key())
      .chain(of.unique().iter().copied())
      .enumerate()
    {
      let Some(set) = self.over(rows, set.iter().copied())? else {
        continue;
      };
      let is_one = |a: &Option<&Both<'s>>, b: &Column| match (a, self.both(section, b)) {
        (Some(a), Some(b)) => ptr::eq(*a, b),
        _ => false,
      };
      let is_within = set
        .iter()
        .all(|one| all.iter().any(|other| is_one(other, one)));
      let is_all = all
        .iter()
        .all(|one| set.iter().any(|other| is_one(one, other)));
      told |= is_within && (n == 0 || !is_all)
    }
    Ok(told)
  }

  /// A line over what it pins, and then in an order. A column that is named twice is there once.
  fn index(
    &self,
    section: usize,
    kind: Kind,
    pins: &[&'s Column],
    keys: &[Key<'s>],
    wants: &mut Wants<A>,
  ) -> Done {
    let (mut pinned, mut order) = (self.vec::<&Both<'s>>(), self.vec::<(&Both<'s>, Key<'s>)>());
    for both in pins.iter().filter_map(|pin| self.both(section, pin)) {
      if !pinned.iter().any(|one| ptr::eq(*one, both)) {
        pinned.give(both)?
      }
    }
    for key in keys {
      let Some(both) = self.both(section, key.column) else {
        continue;
      };
      let mut known = pinned
        .iter()
        .copied()
        .chain(order.iter().map(|(one, _)| *one));
      if !known.any(|one| ptr::eq(one, both)) {
        order.give((both, *key))?
      }
    }
    let line = fmt::from_fn(|f| {
      let name = |both: &Both<'s>| self.name(both.first);
      write!(f, "{}", listed(pinned.iter().map(|both| name(both))))?;
      for (n, (both, key)) in order.iter().enumerate() {
        let before = if n == 0 { " by (" } else { ", " };
        write!(f, "{before}{}", Shown(name(both)))?;
        f.write_str(if key.descending { " desc" } else { "" })?;
        if self.is_nullable(&self.all[section], both) {
          let is_first = key.nulls == NullPlace::First;
          f.write_str(if is_first {
            " nulls first"
          } else {
            " nulls last"
          })?
        }
      }
      f.write_str(if order.is_empty() { "" } else { ")" })
    });
    let size = [pinned.len() + order.len(), pinned.len()];
    wants.add(section, kind, size, line)
  }

  fn text(&self, wants: &mut Wants<A>) -> Done<Utf8BytesMut<A>> {
    let lines = wants.text.as_str()?;
    let line = |want: &Want| &lines[want.line.clone()];
    // of indexes the one that has the most stands first, and is held against the others
    wants.all.sort_unstable_by(|a, b| {
      let size = |want: &Want| (want.section, want.kind, Reverse(want.columns), want.pins);
      size(a).cmp(&size(b)).then_with(|| line(a).cmp(line(b)))
    });
    let mut order = self.vec();
    order.room(self.all.len())?;
    order.extend(0..self.all.len());
    order.sort_unstable_by_key(|section: &usize| self.all[*section].name);

    let mut out = Text::new_in(self.set.allocator().clone());
    writeln!(out, "{VERSION}").map_err(no_room)?;
    for section in order {
      let here = &self.all[section];
      let is_nullable = |name: Spelled<'_>| {
        let is_it = |both: &&Both<'s>| self.name(both.first).chars().eq(name.chars());
        let column = self.columns[here.columns.clone()].iter().find(is_it);
        column.is_some_and(|both| self.is_nullable(here, both))
      };
      self.head(here, &mut out).map_err(no_room)?;
      self.body(here, &mut out)?;
      let from = wants.all.partition_point(|want| want.section < section);
      let to = wants.all.partition_point(|want| want.section <= section);
      let mut kept = self.vec::<(Kind, &str)>();
      for want in &wants.all[from..to] {
        let line = line(want);
        let mut kept_lines = kept.iter().map(|(_, line)| *line);
        let is_needless = match want.kind {
          Kind::Index => kept_lines.any(|other| serves(other, line, is_nullable)),
          // the one that has an order stands first
          Kind::Unique => kept_lines.any(|other| is_one_unique(other, line)),
          _ => kept_lines.next_back() == Some(line),
        };
        if is_needless {
          continue;
        }
        // one that is enforced stands right behind the same without that word
        let same = line.strip_suffix(" enforced").map(|line| (want.kind, line));
        if same.is_some() && same == kept.last().copied() {
          kept.pop();
        }
        kept.give((want.kind, line))?
      }
      kept.sort_unstable();
      let mut kept = kept.iter();
      let written = kept.try_for_each(|(_, line)| writeln!(out, "{line}"));
      written.map_err(no_room)?
    }
    Ok(out.into_whole()?)
  }

  /// What a table is, and what lies there.
  fn head(&self, section: &Section<'s>, out: &mut Text<A>) -> fmt::Result {
    let (part, name) = section.name;
    let word = if section.view { "view" } else { "table" };
    writeln!(out, "{word} {}", path(part, name))?;
    if let Some(side) = section.rows {
      let of = side.table.of();
      write!(out, "  entity {}", Shown(of.name()))?;
      if of.revision() > 0 {
        write!(out, " revision {}", of.revision())?
      }
      writeln!(out, "{}", earlier(of.was()))?
    }
    if let Some(side) = section.list
      && let Some(list) = side.list
    {
      let (of, kind) = (side.table.of(), if list.is_set() { "set" } else { "list" });
      let way = Way(of, list.at());
      writeln!(
        out,
        "  elements of {} member {way} {kind}",
        Shown(of.name())
      )?
    }
    Ok(())
  }

  /// Its columns, with the values of enums.
  fn body(&self, section: &Section<'s>, out: &mut Text<A>) -> Done {
    let mut all = self.vec();
    for both in &self.columns[section.columns.clone()] {
      all.give(both)?
    }
    all.sort_unstable_by_key(|both| self.name(both.first));
    for both in all {
      self.column(section, both, out).map_err(no_room)?;
      if let Some(names) = both.first.form().names() {
        self.values(names, out)?
      }
    }
    Ok(())
  }

  fn column(&self, section: &Section<'s>, both: &Both<'s>, out: &mut Text<A>) -> fmt::Result {
    let (first, form) = (both.first, both.first.form());
    write!(out, "  column {}", Shown(self.name(first)))?;
    if let (Some(side), Some(column)) = (section.rows, both.row) {
      let word = if column.role().is_presence() {
        "present"
      } else {
        "member"
      };
      write!(out, " {word} {}", Way(side.table.of(), column.at()))?
    }
    if let (Some(side), Some(column)) = (section.list, both.element) {
      let (of, at) = (side.table.of(), column.at());
      let word = match column.role() {
        Role::Position => " position",
        Role::Parent => " parent ",
        Role::Member if at.is_empty() => " value",
        Role::Member => " element ",
        Role::Presence if at.is_empty() => " value-present",
        Role::Presence => " element-present ",
      };
      out.write_str(word)?;
      let inside = member(of, side.whole(Steps::NONE)).and_then(MemberMeta::inside);
      let of = if column.role().is_parent() {
        Some(of)
      } else {
        inside
      };
      if let Some(of) = of.filter(|_| !at.is_empty()) {
        write!(out, "{}", Way(of, at))?
      }
    }
    write!(out, " storage {}", form.storage())?;
    if let Some(holds) = form.holds() {
      write!(out, " holds {}", Held(holds))?
    }
    if let Some(most) = form.length().most() {
      let word = if form.length().is_exact() {
        "length"
      } else {
        "max"
      };
      write!(out, " {word} {most}")?
    }
    if let Some(names) = form.names() {
      out.write_str(if names.is_open() {
        " enum open"
      } else {
        " enum"
      })?
    }
    let is_nullable = self.is_nullable(section, both);
    out.write_str(if is_nullable { " null" } else { " not-null" })?;
    if !section.view && is_checked(form.storage()) && !first.is_checked() {
      out.write_str(" unchecked")?
    }
    if !section.view && first.has_checked_values() {
      out.write_str(" values-checked")?
    }
    out.write_str("\n")
  }

  /// By number, or by name if they are stored so. Of two alike the second is never read.
  fn values(&self, names: &'static EnumMeta, out: &mut Text<A>) -> Done {
    let stored = |value: &EnumValue| as_stored(names, value);
    let mut all = self.vec();
    for value in names.values().iter().enumerate() {
      all.give(value)?
    }
    all.sort_unstable_by_key(|(n, value)| (stored(value), *n));
    all.dedup_by(|(_, b), (_, a)| stored(a) == stored(b));
    let mut write = |value: &EnumValue| {
      write!(out, "    value {}", Shown(value.name()))?;
      if let (Some(number), _) = stored(value) {
        write!(out, " {number}")?
      }
      writeln!(out, "{}", earlier(value.was()))
    };
    let mut all = all.iter().map(|(_, value)| write(value));
    all.try_for_each(|written| written).map_err(no_room)
  }
}

/// Whether two lines say that no two rows have the same in the same columns.
pub(super) fn is_one_unique(one: &str, other: &str) -> bool {
  let (Ok(Line::Unique(one)), Ok(Line::Unique(other))) = (Line::read(one), Line::read(other))
  else {
    return false;
  };
  let is_in = |some: Index<'_>, all: Index<'_>| some.names().all(|a| all.names().any(|b| a == b));
  is_in(one, other) && is_in(other, one)
}

/// Whether a table that has the first line needs no index by the second: whatever the second is for,
/// the first one serves as well. Of its columns the last argument says which can be null.
pub(super) fn serves(has: &str, wanted: &str, is_nullable: impl Fn(Spelled<'_>) -> bool) -> bool {
  let Ok(Line::Index(wanted)) = Line::read(wanted) else {
    return false;
  };
  let is_pinned = |name| wanted.pins().iter().any(|pin| pin == name);
  match Line::read(has) {
    // no two rows have the same there. The key is read in its order too
    Ok(Line::Key(names)) => names.iter().all(is_pinned) || goes_on(Index::by(names), wanted),
    // a null is unlike every other one, so many rows may have it. They lie side by side, in no order
    Ok(Line::Unique(index)) => {
      let is_one_row = index.names().all(is_pinned) && !index.names().any(is_nullable);
      is_one_row || goes_on(index, wanted)
    }
    Ok(Line::Index(index)) => goes_on(index, wanted),
    _ => false,
  }
}

/// Whether an index begins with all that another pins, and goes on with its order, or with that
/// turned round.
fn goes_on(index: Index<'_>, wanted: Index<'_>) -> bool {
  let is_pinned = |name| wanted.pins().iter().any(|pin| pin == name);
  let mut keys = index.keys().into_iter().flat_map(Keys::iter);
  let more = wanted
    .pins()
    .iter()
    .count()
    .checked_sub(index.pins().iter().count());
  let Some(more) = more.filter(|_| index.pins().iter().all(is_pinned)) else {
    return false;
  };
  if !(0..more).all(|_| keys.next().is_some_and(|key| is_pinned(key.name()))) {
    return false;
  }
  let mut turned = None;
  let mut order = wanted.keys().into_iter().flat_map(Keys::iter);
  order.all(|wanted| {
    keys.next().is_some_and(|key| {
      let is_turned = key.is_descending() != wanted.is_descending();
      let has_nulls_there = match (key.nulls(), wanted.nulls()) {
        (Some(has), Some(wants)) => (has != wants) == is_turned,
        (has, wants) => has == wants,
      };
      key.name() == wanted.name()
        && *turned.get_or_insert(is_turned) == is_turned
        && has_nulls_there
    })
  })
}
