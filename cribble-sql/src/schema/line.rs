//! A line of a schema: how its words stand, and what they say. A name is spelled in one way, and so
//! is a number, a form and a list.
use super::BadLine;
use crate::{
  Storage,
  storage::count,
  tables::step,
  text::{Quoted, is_plain},
};
use core::{
  cmp::Ordering,
  fmt::{self, Write as _},
  iter,
};
use cribble::{Holds, HoldsForm, Length, MemberMeta, Meta, NullPlace, Steps};
use cribble_model::is_name;
use vitrina::View;

/// The first line.
pub(crate) const VERSION: &str = "cribble-schema 1";

type Read<T> = Result<T, BadLine>;

/// A name as it is spelled in a schema.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Spelled<'t>(&'t str);

impl<'t> Spelled<'t> {
  /// The letters of the name itself.
  pub(crate) fn chars(self) -> impl Iterator<Item = char> + Clone + use<'t> {
    let inside = self.0.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    let mut is_first = false;
    inside.unwrap_or(self.0).chars().filter(move |c| {
      // in quotes a quote stands twice
      is_first = *c == '"' && !is_first;
      *c != '"' || is_first
    })
  }
}

impl<'t> Spelled<'t> {
  /// The name itself, as text.
  pub(crate) fn bare(self) -> impl fmt::Display + use<'t> {
    fmt::from_fn(move |f| self.chars().try_for_each(|c| f.write_char(c)))
  }

  /// The name in quotes, as SQL has it.
  pub(crate) fn quoted(self) -> impl fmt::Display + use<'t> {
    let mark = if self.0.starts_with('"') { "" } else { "\"" };
    fmt::from_fn(move |f| write!(f, "{mark}{}{mark}", self.0))
  }
}

/// As the schema has it.
impl fmt::Display for Spelled<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.0)
  }
}

impl PartialOrd for Spelled<'_> {
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

/// By the bytes of the names.
impl Ord for Spelled<'_> {
  fn cmp(&self, other: &Self) -> Ordering {
    self.chars().cmp(other.chars())
  }
}

/// A name that is to be spelled: in quotes only if it needs them.
pub(crate) struct Shown<'a>(pub(crate) &'a str);

impl fmt::Display for Shown<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if is_plain(self.0) {
      f.write_str(self.0)
    } else {
      write!(f, "{}", Quoted(self.0))
    }
  }
}

/// A table, behind the part of the database that has it if one is said: `talk.comment`.
pub(crate) fn path(part: Option<&str>, name: &str) -> impl fmt::Display {
  fmt::from_fn(move |f| {
    part.map_or(Ok(()), |part| write!(f, "{}.", Shown(part)))?;
    write!(f, "{}", Shown(name))
  })
}

/// Names in brackets: `(project_id, "taken at")`.
pub(crate) fn listed<'a>(names: impl Iterator<Item = &'a str> + Clone) -> impl fmt::Display {
  fmt::from_fn(move |f| {
    f.write_str("(")?;
    for (n, name) in names.clone().enumerate() {
      write!(f, "{}{}", if n > 0 { ", " } else { "" }, Shown(name))?
    }
    f.write_str(")")
  })
}

/// The earlier names of a thing, if it has any: ` was (headline)`.
pub(crate) fn earlier(was: &[&str]) -> impl fmt::Display {
  fmt::from_fn(move |f| match was {
    [] => Ok(()),
    was => write!(f, " was {}", listed(was.iter().copied())),
  })
}

/// The way to a member: `home.city`. Behind it stand the earlier names of each step, if one has any:
/// ` was (address).()`.
pub(crate) struct Way(pub(crate) &'static Meta, pub(crate) Steps);

impl Way {
  /// The member at each step.
  pub(crate) fn members(&self) -> impl Iterator<Item = &'static MemberMeta> {
    let mut of = Some(self.0);
    self.1.iter().map_while(move |hop| {
      let member = step(of?, hop)?;
      of = member.inside();
      Some(member)
    })
  }
}

impl fmt::Display for Way {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let between = |n: usize| if n > 0 { "." } else { "" };
    for (n, member) in self.members().enumerate() {
      write!(f, "{}{}", between(n), Shown(member.name()))?
    }
    if self.members().all(|member| member.was().is_empty()) {
      return Ok(());
    }
    f.write_str(" was ")?;
    for (n, member) in self.members().enumerate() {
      write!(f, "{}{}", between(n), listed(member.was().iter().copied()))?
    }
    Ok(())
  }
}

