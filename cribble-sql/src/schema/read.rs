//! Reads a schema back: each line by itself, and then whether it may stand where it stands. It has to
//! be spelled as cribble spells it, and each name in it to lead to what is there. Whether a set of
//! mappings could ask for it is not judged: only the mappings can tell.
use super::{
  BadLine, BadSchema,
  line::{Column, Index, Keys, Line, Part, Reference, Spelled, Table, VERSION, Value, sections},
};
use crate::{
  Storage,
  form::{can_be_checked, has_room, is_checked},
};
use cribble::{Holds, Length, plan::Room};
use packvec::Utf8BytesMut;
use std::{alloc::Allocator, vec::Vec};

type Read<T = ()> = Result<T, BadLine>;

/// The lines beneath a table, in their order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
  /// The table itself.
  Table,
  Entity,
  Elements,
  Column,
  Key,
  Unique,
  Index,
  Reference,
}

/// A table, as far as it has been read.
struct Section<'t> {
  table: Table<'t>,
  /// The number of its line.
  number: u32,
  /// Whether rows of an entity lie there.
  rows: bool,
  /// Whether the elements of a collection do, and whether that is a list.
  list: Option<bool>,
  key: bool,
  /// The last line beneath it, but for a value.
  last: (Kind, &'t str),
  /// The last value of the last column.
  value: Option<Value<'t>>,
}

impl<'t> Section<'t> {
  /// Whether such a line may come next. Several of one kind stand in the order of their letters.
  fn follow(&mut self, kind: Kind, text: &'t str) -> Read {
    let (last, before) = self.last;
    let may_be_several = matches!(kind, Kind::Unique | Kind::Index | Kind::Reference);
    let is_right = last < kind || (last == kind && may_be_several && before < text);
    self.last = (kind, text);
    is_right.then_some(()).ok_or(BadLine::Order)
  }

  /// Whether a column has a part in what lies here, and in nothing else.
  fn has(&self, column: &Column<'t>) -> bool {
    let is_there = |part: Option<Part>, side: bool| part.is_none() || side;
    is_there(column.row(), self.rows)
      && is_there(column.element(), self.list.is_some())
      && (column.row().is_some() || column.element().is_some())
      && (column.element() != Some(Part::Position) || self.list == Some(true))
      // nothing in a view is checked
      && !(self.table.is_view() && (column.is_unchecked() || column.has_checked_values()))
  }
}

struct Reader<'t, A: Allocator> {
  section: Option<Section<'t>>,
  /// Its columns, in the order of their names.
  columns: Vec<Column<'t>, A>,
  /// The places of the columns that a line names.
  named: Vec<usize, A>,
}

/// The text, if it is a schema's, with the line ends that cribble writes.
pub(super) fn read<A: Allocator + Clone>(
  text: &str,
  alloc: A,
) -> Result<Utf8BytesMut<A>, BadSchema> {
  let mut kept = Utf8BytesMut::new_in(alloc.clone());
  let mut reader = Reader {
    section: None,
    columns: Vec::new_in(alloc.clone()),
    named: Vec::new_in(alloc),
  };
  let mut number = 0_u32;
  for line in text.split_inclusive('\n') {
    number = number.saturating_add(1);
    let whole = line.strip_suffix('\n');
    let line = whole.map_or(line, |line| line.strip_suffix('\r').unwrap_or(line));
    let read = match (number, whole) {
      (1, _) if line != VERSION => Err(BadLine::Version),
      (_, None) => Err(BadLine::Cut),
      (1, _) => Ok(()),
      _ => reader.line(number, line),
    };
    let keep = |()| {
      let kept = kept.try_push_str(line).and_then(|()| kept.try_push('\n'));
      kept.map_err(|_| BadLine::OutOfMemory)
    };
    read
      .and_then(keep)
      .map_err(|why| reader.place(number, why, whole.is_some()))?
  }
  if number == 0 {
    return Err(BadSchema::new(1, BadLine::Version));
  }
  reader
    .whole()
    .map_err(|why| reader.place(number, why, true))?;
  others(kept.as_str())?;
  Ok(kept)
}

