//! Whether the mappings of a set fit together, and what follows from what they leave unsaid.
use super::{Column, End, Label, ListTable, Mapped, Role, Set, Span};
use crate::{
  Fault, Faults, Place, Storage, TableName, Word,
  dialect::Engine,
  elements::RawElements,
  fault::{
    ForAllFault, IdleFault, LackedFault, NameFault, OfViewFault, ParentFault, TwiceFault,
    UnfitFault, UnknownFault,
  },
  form::{Form, SetWide, Text, is_checked},
  index::RawIndex,
  table::RawTable,
  words::{Said, Words, begins, join, order, whole},
};
use core::{
  cell::Cell,
  fmt::{self, Write as _},
  mem,
};
use cribble::{
  FieldPath, ListKind, MemberMeta, Meta, OutOfMemory, Steps,
  path::Hop,
  plan::{Reach, Room},
};
use cribble_model::{is_name, snake_chars};
use std::{alloc::Allocator, vec::Vec};

mod across;
mod names;

/// The most columns that a table has in any build of SQLite.
const MOST_COLUMNS: usize = 32_767;

type Done<T = ()> = Result<T, OutOfMemory>;

/// How far what a table has of a value tells that it is null.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Told {
  /// It has nothing of it, or derived members alone.
  Nothing,
  /// What it has can be null or empty also where the value is there.
  Partly,
  /// A column of it is null only where the value is.
  Wholly,
}

/// The rows of a set, or everything that is wrong with it.
pub(super) fn judge<A: Allocator + Clone>(
  engine: Engine,
  said: &[RawTable<A>],
  wide: SetWide,
  unchecked: bool,
  alloc: &A,
) -> Result<Set<A>, Faults<A>> {
  let mut judge = Judge {
    said,
    wide,
    unchecked,
    set: Set::new_in(engine, alloc.clone()),
    names: Text::new_in(alloc.clone()),
    faults: Faults::new_in(alloc.clone()),
    of_words: 0,
    endless: false,
  };
  let done = judge.all();
  let mut faults = mem::replace(&mut judge.faults, Faults::new_in(alloc.clone()));
  faults.settle(|n, place, fault| judge.stands_for(n, place, fault));
  match done.and_then(|()| judge.names.into_whole()) {
    Ok(names) => judge.set.names = names,
    Err(OutOfMemory) => faults.lose(),
  }
  if faults.is_empty() {
    Ok(judge.set)
  } else {
    Err(faults)
  }
}

struct Judge<'s, A: Allocator> {
  said: &'s [RawTable<A>],
  wide: SetWide,
  unchecked: bool,
  set: Set<A>,
  /// The names that were made. The set gets them at the end.
  names: Text<A>,
  faults: Faults<A>,
  /// How many of them each stand on the words of one mapping alone. They are the first.
  of_words: usize,
  /// Whether the table that is gone through was found to have no end.
  endless: bool,
}

/// What a mapping says of its rows, or of the elements of a collection.
enum Speaker<'s, A: Allocator> {
  Row(&'s RawTable<A>),
  Element(&'s RawElements<A>),
}

impl<'s, A: Allocator> Speaker<'s, A> {
  fn words(&self) -> &'s Words<A> {
    match self {
      Self::Row(table) => table.words(),
      Self::Element(elements) => elements.words(),
    }
  }

  fn lacks(&self, at: Steps) -> bool {
    self.words().find(at, Word::Lacks).is_some()
  }

  /// Whether a word, an index or the table of a collection names that, or what is in it.
  fn names(&self, at: Steps) -> bool {
    let (indexes, lists) = match self {
      Self::Row(table) => (table.indexes(), table.elements()),
      Self::Element(elements) => (elements.indexes(), &[][..]),
    };
    let lists = lists.iter().map(|(list, _)| *list);
    let mut all = indexes.iter().flat_map(RawIndex::members).chain(lists);
    self.words().speak_of(at) || all.any(|way| way.starts_with(&at))
  }
}