/// The word of what a type holds: `u32`, `decimal(18,2)`, `flags(7)`. A form of numbers has the word
/// of what it holds, and there are the narrower integers beside them.
pub(crate) struct Held(pub(crate) Holds);

impl fmt::Display for Held {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.0.form() {
      HoldsForm::Integer(of) => {
        let sign = if of.signed() { 'i' } else { 'u' };
        write!(f, "{sign}{}", of.bits())
      }
      HoldsForm::Decimal(of) => match of.digits() {
        Some(digits) => write!(f, "decimal({digits},{})", of.scale()),
        None => write!(f, "decimal(*,{})", of.scale()),
      },
      HoldsForm::Flags(of) => write!(f, "flags({})", of.mask()),
      _ => Ok(()),
    }
  }
}

/// Several names, with one piece of text between two: a path, or a list.
#[derive(Clone, Copy)]
pub(crate) struct Names<'t> {
  text: &'t str,
  between: &'static str,
}

impl<'t> Names<'t> {
  pub(crate) fn iter(self) -> impl Iterator<Item = Spelled<'t>> + Clone + use<'t> {
    let mut rest = Rest(self.text);
    iter::from_fn(move || {
      let name = rest.name().ok()?;
      rest.eat(self.between);
      Some(name)
    })
  }
}

/// The keys of an order, each with its direction, and with the place of its nulls if it can have any.
#[derive(Clone, Copy)]
pub(crate) struct Keys<'t>(&'t str);

/// One of them.
#[derive(Clone, Copy, View)]
#[view(view = none, get(by = copy, const, vis = pub(crate)))]
pub(crate) struct Key<'t> {
  name: Spelled<'t>,
  #[view(get(rename = is_descending))]
  descending: bool,
  nulls: Option<NullPlace>,
}

impl<'t> Keys<'t> {
  pub(crate) fn iter(self) -> impl Iterator<Item = Key<'t>> + Clone + use<'t> {
    let mut rest = Rest(self.0);
    iter::from_fn(move || {
      let key = rest.key().ok()?;
      rest.eat(", ");
      Some(key)
    })
  }
}

/// What a column holds for the rows of an entity, or for the elements of a collection.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
  /// A member.
  Member,
  /// Whether a composite or a collection is there.
  Present,
  /// A part of the key of the row that has the collection.
  Parent,
  /// Where an element stands.
  Position,
}

/// The values of an enum.
#[derive(Clone, Copy, PartialEq, Eq, View)]
#[view(view = none, is(vis = pub(crate)))]
pub(crate) enum Values {
  /// All of them are listed.
  Closed,
  /// There may be others.
  Open,
}

/// `column`.
#[derive(Clone, Copy, View)]
#[view(view = none, get(by = copy, const, vis = pub(crate)))]
pub(crate) struct Column<'t> {
  name: Spelled<'t>,
  /// What it holds for the entity's rows.
  row: Option<Part>,
  /// What it holds for the elements.
  element: Option<Part>,
  storage: Storage,
  /// What the type holds, where the form does not say it.
  holds: Option<Holds>,
  /// How long a text or bytes can be, where the form does not say it.
  length: Length,
  /// If it holds those of an enum.
  values: Option<Values>,
  #[view(get(rename = is_nullable))]
  nullable: bool,
  #[view(get(rename = is_unchecked))]
  unchecked: bool,
  #[view(get(rename = has_checked_values))]
  values_checked: bool,
}

/// `value`.
#[derive(Clone, Copy, View)]
#[view(view = none, get(by = copy, const, vis = pub(crate)))]
pub(crate) struct Value<'t> {
  name: Spelled<'t>,
  number: Option<u32>,
}

/// `index`, `unique`.
#[derive(Clone, Copy, View)]
#[view(view = none, get(by = copy, const, vis = pub(crate)))]
pub(crate) struct Index<'t> {
  /// The columns that a query holds to one value each, whichever comes first.
  pins: Names<'t>,
  /// The order behind them.
  keys: Option<Keys<'t>>,
}

impl<'t> Index<'t> {
  /// All of its columns.
  pub(crate) fn names(self) -> impl Iterator<Item = Spelled<'t>> + Clone + use<'t> {
    let keys = self.keys.into_iter().flat_map(Keys::iter);
    self.pins.iter().chain(keys.map(|key| key.name()))
  }