/// Whether what a line says of others is so. Each of them has been read by itself.
fn others(text: &str) -> Result<(), BadSchema> {
  let mut lines = text.lines().enumerate();
  while let Some((n, line)) = lines.next() {
    let why = match Line::read(line) {
      Ok(Line::Column(column)) => {
        let values = lines.clone().map_while(|(_, line)| match Line::read(line) {
          Ok(Line::Value(value)) => Some(value),
          _ => None,
        });
        owes_no_length(&column, values).then_some(BadLine::Number)
      }
      Ok(Line::Reference(reference)) => (!leads(text, reference)).then_some(BadLine::Unlisted),
      _ => None,
    };
    if let Some(why) = why {
      let number = u32::try_from(n).unwrap_or(u32::MAX).saturating_add(1);
      return Err(BadSchema::new(number, why));
    }
  }
  Ok(())
}

/// A length stands beside an enum that takes no others only if one of its names is no such text.
fn owes_no_length<'t>(column: &Column<'t>, mut values: impl Iterator<Item = Value<'t>>) -> bool {
  let (length, is_closed) = (
    column.length(),
    column.values().is_some_and(|all| all.is_closed()),
  );
  let Some(most) = length.most().filter(|_| is_closed) else {
    return false;
  };
  values.all(|value| {
    let len = value.name().chars().map(char::len_utf8).sum::<usize>() as u64;
    len == u64::from(most) || (len < u64::from(most) && !length.is_exact())
  })
}

/// Whether the schema has the table that a reference names, and there each of its columns.
fn leads(text: &str, reference: Reference<'_>) -> bool {
  let mut tables = sections(text).filter(|(table, _)| table.name() == reference.to());
  tables.next().is_some_and(|(_, lines)| {
    reference.its().iter().all(|name| {
      let is_it = |line| matches!(line, Line::Column(column) if column.name() == name);
      lines.iter().any(is_it)
    })
  })
}

impl<'t, A: Allocator> Reader<'t, A> {
  /// What a table lacks is told at its own line.
  fn place(&self, number: u32, why: BadLine, is_whole: bool) -> BadSchema {
    let table = self.section.as_ref().map(|section| section.number);
    let number = table.filter(|_| why.is_cut() && is_whole).unwrap_or(number);
    BadSchema::new(number, why)
  }

  fn line(&mut self, number: u32, text: &'t str) -> Read {
    let line = Line::read(text)?;
    if let Line::Table(table) = line {
      self.whole()?;
      return self.begin(table, number, text);
    }
    let section = self.section.as_mut().ok_or(BadLine::Place)?;
    let is_view = section.table.is_view();
    match line {
      Line::Entity => {
        section.rows = true;
        section.follow(Kind::Entity, text)
      }
      Line::List | Line::Set => {
        section.list = Some(matches!(line, Line::List));
        section.follow(Kind::Elements, text)
      }
      Line::Column(column) => self.column(column, text),
      Line::Value(value) => self.value(value),
      // of a view nothing more is wanted
      _ if is_view => Err(BadLine::Place),
      Line::Key(names) => {
        section.key = true;
        section.follow(Kind::Key, text)?;
        self.list(names.iter())?;
        // it finds one row, so no part of it is ever null
        let can_be_null = self
          .named
          .iter()
          .any(|place| self.columns[*place].is_nullable());
        (!can_be_null).then_some(()).ok_or(BadLine::Place)
      }
      Line::Unique(index) => {
        section.follow(Kind::Unique, text)?;
        self.index(index)
      }
      Line::Index(index) => {
        section.follow(Kind::Index, text)?;
        self.index(index)
      }
      Line::Reference(reference) => {
        // one that is enforced and one that is not would be one
        let text = text.strip_suffix(" enforced").unwrap_or(text);
        section.follow(Kind::Reference, text)?;
        self.list(reference.names().iter())?;
        let its = reference.its().iter();
        if its.clone().count() != self.named.len() {
          return Err(BadLine::Word);
        }
        let mut before = its
          .clone()
          .enumerate()
          .map(|(n, name)| (its.clone().take(n), name));
        let is_twice = before.any(|(mut before, name)| before.any(|one| one == name));
        (!is_twice).then_some(()).ok_or(BadLine::Order)
      }
      Line::Table(_) => Err(BadLine::Place),
    }
  }

  fn begin(&mut self, table: Table<'t>, number: u32, text: &'t str) -> Read {
    let last = self.section.as_ref().map(|last| last.table.name());
    let rises = last.is_none_or(|last| last < table.name());
    self.columns.clear();
    self.section = Some(Section {
      table,
      number,
      rows: false,
      list: None,
      key: false,
      last: (Kind::Table, text),
      value: None,
    });
    rises.then_some(()).ok_or(BadLine::Order)
  }