/// Whether nothing takes a member or a relation out: no word of this mapping's own, nor one of the
/// mapping that it is like, until this one names that itself.
fn has<A: Allocator>(
  own: Option<&Speaker<'_, A>>,
  like: Option<&Speaker<'_, A>>,
  at: Steps,
) -> bool {
  !own.is_some_and(|own| own.lacks(at))
    && (!like.is_some_and(|like| like.lacks(at)) || own.is_some_and(|own| own.names(at)))
}

/// The columns of a row's members, or of an element's: what is said of them by the mapping itself,
/// and by the one that it is like.
struct Walk<'s, A: Allocator> {
  table: u32,
  of: &'static Meta,
  /// The collection, if its elements are gone through.
  list: Option<Steps>,
  /// What the mapping says of its rows. A word about a relation stands there, also where an element
  /// has it.
  row: &'s Words<A>,
  own: Option<Speaker<'s, A>>,
  like: Option<Speaker<'s, A>>,
  /// Where the columns of this table begin.
  first: usize,
}

impl<A: Allocator> Walk<'_, A> {
  fn own(&self, at: Steps, word: Word) -> Option<Said> {
    self.own.as_ref()?.words().find(at, word)
  }

  fn find(&self, at: Steps, word: Word) -> Option<Said> {
    let there = || self.like.as_ref()?.words().find(at, word);
    self.own(at, word).or_else(there)
  }

  /// Whether nothing takes a member out. A word about a relation names all that the relation is in.
  fn has(&self, at: Steps) -> bool {
    let (own, like) = (self.own.as_ref(), self.like.as_ref());
    let is_named = || {
      let way = self.list.map_or(Some(at), |list| join(list, at));
      way.is_some_and(|way| self.row.speak_of(way))
    };
    has(own, like, at) || !own.is_some_and(|own| own.lacks(at)) && is_named()
  }

  /// The way from the entity.
  fn whole(&self, at: Steps) -> Steps {
    whole(self.list, at)
  }
}

/// The names of the members on a way, with `_` between them: `home_country_id`.
struct Joined(&'static Meta, Steps);

impl fmt::Display for Joined {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let mut of = Some(self.0);
    for (i, hop) in self.1.iter().enumerate() {
      let Some(m) = of.and_then(|of| step(of, hop)) else {
        break;
      };
      f.write_str(if i > 0 { "_" } else { "" })?;
      f.write_str(m.name())?;
      of = m.inside()
    }
    Ok(())
  }
}

/// The name of what belongs to an entity, and has a table or a column elsewhere: `issue_tags`,
/// `issue_project_id`.
struct Belongs(&'static Meta, Steps);

impl fmt::Display for Belongs {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    snake_chars(self.0.name()).try_for_each(|c| f.write_char(c))?;
    write!(f, "_{}", Joined(self.0, self.1))
  }
}