  /// The one that a key is: it pins nothing, and goes by its columns.
  pub(crate) fn by(key: Names<'t>) -> Self {
    let pins = Names { text: "", ..key };
    Self {
      pins,
      keys: Some(Keys(key.text)),
    }
  }
}

/// `reference`.
#[derive(Clone, Copy, View)]
#[view(view = none, get(by = copy, const, vis = pub(crate)))]
pub(crate) struct Reference<'t> {
  /// The columns that hold it.
  names: Names<'t>,
  /// The other table, by its part of the database, if one is said, and its name there.
  to: (Option<Spelled<'t>>, Spelled<'t>),
  /// The columns that it names there.
  its: Names<'t>,
  /// Whether the database has to hold rows to it.
  #[view(get(rename = is_enforced))]
  enforced: bool,
}

/// `table`, `view`.
#[derive(Clone, Copy, View)]
#[view(view = none, get(by = copy, const, vis = pub(crate)))]
pub(crate) struct Table<'t> {
  /// The part of the database that has it, if one is said, and its name there.
  name: (Option<Spelled<'t>>, Spelled<'t>),
  #[view(get(rename = is_view))]
  view: bool,
}

/// The tables and views of a schema, each with the lines beneath it.
pub(crate) fn sections(schema: &str) -> impl Iterator<Item = (Table<'_>, Lines<'_>)> {
  let mut rest = schema.split_once('\n').map_or("", |(_, rest)| rest);
  iter::from_fn(move || {
    let (table, below) = rest.split_once('\n')?;
    let beneath = below.split_inclusive('\n');
    let beneath = beneath.take_while(|line| line.starts_with(' '));
    let (lines, after) = below.split_at(beneath.map(str::len).sum());
    rest = after;
    match Line::read(table) {
      Ok(Line::Table(table)) => Some((table, Lines(lines))),
      _ => None,
    }
  })
}

/// The lines beneath a table.
#[derive(Clone, Copy)]
pub(crate) struct Lines<'t>(&'t str);

impl<'t> Lines<'t> {
  pub(crate) fn iter(self) -> impl Iterator<Item = Line<'t>> + Clone + use<'t> {
    self.0.lines().filter_map(|line| Line::read(line).ok())
  }

  /// The columns, each with the values that are listed beneath it.
  pub(crate) fn columns(
    self,
  ) -> impl Iterator<
    Item = (
      Column<'t>,
      impl Iterator<Item = Value<'t>> + Clone + use<'t>,
    ),
  > + use<'t> {
    let mut lines = self.iter();
    iter::from_fn(move || {
      let is_column = |line| match line {
        Line::Column(column) => Some(column),
        _ => None,
      };
      let column = lines.find_map(is_column)?;
      let values = lines.clone().map_while(|line| match line {
        Line::Value(value) => Some(value),
        _ => None,
      });
      Some((column, values))
    })
  }
}