  /// Whether the table that ends here has all that a table has.
  fn whole(&self) -> Read {
    let is_whole = |section: &Section<'t>| {
      (section.rows || section.list.is_some())
        && !self.columns.is_empty()
        && (section.key || section.table.is_view())
    };
    let is_right = self.section.as_ref().is_none_or(is_whole);
    is_right.then_some(()).ok_or(BadLine::Cut)
  }

  fn column(&mut self, column: Column<'t>, text: &'t str) -> Read {
    let section = self.section.as_mut().ok_or(BadLine::Place)?;
    let last = self.columns.last();
    let rises = last.is_none_or(|last| last.name() < column.name());
    if !rises || section.last.0 > Kind::Column {
      return Err(BadLine::Order);
    }
    if !section.has(&column) {
      return Err(BadLine::Place);
    }
    if !is_stored(&column) {
      return Err(BadLine::Storage);
    }
    section.last = (Kind::Column, text);
    section.value = None;
    self.columns.give(column).map_err(|_| BadLine::OutOfMemory)
  }

  /// A value stands beneath its enum's column, with a number where that is stored.
  fn value(&mut self, value: Value<'t>) -> Read {
    let section = self.section.as_mut().ok_or(BadLine::Place)?;
    let column = self
      .columns
      .last()
      .filter(|column| column.values().is_some());
    let column = column.filter(|_| section.last.0 == Kind::Column);
    let is_by_number = column.ok_or(BadLine::Place)?.storage() == Storage::I64;
    if value.number().is_some() != is_by_number {
      return Err(BadLine::Number);
    }
    let last = section.value.replace(value);
    let rises = last.is_none_or(|last| match is_by_number {
      true => last.number() < value.number(),
      false => last.name() < value.name(),
    });
    rises.then_some(()).ok_or(BadLine::Order)
  }

  fn find(&self, name: Spelled<'t>) -> Read<usize> {
    let found = self
      .columns
      .binary_search_by(|column| column.name().cmp(&name));
    found.map_err(|_| BadLine::Unlisted)
  }

  /// Whether each of these is a column of the table, and none of them stands there twice.
  fn list(&mut self, names: impl Iterator<Item = Spelled<'t>>) -> Read {
    self.named.clear();
    for name in names {
      let place = self.find(name)?;
      self.named.give(place).map_err(|_| BadLine::OutOfMemory)?
    }
    self.named.sort_unstable();
    let is_twice = self.named.windows(2).any(|two| two[0] == two[1]);
    (!is_twice).then_some(()).ok_or(BadLine::Order)
  }

  /// A key says where nulls stand exactly if its column can have one.
  fn index(&mut self, index: Index<'t>) -> Read {
    self.list(index.names())?;
    for key in index.keys().into_iter().flat_map(Keys::iter) {
      let column = &self.columns[self.find(key.name())?];
      if key.nulls().is_some() != column.is_nullable() {
        return Err(BadLine::Word);
      }
    }
    Ok(())
  }
}

/// Whether a column's form is for what it holds, and each word behind it says something.
fn is_stored(column: &Column<'_>) -> bool {
  let form = column.storage();
  let own = form.holds().unwrap_or(Holds::UNSTATED);
  let is_held = |holds: Holds| holds != own && has_room(holds, form).is_ok();
  let has_length = match form {
    Storage::Text => true,
    // bytes that all have one length have a form that says it
    Storage::Blob(form) => form.length().is_none() && !column.length().is_exact(),
    _ => false,
  };
  let is_values = matches!(form, Storage::Text | Storage::I64);
  let part = |part| [column.row(), column.element()].contains(&Some(part));
  let holds = column.holds().unwrap_or(own);
  let is_open = column.values().map(|values| values.is_open());
  column.holds().is_none_or(is_held)
    && (has_length || column.length() == Length::UNSTATED)
    && (is_values || column.values().is_none())
    && (form == Storage::Bool || !part(Part::Present))
    && (form == Storage::I64 || !part(Part::Position))
    && (is_checked(form) || !column.is_unchecked())
    && (can_be_checked(form, holds, column.length(), is_open) || !column.has_checked_values())
}