pub(crate) fn step(of: &'static Meta, hop: Hop) -> Option<&'static MemberMeta> {
  let Hop::Member(n) = hop else {
    return None;
  };
  of.members().get(usize::from(n))
}

/// The member at the end of a way, through composites and through the elements of a collection.
pub(crate) fn member(of: &'static Meta, at: Steps) -> Option<&'static MemberMeta> {
  let mut here = (Some(of), None);
  for hop in at.iter() {
    let m = step(here.0?, hop)?;
    here = (m.inside(), Some(m))
  }
  here.1
}

/// What is in a member, if that is a composite, or in an element of the collection where the member
/// is one's. Without a step it is the entity itself, or all of the element.
///
/// The way from the entity can have more than eight steps, so it is gone in two.
pub(crate) fn inside(of: &'static Meta, list: Option<Steps>, at: Steps) -> Option<&'static Meta> {
  let from = match list {
    Some(list) => member(of, list)?.inside()?,
    None => of,
  };
  if at.is_empty() {
    return Some(from);
  }
  member(from, at)?.inside()
}

/// Goes through what a value consists of in a table: itself, or what is in it if it is a composite.
/// A derived member is no part of it. One that lies deeper than a path goes has no column: of its
/// composite no more is known than the way there.
pub(crate) fn leaves(
  inside: Option<&'static Meta>,
  at: Steps,
  f: &mut dyn FnMut(Steps) -> Done,
) -> Done {
  let Some(of) = inside else {
    return f(at);
  };
  for (n, m) in (0..).zip(of.members()) {
    if !m.derived().is_empty() {
      continue;
    }
    let Some(next) = join(at, Steps::one(Hop::Member(n))) else {
      return f(at);
    };
    leaves(m.inside(), next, f)?
  }
  Ok(())
}

/// The same for a set of members, each by its way from the type. What two of them have comes twice.
fn leaves_of(of: &'static Meta, set: &[Steps], f: &mut dyn FnMut(Steps) -> Done) -> Done {
  set
    .iter()
    .try_for_each(|at| leaves(inside(of, None, *at), *at, f))
}

impl<'s, A: Allocator + Clone> Judge<'s, A> {
  fn all(&mut self) -> Done {
    self.for_all()?;
    let (said, engine) = (self.said, self.set.engine);
    let places = 0..u32::try_from(said.len()).map_err(|_| OutOfMemory)?;
    self.set.by_name.room(said.len())?;
    self.set.by_name.extend(places.clone());
    let name = |n: &u32| said[*n as usize].name().both();
    let by_name = |a: &u32, b: &u32| engine.order_tables(name(a), name(b)).then(a.cmp(b));
    self.set.by_name.sort_unstable_by(by_name);

    places.clone().try_for_each(|n| self.words(n))?;
    self.of_words = self.faults.len();
    places.clone().try_for_each(|n| self.columns(n))?;
    places.clone().try_for_each(|n| self.silence(n))?;
    places.clone().try_for_each(|n| self.relations(n))?;
    places.clone().try_for_each(|n| self.indexes(n))?;
    self.same_tables()?;
    places.clone().try_for_each(|n| self.same_columns(n))
  }

  fn alloc(&self) -> A {
    self.set.tables.allocator().clone()
  }

  fn table(&self, n: u32) -> &'s RawTable<A> {
    &self.said[n as usize]
  }

  fn field(&self, n: u32, at: Steps) -> FieldPath {
    FieldPath::new(self.table(n).of(), at)
  }

  /// With no step it is the table as a whole.
  fn place(&self, n: u32, at: Steps) -> Place {
    let member = (!at.is_empty()).then(|| self.field(n, at));
    Place::new(self.table(n).name(), member)
  }

  fn tell(&mut self, n: u32, fault: Fault) -> Done {
    self.faults.tell(n, fault)
  }

  fn find(&self, name: TableName) -> Option<u32> {
    self.mapped(name.both())
  }

  /// The mapping of that name: the part of the database, and the name in it.
  fn mapped(&self, name: (Option<&str>, &str)) -> Option<u32> {
    let (engine, all) = (self.set.engine, &self.set.by_name);
    let order = |n: &u32| engine.order_tables(self.table(*n).name().both(), name);
    Some(all[all.binary_search_by(order).ok()?])
  }

  /// The mapping that this one is like: another of its entity, which speaks for itself.
  fn like(&self, n: u32) -> Option<u32> {
    let table = self.table(n);
    let other = self.find(table.like()?)?;
    let there = self.table(other);
    (other != n && there.of() == table.of() && there.like().is_none()).then_some(other)
  }

  /// What is wrong with it if it is said to be like one of which it cannot be.
  fn unknown_like(&self, n: u32) -> Option<Fault> {
    let name = self.table(n).like().filter(|_| self.like(n).is_none())?;
    let whole = self.place(n, Steps::NONE);
    Some(Fault::Unknown(UnknownFault::new(whole, Word::Like, name)))
  }

  /// The fault that would stand for this one, and with which mapping. What a mapping has from the one
  /// that it is like is judged there. One that is like none of the set lacks the words of that one,
  /// and nothing is told of what they may answer.
  fn stands_for(&self, n: u32, place: u32, fault: Fault) -> Option<(u32, Fault)> {
    // that is no mapping's, and there may be none
    if fault.is_for_all() {
      return None;
    }
    if let Some(unknown) = self.unknown_like(n) {
      return (place as usize >= self.of_words).then_some((n, unknown));
    }
    let other = self.like(n)?;
    let there = fault.moved(self.table(n).name(), self.table(other).name())?;
    let is_own = |member| self.says(n, member, |word| fault.is_of(word));
    (!fault.members().any(is_own)).then_some((other, there))
  }

  /// Whether a mapping says such a word itself, of that member or of the table that has it.
  fn says(&self, n: u32, member: FieldPath, is_it: impl Fn(Word) -> bool) -> bool {
    let (table, at) = (self.table(n), member.at());
    let is_said = |list: Steps, words: &Words<A>| {
      let mut all = words.iter();
      all.any(|(way, said)| whole(Some(list), way) == at && is_it(said.word()))
    };
    let mut lists = (table.elements().iter()).filter(|(list, _)| at.starts_with(list));
    let in_a_list = |(list, own): &(Steps, RawElements<A>)| {
      own.names().any(&is_it) || is_said(*list, own.words())
    };
    member.of() == table.of() && (is_said(Steps::NONE, table.words()) || lists.any(in_a_list))
  }

  /// The two words for the whole set. Whatever comes later is judged with a form that fits.
  fn for_all(&mut self) -> Done {
    if let Some(form) = self.wide.instants()
      && !SetWide::fits_instants(form)
    {
      self.tell(0, Fault::ForAll(ForAllFault::new(Word::WithInstants, form)))?;
      self.wide = self.wide.with_instants(Storage::UnixNs)
    }
    if let Some(form) = self.wide.u64s()
      && !SetWide::fits_u64s(form)
    {
      self.tell(0, Fault::ForAll(ForAllFault::new(Word::WithU64s, form)))?;
      self.wide = self.wide.with_u64s(Storage::I64)
    }
    Ok(())
  }

  fn name(&mut self, n: u32, place: Place, name: &'static str) -> Done {
    if is_name(name) {
      return Ok(());
    }
    self.tell(n, Fault::Name(NameFault::new(place, name)))
  }

  /// What one mapping says, by itself.
  fn words(&mut self, n: u32) -> Done {
    let table = self.table(n);
    let whole = self.place(n, Steps::NONE);
    if let Some(part) = table.name().part() {
      self.name(n, whole, part)?
    }
    self.name(n, whole, table.name().name())?;
    if table.is_like_two() {
      self.tell(n, Fault::Twice(TwiceFault::new(whole, Word::Like)))?
    }
    if let Some(unknown) = self.unknown_like(n) {
      self.tell(n, unknown)?
    }
    self.runs(n, None, Speaker::Row(table))?;
    for (i, (at, elements)) in table.elements().iter().enumerate() {
      let place = self.place(n, *at);
      if table.elements()[..i].iter().any(|(to, _)| to == at) {
        self.tell(n, Fault::Twice(TwiceFault::new(place, Word::Elements)))?;
        continue;
      }
      if table.words().lack(*at) {
        self.tell(
          n,
          Fault::Lacked(LackedFault::new(place, Word::Elements, None)),
        )?
      }
      let parent = elements.parent().unwrap_or_default().iter().copied();
      let names = elements.table().into_iter().chain(elements.position());
      parent
        .chain(names)
        .try_for_each(|name| self.name(n, place, name))?;
      self.runs(n, Some(*at), Speaker::Element(elements))?
    }
    Ok(())
  }

  /// What is said of the members of its rows, or of the elements of one of its collections.
  fn runs(&mut self, n: u32, list: Option<Steps>, own: Speaker<'s, A>) -> Done {
    let (table, words) = (self.table(n), own.words());
    let walk = Walk {
      table: n,
      of: table.of(),
      list,
      row: table.words(),
      own: Some(own),
      like: None,
      first: 0,
    };
    for (at, run) in words.runs() {
      let (place, said) = (self.place(n, walk.whole(at)), run[0].1);
      let word = said.word();
      if run.iter().any(|(_, other)| *other != said) {
        self.tell(n, Fault::Twice(TwiceFault::new(place, word)))?
      }
      if let Said::Column(name) | Said::Presence(name) = said {
        self.name(n, place, name)?
      }
      if table.is_view() && word.is_about_a_table() {
        self.tell(n, Fault::OfView(OfViewFault::new(place, word)))?
      }
      let is_lacks = |way: Steps| way == at && word.is_lacks();
      let lacks = |way: Steps| !is_lacks(way) && words.find(way, Word::Lacks).is_some();
      if begins(at).any(lacks) || list.is_none() && table.elements_lack(at) {
        self.tell(n, Fault::Lacked(LackedFault::new(place, word, None)))?
      }
      if word.is_lacks() && Self::is_of_key(&walk, at)? {
        self.tell(n, Fault::KeyLacked(place))?
      }
    }
    Ok(())
  }

  /// Whether the key of the table has that member, or one that is in it. All of a set's element is a
  /// part of the key of its table.
  fn is_of_key(walk: &Walk<'s, A>, at: Steps) -> Done<bool> {
    let found = Cell::new(false);
    let mut look = |leaf: Steps| {
      found.set(found.get() || leaf.starts_with(&at));
      Ok(())
    };
    match walk.list.map(|list| member(walk.of, list)) {
      None => leaves_of(walk.of, walk.of.key(), &mut look)?,
      Some(m) => {
        let is_set = m.is_some_and(|m| m.list().is_set());
        if is_set {
          leaves(m.and_then(MemberMeta::inside), Steps::NONE, &mut look)?
        }
        found.set(found.get() || at.is_empty())
      }
    }
    Ok(found.get())
  }

  /// The columns of one mapping, and the tables of its collections.
  fn columns(&mut self, n: u32) -> Done {
    let table = self.table(n);
    let like = self.like(n).map(|other| self.table(other));
    let (columns, lists, ends) = (
      self.set.columns.len(),
      self.set.lists.len(),
      self.set.ends.len(),
    );
    let walk = Walk {
      table: n,
      of: table.of(),
      list: None,
      row: table.words(),
      own: Some(Speaker::Row(table)),
      like: like.map(Speaker::Row),
      first: columns,
    };
    self.endless = false;
    self.members(&walk, table.of(), Steps::NONE, false)?;
    let columns = Span::behind(columns, self.set.columns.len())?;
    for i in lists..self.set.lists.len() {
      self.elements(n, i, columns)?
    }
    self.set.ends[ends..].sort_unstable_by(|a, b| order(&a.at, &b.at));
    let mapped = Mapped {
      name: table.name(),
      of: table.of(),
      view: table.is_view(),
      large: table.is_large(),
      columns,
      lists: Span::behind(lists, self.set.lists.len())?,
      ends: Span::behind(ends, self.set.ends.len())?,
      indexes: Span::default(),
    };
    self.set.tables.give(mapped)
  }

  /// The columns of a type's members, and how far they tell a null of the whole. A derived member has
  /// a column too, and tells nothing of it, here as in [`Set::absence`].
  fn members(
    &mut self,
    walk: &Walk<'s, A>,
    of: &'static Meta,
    at: Steps,
    nullable: bool,
  ) -> Done<Told> {
    let mut told = Told::Nothing;
    for (n, m) in (0..).zip(of.members()) {
      let next = join(at, Steps::one(Hop::Member(n)));
      let is_long = self.set.columns.len() - walk.first >= MOST_COLUMNS;
      let Some(next) = next.filter(|_| !is_long && !self.endless) else {
        return self.end_here(walk, at);
      };
      if walk.has(next) {
        let by_this = self.member(walk, m, next, nullable)?;
        if m.derived().is_empty() {
          told = told.max(by_this)
        }
      }
    }
    // the words of a relation stand with the table's own, also where an element has it
    let row = |n| Speaker::Row(self.table(n));
    let (own, like) = (row(walk.table), self.like(walk.table).map(row));
    for n in (0..).take(of.relations().len()) {
      let next = join(at, Steps::one(Hop::Relation(n))).and_then(|at| {
        let list = walk.list.unwrap_or(Steps::NONE);
        join(list, at)
      });
      // one that no query can pass has no other end: it goes over two collections
      if let Some(at) = next.filter(|at| Reach::new(walk.of, *at).is_ok())
        && has(Some(&own), like.as_ref(), at)
      {
        self.set.ends.give(End {
          at,
          to: u32::MAX,
          enforced: false,
          unindexed: false,
        })?
      }
    }
    Ok(told)
  }

  /// Told once for a table: what is in itself comes to this at every turn.
  fn end_here(&mut self, walk: &Walk<'s, A>, at: Steps) -> Done<Told> {
    if !self.endless {
      let place = self.place(walk.table, walk.whole(at));
      self.tell(walk.table, Fault::Endless(place))?;
      self.endless = true
    }
    Ok(Told::Wholly)
  }

  fn member(
    &mut self,
    walk: &Walk<'s, A>,
    m: &'static MemberMeta,
    at: Steps,
    nullable: bool,
  ) -> Done<Told> {
    let own = m.is_nullable();
    if m.list().is_no() {
      return match m.inside() {
        Some(inside) => self.whole(walk, inside, at, own, nullable),
        None => {
          self.scalar(walk, m, at, nullable || own)?;
          Ok(if own { Told::Partly } else { Told::Wholly })
        }
      };
    }
    if walk.list.is_some() {
      let place = self.place(walk.table, walk.whole(at));
      self.tell(walk.table, Fault::Nested(place))?;
      return Ok(Told::Partly);
    }
    let first = self.set.columns.len();
    let told = self.presence(walk, at, own, Told::Partly, nullable, first)?;
    self.set.lists.give(ListTable {
      of: walk.table,
      at,
      part: None,
      name: Label::Stated(""),
      set: m.list().is_set(),
      columns: Span::default(),
      own: Span::default(),
      indexes: Span::default(),
      unindexed: false,
    })?;
    Ok(told)
  }

  /// A composite: the columns of its members, and one for its own null where none of them tells it.
  fn whole(
    &mut self,
    walk: &Walk<'s, A>,
    inside: &'static Meta,
    at: Steps,
    own: bool,
    nullable: bool,
  ) -> Done<Told> {
    let first = self.set.columns.len();
    let told = self.members(walk, inside, at, nullable || own)?;
    self.presence(walk, at, own, told, nullable, first)
  }

  /// How the null of a composite or a collection is told, if it has one that what is in it does not
  /// tell. Its column stands before those of what is in it, at `first`. It answers how far this tells
  /// the null of what is around it.
  fn presence(
    &mut self,
    walk: &Walk<'s, A>,
    at: Steps,
    own: bool,
    told: Told,
    nullable: bool,
    first: usize,
  ) -> Done<Told> {
    if !own || told == Told::Wholly {
      self.idle(walk, at, Word::Presence)?;
      return Ok(if own { Told::Partly } else { told });
    }
    match walk.find(at, Word::Presence) {
      Some(Said::Presence(name)) => {
        self.set.columns.room(1)?;
        let column = Column {
          role: Role::Presence,
          at,
          name: Label::Stated(name),
          form: Form::PRESENCE,
          nullable,
          checked: self.is_checked(walk.table, Storage::Bool),
          values_checked: false,
        };
        self.set.columns.insert(first, column);
        Ok(Told::Wholly)
      }
      // `null_when_empty`, and there is something that can be empty
      Some(_) if told == Told::Partly => Ok(Told::Partly),
      _ => {
        let place = self.place(walk.table, walk.whole(at));
        self.tell(walk.table, Fault::NoPresence(place))?;
        Ok(Told::Wholly)
      }
    }
  }

  /// A word of this mapping's own, if there is one, that says nothing where it stands.
  fn idle(&mut self, walk: &Walk<'s, A>, at: Steps, word: Word) -> Done {
    let Some(said) = walk.own(at, word) else {
      return Ok(());
    };
    let place = self.place(walk.table, walk.whole(at));
    self.tell(walk.table, Fault::Idle(IdleFault::new(place, said.word())))
  }

  fn is_checked(&self, n: u32, form: Storage) -> bool {
    !self.unchecked && !self.table(n).is_view() && is_checked(form)
  }

  /// The column of one value. It shows a null by itself.
  fn scalar(
    &mut self,
    walk: &Walk<'s, A>,
    m: &'static MemberMeta,
    at: Steps,
    nullable: bool,
  ) -> Done {
    self.idle(walk, at, Word::Presence)?;
    let named = match walk.find(at, Word::Stored) {
      Some(Said::Stored(form)) => Some(form),
      _ => None,
    };
    let form = match Form::of(m, named, self.wide) {
      Ok(form) => form,
      Err(why) => {
        let place = self.place(walk.table, walk.whole(at));
        let unfit = UnfitFault::new(place, named, why);
        return self.tell(walk.table, Fault::Unfit(unfit));
      }
    };
    let name = match (walk.find(at, Word::Column), at.len()) {
      (Some(Said::Column(name)), _) => Label::Stated(name),
      (_, 0) => Label::Stated("value"),
      (_, 1) => Label::Stated(m.name()),
      _ => {
        let of = inside(walk.of, walk.list, Steps::NONE);
        self.make(Joined(of.unwrap_or(walk.of), at))?
      }
    };
    if !form.has_checkable_values() {
      self.idle(walk, at, Word::ValuesChecked)?
    }
    let is_said = |word| walk.own(at, word).is_some();
    let checked = self.is_checked(walk.table, form.storage()) && !is_said(Word::Unchecked);
    self.set.columns.give(Column {
      role: Role::Member,
      at,
      name,
      form,
      nullable,
      checked,
      values_checked: is_said(Word::ValuesChecked),
    })
  }

  /// A name for what nobody named.
  fn make(&mut self, name: impl fmt::Display) -> Done<Label> {
    let from = self.names.as_str()?.len();
    write!(self.names, "{name}").map_err(|_| OutOfMemory)?;
    let made = Span::behind(from, self.names.as_str()?.len())?;
    Ok(Label::Made(made))
  }

  /// The table of a collection, whose row has these columns.
  fn elements(&mut self, n: u32, i: usize, row: Span) -> Done {
    let (table, at) = (self.table(n), self.set.lists[i].at);
    let like = self.like(n).map(|other| self.table(other));
    let own = table.elements_of(at);
    let there = like.and_then(|like| like.elements_of(at));
    let Some(m) = member(table.of(), at) else {
      return Ok(());
    };
    // a table has them beside itself, and a view reads those of the one that it is like
    let own_name = own.and_then(RawElements::table);
    let name = own_name.or_else(|| there.and_then(RawElements::table));
    let beside = match like {
      Some(like) if table.is_view() && own_name.is_none() => like,
      _ => table,
    };
    let name = match name {
      Some(name) => Label::Stated(name),
      None => self.make(Belongs(table.of(), at))?,
    };

    let columns = self.set.columns.len();
    self.parent(n, at, own, there, row)?;
    let said = |f: fn(&RawElements<A>) -> Option<&'static str>| {
      own.and_then(f).or_else(|| there.and_then(f))
    };
    let position = said(RawElements::position);
    if !m.list().is_set() {
      self.set.columns.give(Column {
        role: Role::Position,
        at: Steps::NONE,
        name: Label::Stated(position.unwrap_or("position")),
        form: Form::POSITION,
        nullable: false,
        checked: false,
        values_checked: false,
      })?
    } else if own.and_then(RawElements::position).is_some() {
      let idle = IdleFault::new(self.place(n, at), Word::Position);
      self.tell(n, Fault::Idle(idle))?
    }

    let element = self.set.columns.len();
    let walk = Walk {
      table: n,
      of: table.of(),
      list: Some(at),
      row: table.words(),
      own: own.map(Speaker::Element),
      like: there.map(Speaker::Element),
      first: columns,
    };
    let nullable = match m.list() {
      ListKind::List(of) => of.is_nullable(),
      // in a set it is a fault of its own
      _ => false,
    };
    match m.inside() {
      Some(inside) => {
        self.whole(&walk, inside, Steps::NONE, nullable, false)?;
      }
      None => self.scalar(&walk, m, Steps::NONE, nullable)?,
    }
    if m.list().is_set() {
      self.null_in_set(n, m, at, element)?
    }
    let len = self.set.columns.len();
    let list = &mut self.set.lists[i];
    (list.part, list.name) = (beside.name().part(), name);
    (list.columns, list.own) = (Span::behind(columns, len)?, Span::behind(element, len)?);
    list.unindexed = own.is_some_and(RawElements::is_unindexed);
    if list.unindexed && table.is_view() {
      let of_view = OfViewFault::new(self.place(n, at), Word::Unindexed);
      self.tell(n, Fault::OfView(of_view))?
    }
    Ok(())
  }

  /// The columns of an element's table that hold the key of its row, each stored as it is there.
  fn parent(
    &mut self,
    n: u32,
    at: Steps,
    own: Option<&'s RawElements<A>>,
    there: Option<&'s RawElements<A>>,
    row: Span,
  ) -> Done {
    let of = self.table(n).of();
    let own = own.and_then(RawElements::parent);
    let said = own.or_else(|| there.and_then(RawElements::parent));
    // a key can name a member beside what is in it
    let mut key = Vec::new_in(self.alloc());
    leaves_of(of, of.key(), &mut |leaf| match key.contains(&leaf) {
      true => Ok(()),
      false => key.give(leaf),
    })?;
    let parts = key.len();
    for (n, leaf) in key.into_iter().enumerate() {
      let name = match said.and_then(|names| names.get(n)) {
        Some(name) => Label::Stated(name),
        None => self.make(Belongs(of, leaf))?,
      };
      let Some(key) = self.set.column(row, leaf).copied() else {
        continue;
      };
      self.set.columns.give(Column {
        role: Role::Parent,
        name,
        nullable: false,
        values_checked: false,
        ..key
      })?
    }
    if let Some(names) = own.map(<[_]>::len).filter(|names| *names != parts) {
      let count = |n| u32::try_from(n).unwrap_or(u32::MAX);
      let fault = ParentFault::new(self.place(n, at), count(names), count(parts));
      self.tell(n, Fault::Parent(fault))?
    }
    Ok(())
  }

  /// A null has no place in the key of a set's table.
  fn null_in_set(&mut self, n: u32, m: &'static MemberMeta, at: Steps, first: usize) -> Done {
    let is_nullable = |of: ListKind| matches!(of, ListKind::Set(of) if of.is_nullable());
    let mut null = is_nullable(m.list()).then_some(at);
    if null.is_none() {
      let columns = &self.set.columns[first..];
      let nullable = |leaf: Steps| columns.iter().any(|c| c.at == leaf && c.nullable);
      leaves(m.inside(), Steps::NONE, &mut |leaf| {
        if null.is_none() && nullable(leaf) {
          null = Some(whole(Some(at), leaf))
        }
        Ok(())
      })?
    }
    match null {
      Some(at) => self.tell(n, Fault::NullInSet(self.place(n, at))),
      None => Ok(()),
    }
  }
}