/// A line behind the first one.
#[derive(Clone, Copy)]
pub(crate) enum Line<'t> {
  Table(Table<'t>),
  /// `entity`: whose rows lie there.
  Entity,
  /// `elements of … list`.
  List,
  /// `elements of … set`.
  Set,
  Column(Column<'t>),
  Value(Value<'t>),
  Key(Names<'t>),
  Unique(Index<'t>),
  Index(Index<'t>),
  Reference(Reference<'t>),
}

impl<'t> Line<'t> {
  /// What a line says, without its end.
  pub(crate) fn read(text: &'t str) -> Read<Self> {
    let mut rest = Rest(text);
    let line = if rest.eat("table ") {
      rest.table(false)?
    } else if rest.eat("view ") {
      rest.table(true)?
    } else if rest.eat("  entity ") {
      rest.entity()?
    } else if rest.eat("  elements of ") {
      rest.elements()?
    } else if rest.eat("  column ") {
      Self::Column(rest.column()?)
    } else if rest.eat("    value ") {
      Self::Value(rest.value()?)
    } else if rest.eat("  key ") {
      Self::Key(rest.names()?)
    } else if rest.eat("  unique ") {
      Self::Unique(rest.index()?)
    } else if rest.eat("  index ") {
      Self::Index(rest.index()?)
    } else if rest.eat("  reference ") {
      Self::Reference(rest.reference()?)
    } else {
      return Err(BadLine::Word);
    };
    rest.0.is_empty().then_some(line).ok_or(BadLine::Word)
  }
}

/// What is left of a line.
#[derive(Clone, Copy)]
struct Rest<'t>(&'t str);

impl<'t> Rest<'t> {
  /// Passes that piece, if it comes next.
  fn eat(&mut self, piece: &str) -> bool {
    let rest = self.0.strip_prefix(piece);
    self.0 = rest.unwrap_or(self.0);
    rest.is_some()
  }

  fn want(&mut self, piece: &str) -> Read<()> {
    self.eat(piece).then_some(()).ok_or(BadLine::Word)
  }

  /// Passes so many bytes.
  fn pass(&mut self, len: usize) -> &'t str {
    let (passed, rest) = self.0.split_at(len);
    self.0 = rest;
    passed
  }

  /// What stands before the next blank.
  fn word(&mut self) -> &'t str {
    self.pass(self.0.find(' ').unwrap_or(self.0.len()))
  }

  fn number(&mut self) -> Read<u32> {
    count(self.word()).ok_or(BadLine::Number)
  }

  /// A name stands in quotes only if it has to.
  fn name(&mut self) -> Read<Spelled<'t>> {
    let text = self.0;
    let is_right = if let Some(inside) = text.strip_prefix('"') {
      let mut len = 0;
      loop {
        len += inside[len..].find('"').ok_or(BadLine::Name)?;
        if !inside[len..].starts_with("\"\"") {
          break;
        }
        len += 2
      }
      self.pass(len + 2);
      is_name(&inside[..len]) && !is_plain(&inside[..len])
    } else {
      let is_end = |c: char| !c.is_ascii_alphanumeric() && c != '_';
      is_plain(self.pass(text.find(is_end).unwrap_or(text.len())))
    };
    let name = Spelled(&text[..text.len() - self.0.len()]);
    is_right.then_some(name).ok_or(BadLine::Name)
  }

  fn several(&mut self, between: &'static str) -> Read<Names<'t>> {
    let text = self.0;
    self.name()?;
    while self.eat(between) {
      self.name()?;
    }
    let text = &text[..text.len() - self.0.len()];
    Ok(Names { text, between })
  }

  fn path(&mut self) -> Read<Names<'t>> {
    self.several(".")
  }

  fn names(&mut self) -> Read<Names<'t>> {
    self.want("(")?;
    let names = self.several(", ")?;
    self.want(")").map(|()| names)
  }

  /// The earlier names of a thing, if it has any.
  fn was(&mut self) -> Read<()> {
    if self.eat(" was ") {
      self.names()?;
    }
    Ok(())
  }

  /// The way to a member, with the earlier names of each step if one of them has any.
  fn way(&mut self) -> Read<()> {
    let path = self.path()?;
    if !self.eat(" was ") {
      return Ok(());
    }
    let mut has_one = false;
    for (n, _) in path.iter().enumerate() {
      if n > 0 {
        self.want(".")?
      }
      if !self.eat("()") {
        self.names()?;
        has_one = true
      }
    }
    has_one.then_some(()).ok_or(BadLine::Word)
  }

  fn key(&mut self) -> Read<Key<'t>> {
    let name = self.name()?;
    let descending = self.eat(" desc");
    let nulls = if self.eat(" nulls first") {
      Some(NullPlace::First)
    } else {
      self.eat(" nulls last").then_some(NullPlace::Last)
    };
    Ok(Key {
      name,
      descending,
      nulls,
    })
  }

  fn keys(&mut self) -> Read<Keys<'t>> {
    self.want("(")?;
    let text = self.0;
    self.key()?;
    while self.eat(", ") {
      self.key()?;
    }
    let keys = Keys(&text[..text.len() - self.0.len()]);
    self.want(")").map(|()| keys)
  }

  fn index(&mut self) -> Read<Index<'t>> {
    let pins = self.names()?;
    let keys = self.eat(" by ").then(|| self.keys()).transpose()?;
    Ok(Index { pins, keys })
  }

  /// The part of a database, if one is said, and a table's name there.
  fn place(&mut self) -> Read<(Option<Spelled<'t>>, Spelled<'t>)> {
    let first = self.name()?;
    if self.eat(".") {
      return self.name().map(|name| (Some(first), name));
    }
    Ok((None, first))
  }

  fn table(&mut self, view: bool) -> Read<Line<'t>> {
    let name = self.place()?;
    Ok(Line::Table(Table { name, view }))
  }

  fn entity(&mut self) -> Read<Line<'t>> {
    self.name()?;
    if self.eat(" revision ") && self.number()? == 0 {
      return Err(BadLine::Number);
    }
    self.was().map(|()| Line::Entity)
  }

  fn elements(&mut self) -> Read<Line<'t>> {
    self.name()?;
    self.want(" member ")?;
    self.way()?;
    if self.eat(" list") {
      return Ok(Line::List);
    }
    self.want(" set").map(|()| Line::Set)
  }

  /// A part that has a way behind its word.
  fn part(&mut self, word: &str, part: Part) -> Read<Option<Part>> {
    let has_it = self.eat(word);
    if has_it {
      self.way()?
    }
    Ok(has_it.then_some(part))
  }

  fn of_element(&mut self) -> Read<Option<Part>> {
    let alone = [
      (" position", Part::Position),
      (" value-present", Part::Present),
      (" value", Part::Member),
    ];
    if let Some((_, part)) = alone.into_iter().find(|(word, _)| self.eat(word)) {
      return Ok(Some(part));
    }
    let with_a_way = [
      (" parent ", Part::Parent),
      (" element ", Part::Member),
      (" element-present ", Part::Present),
    ];
    for (word, part) in with_a_way {
      if let Some(part) = self.part(word, part)? {
        return Ok(Some(part));
      }
    }
    Ok(None)
  }

  fn column(&mut self) -> Read<Column<'t>> {
    let name = self.name()?;
    let row = match self.part(" member ", Part::Member)? {
      None => self.part(" present ", Part::Present)?,
      row => row,
    };
    let element = self.of_element()?;
    self.want(" storage ")?;
    let storage = self.word().parse().map_err(|_| BadLine::Storage)?;
    let holds = self
      .eat(" holds ")
      .then(|| holds(self.word()))
      .transpose()?;
    let length = if self.eat(" length ") {
      Length::exactly(self.number()?)
    } else if self.eat(" max ") {
      Length::at_most(self.number()?)
    } else {
      Length::UNSTATED
    };
    let values = if self.eat(" enum open") {
      Some(Values::Open)
    } else {
      self.eat(" enum").then_some(Values::Closed)
    };
    let nullable = !self.eat(" not-null");
    if nullable {
      self.want(" null")?
    }
    Ok(Column {
      name,
      row,
      element,
      storage,
      holds,
      length,
      values,
      nullable,
      unchecked: self.eat(" unchecked"),
      values_checked: self.eat(" values-checked"),
    })
  }

  fn value(&mut self) -> Read<Value<'t>> {
    let name = self.name()?;
    let is_digit = |c: char| c.is_ascii_digit();
    let has_number = (self.0.strip_prefix(' ')).is_some_and(|rest| rest.starts_with(is_digit));
    let number = (has_number && self.eat(" "))
      .then(|| self.number())
      .transpose()?;
    self.was().map(|()| Value { name, number })
  }

  fn reference(&mut self) -> Read<Reference<'t>> {
    let names = self.names()?;
    self.want(" to ")?;
    let to = self.place()?;
    self.want(" ")?;
    let its = self.names()?;
    Ok(Reference {
      names,
      to,
      its,
      enforced: self.eat(" enforced"),
    })
  }
}

/// What a type holds, by the word that [`Held`] writes.
fn holds(word: &str) -> Read<Holds> {
  if let Ok(form @ (Storage::I64 | Storage::Ordered(_) | Storage::Decimal(_))) = word.parse() {
    return form.holds().ok_or(BadLine::Storage);
  }
  let bits = |word: &str| count(word).filter(|bits| *bits < 64);
  let found = if let Some(mask) = word.strip_prefix("flags(") {
    let mask = mask.strip_suffix(')').and_then(count);
    mask.filter(|mask: &u64| *mask >> 63 == 0).map(Holds::flags)
  } else if let Some(word) = word.strip_prefix('u') {
    bits(word).map(Holds::unsigned)
  } else {
    word.strip_prefix('i').and_then(bits).map(Holds::signed)
  };
  found.ok_or(BadLine::Storage)
}
