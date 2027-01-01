//! What can be wrong with a set of mappings.
use crate::{Storage, TableName, Word, form::Unfit};
use core::{fmt, iter};
use cribble::{FieldPath, Meta, OutOfMemory, plan::Room};
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

/// A member or a relation, in one of the tables that hold its entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy, new(const, vis = pub(crate)), get(const))]
pub struct Place {
  /// The table.
  table: TableName,
  /// The member or the relation. `None`: the table as a whole.
  member: Option<FieldPath>,
}

impl fmt::Display for Place {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self.member {
      Some(member) => write!(f, "{}: {member}", self.table),
      None => self.table.fmt(f),
    }
  }
}

/// One of the two members that a relation compares, and the form of its column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy, new(const, vis = pub(crate)), get(const))]
pub struct Lies {
  /// The member.
  member: FieldPath,
  /// Its form.
  form: Storage,
}

/// What is wrong with a set of mappings. It prints with the way out.
#[vitrina::variants(suffix = Fault, view(view = copy, new(const, vis = pub(crate)), get(const)))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(unwrap, try_unwrap)]
#[non_exhaustive]
pub enum Fault {
  /// The set names a form for all instants, or for every `u64`, that none of them has.
  ForAll {
    /// The word that names it.
    word: Word,
    /// The form.
    form: Storage,
  },
  /// A member has no form by itself, or was given one that it cannot have.
  Unfit {
    /// The member.
    place: Place,
    /// The form that was given.
    form: Option<Storage>,
    /// Why it cannot have it.
    why: Unfit,
  },
  /// A null that no column shows, and nobody says how it is told. What is derived shows none, and
  /// where a table has nothing else of a composite, only `presence` says it.
  NoPresence(Place),
  /// A word that says nothing where it stands.
  Idle {
    /// Where it stands.
    place: Place,
    /// The word.
    word: Word,
  },
  /// An element of a set, or a member of it, can be null: it is a part of its table's key.
  NullInSet(Place),
  /// A collection in the element of another.
  Nested(Place),
  /// A table lacks a part of its key, or the table of a collection its element.
  KeyLacked(Place),
  /// A word, an index or a relation names what this table lacks.
  Lacked {
    /// What is lacked, and where.
    place: Place,
    /// The word that names it.
    word: Word,
    /// The relation that compares it, if it is one that does.
    relation: Option<FieldPath>,
  },
  /// No table of the set holds the entity to which a relation leads.
  NoTable {
    /// The relation.
    place: Place,
    /// The entity.
    to: &'static Meta,
  },
  /// Several tables of the set hold the entity to which a relation leads, and nobody says which one
  /// is read.
  WhichTable {
    /// The relation.
    place: Place,
    /// The entity.
    to: &'static Meta,
  },
  /// A table is named that is not in the set.
  Unknown {
    /// The relation that is read from it, or the table that is like it.
    place: Place,
    /// The word that names it.
    word: Word,
    /// Its name.
    name: TableName,
  },
  /// Another mapping of the same entity says a name or a form by hand, and this one is silent.
  Unsaid {
    /// The member, or the collection.
    place: Place,
    /// The word.
    word: Word,
    /// The other one.
    other: TableName,
  },
  /// Two tables of one entity would have one table for the elements of both, and nobody says so.
  Shared {
    /// The collection.
    place: Place,
    /// The other table.
    other: TableName,
  },
  /// A relation compares two members that are not stored alike.
  Unlike {
    /// The relation.
    place: Place,
    /// The member that holds the reference.
    mine: Lies,
    /// The one that it names.
    its: Lies,
  },
  /// Two tables have one name.
  SameTable {
    /// The one: a mapping, or a collection's table.
    place: Place,
    /// The other.
    other: Place,
  },
  /// Two columns of one table have one name.
  SameColumn {
    /// The one, by what it holds.
    place: Place,
    /// The other.
    other: FieldPath,
  },
  /// The checks of two columns have one name.
  SameCheck {
    /// The one column, by what it holds.
    place: Place,
    /// The other.
    other: FieldPath,
  },
  /// A name that is empty, or has a control character.
  Name {
    /// What has it.
    place: Place,
    /// The name.
    name: &'static str,
  },
  /// A table is described from two sides, and they do not say the same of a column.
  Disagree {
    /// The one side.
    place: Place,
    /// The other.
    other: Place,
  },
  /// The elements of a collection lie in the table of an entity that has a guard.
  Guarded {
    /// The collection.
    place: Place,
    /// The entity.
    of: &'static Meta,
  },
  /// `parent` gives more or fewer names than the key has parts.
  Parent {
    /// The collection.
    place: Place,
    /// How many names it gives.
    names: u32,
    /// How many there have to be.
    parts: u32,
  },
  /// A word for a table is said of what lies in a view.
  OfView {
    /// Where it stands.
    place: Place,
    /// The word.
    word: Word,
  },
  /// One thing is said twice, and not alike. The table of a collection is said once.
  Twice {
    /// Of what it is said.
    place: Place,
    /// The word.
    word: Word,
  },
  /// A composite is in itself, or the table would have more columns than any database takes.
  Endless(Place),
  /// A `FOREIGN KEY` is wanted where none can stand.
  Unenforceable(Place),
  /// An index pins more than eight members, or sorts by more than eight keys, or by more than 256
  /// with those that the entity's key adds.
  LongIndex(Place),
  /// An index has a key in its order that no query may have either, such as one with a client's null.
  Unsortable(Place),
  /// No memory was left to judge the set. There may be more that is wrong with it.
  OutOfMemory,
}

impl fmt::Display for Fault {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::ForAll(ForAllFault { word, form }) => {
        let of = if word.is_with_instants() {
          "instant"
        } else {
          "`u64`"
        };
        write!(f, "`{word}`: no {of} is stored as `{form}`")
      }
      Self::Unfit(UnfitFault { place, form, why }) => {
        write!(f, "{place} ")?;
        match (form, why) {
          (None, Unfit::NoUnit) => f.write_str(
            "is an instant, and its unit is said nowhere: `with_instants(Storage::UnixMs)` says it \
             for all of them, and `stored` for this one",
          ),
          (None, Unfit::NoWidth) => {
            f.write_str("does not say which numbers it holds: `stored` says how they lie")
          }
          (Some(form), why) => write!(f, "cannot be stored as `{form}`: {why}"),
          (None, why) => write!(f, "has no form: {why}"),
        }
      }
      Self::NoPresence(place) => write!(
        f,
        "{place} can be null, and no column shows it: `presence` gives it one that does, and by \
         `null_when_empty` it is null where nothing is in it, if this table has more of it than \
         what is derived"
      ),
      Self::Idle(IdleFault { place, word }) => {
        write!(f, "{place}: `{word}` says nothing here: ")?;
        f.write_str(match word {
          Word::Position => "a set has no order",
          Word::ValuesChecked => "no check can say more of its values than the one of its form",
          _ => "it is never null, or a column shows it already",
        })
      }
      Self::NullInSet(place) => write!(
        f,
        "{place} can be null, and is a part of the key of a set's table: a list can have nulls"
      ),
      Self::Nested(place) => write!(
        f,
        "{place} is a collection in the element of another, and has no table: `Elements::lacks` \
         leaves it out"
      ),
      Self::KeyLacked(place) => write!(
        f,
        "{place}: no table lacks its key, nor that of a collection its element"
      ),
      Self::Lacked(LackedFault {
        place,
        word,
        relation: None,
      }) => write!(f, "{place} is lacked by this table, and `{word}` names it"),
      Self::Lacked(LackedFault {
        place,
        relation: Some(relation),
        ..
      }) => write!(
        f,
        "{place} is lacked by this table, and {relation} compares it: `lacks` takes the relation \
         out as well, and `reads` names another table for it"
      ),
      Self::NoTable(NoTableFault { place, to }) => write!(
        f,
        "{place} leads to {}, which no table of the set holds: add one, or say `lacks`",
        to.name()
      ),
      Self::WhichTable(WhichTableFault { place, to }) => write!(
        f,
        "{place} leads to {}, which several tables of the set hold: `reads` says which one",
        to.name()
      ),
      Self::Unknown(UnknownFault { place, word, name }) => {
        write!(f, "{place}: `{word}` names {name}, ")?;
        f.write_str(if word.is_like() {
          "which is no other table of this entity in the set, or is itself like another"
        } else {
          "which is not in the set"
        })
      }
      Self::Unsaid(UnsaidFault { place, word, other }) => write!(
        f,
        "{place}: {other} holds the same entity, and says `{word}` of it: say it here too, the same \
         or another, or `like` that one"
      ),
      Self::Shared(SharedFault { place, other }) => write!(
        f,
        "{place}: {other} holds the same entity, and one table would have the elements of both: \
         `Elements::table` gives each its own, or the same to both if they share it"
      ),
      Self::Unlike(UnlikeFault { place, mine, its }) => write!(
        f,
        "{place} compares {}, stored as `{}`, with {}, stored as `{}`: no two cells would be equal",
        mine.member, mine.form, its.member, its.form
      ),
      Self::SameTable(SameTableFault { place, other }) => write!(
        f,
        "{place} and {other}: the two tables have one name, and one of them needs another"
      ),
      Self::SameColumn(SameColumnFault { place, other }) => write!(
        f,
        "{place} and {other}: the two columns have one name, and one of them needs another"
      ),
      Self::SameCheck(SameCheckFault { place, other }) => write!(
        f,
        "{place} and {other}: the checks of the two columns would have one name, and another name \
         of a column gives another"
      ),
      Self::Name(NameFault { place, name }) => write!(
        f,
        "{place}: {name:?} is no name, since it is empty or has a control character"
      ),
      Self::Disagree(DisagreeFault { place, other }) => write!(
        f,
        "{place} and {other} lie in one table, and the two do not say the same of a column"
      ),
      Self::Guarded(GuardedFault { place, of }) => write!(
        f,
        "{place}: its elements are rows of {}, which has a guard, and are read past it: \
         `Elements::seen_with_parent` says why that is right",
        of.name()
      ),
      Self::Parent(ParentFault {
        place,
        names,
        parts,
      }) => write!(
        f,
        "{place}: `parent` gives {names} names, and the key has {parts} columns"
      ),
      Self::OfView(OfViewFault { place, word }) => write!(
        f,
        "{place}: `{word}` is about a table, and this lies in a view: say it of the table beneath"
      ),
      Self::Twice(TwiceFault { place, word }) => {
        write!(f, "{place}: `{word}` is said twice")?;
        f.write_str(if word.is_elements() {
          ""
        } else {
          ", and not alike"
        })
      }
      Self::Endless(place) => write!(
        f,
        "{place} is in itself, or has more than 32,767 columns, the most that any build of SQLite \
         takes: `lacks` ends it"
      ),
      Self::Unenforceable(place) => write!(
        f,
        "{place}: a FOREIGN KEY is a reference that this table or one of its collections holds, to \
         the key or a `unique` of a table in the same part of the database, with each column once, \
         and neither end is a view: if another table holds it, say it there"
      ),
      Self::LongIndex(place) => write!(
        f,
        "{place}: an index pins at most eight members, and sorts by at most eight keys, or 256 with \
         those that the entity's key adds"
      ),
      Self::Unsortable(place) => write!(
        f,
        "{place}: an index cannot go by this key, which no query may have either, such as one with a \
         client's null: `asc` or `desc`, and `nulls_first` or `nulls_last`, say all that it needs"
      ),
      Self::OutOfMemory => {
        f.write_str("no memory was left to judge the set, and there may be more that is wrong")
      }
    }
  }
}

impl Fault {
  /// The same of the table `to`, where this is said of `from`. `None`: it is about a word that no
  /// mapping has from another one, or asks for such a word.
  pub(crate) fn moved(mut self, from: TableName, to: TableName) -> Option<Self> {
    let places = match &mut self {
      Self::Unfit(UnfitFault { place, .. })
      | Self::Lacked(LackedFault {
        place,
        relation: Some(_),
        ..
      })
      | Self::NoTable(NoTableFault { place, .. })
      | Self::Unlike(UnlikeFault { place, .. })
      | Self::SameColumn(SameColumnFault { place, .. })
      | Self::SameCheck(SameCheckFault { place, .. })
      | Self::NoPresence(place)
      | Self::NullInSet(place)
      | Self::Nested(place)
      | Self::Endless(place) => [Some(place), None],
      Self::SameTable(SameTableFault { place, other })
      | Self::Disagree(DisagreeFault { place, other }) => [Some(place), Some(other)],
      _ => return None,
    };
    for place in places.into_iter().flatten().filter(|p| p.table == from) {
      place.table = to
    }
    Some(self)
  }

  /// Whether a word can be what is wrong.
  pub(crate) fn is_of(&self, word: Word) -> bool {
    let names = || {
      matches!(
        word,
        Word::Column | Word::Presence | Word::Parent | Word::Position
      )
    };
    match self {
      Self::Unfit(_) | Self::Unlike(_) => word.is_stored(),
      Self::NoPresence(_) => word.is_null_when_empty(),
      Self::Lacked(_) => word.is_lacks(),
      Self::SameTable(_) => word.is_table(),
      Self::SameColumn(_) | Self::SameCheck(_) => names(),
      Self::Disagree(_) => word.is_stored() || names(),
      _ => false,
    }
  }

  /// The members of which it tells.
  pub(crate) fn members(&self) -> impl Iterator<Item = FieldPath> {
    let two = match self {
      Self::Unfit(UnfitFault { place, .. })
      | Self::Lacked(LackedFault { place, .. })
      | Self::NoPresence(place) => [place.member, None],
      Self::Unlike(UnlikeFault { mine, its, .. }) => [Some(mine.member), Some(its.member)],
      Self::SameColumn(SameColumnFault { place, other })
      | Self::SameCheck(SameCheckFault { place, other }) => [place.member, Some(*other)],
      Self::SameTable(SameTableFault { place, other })
      | Self::Disagree(DisagreeFault { place, other }) => [place.member, other.member],
      _ => [None, None],
    };
    two.into_iter().flatten()
  }

  /// Whether a member has no column since this is wrong with it, or with all that is around it.
  pub(crate) fn takes_column(&self, member: FieldPath) -> bool {
    match self {
      Self::Unfit(fault) => fault.place.member == Some(member),
      Self::Endless(_) => true,
      _ => false,
    }
  }
}

/// Everything that is wrong with a set of mappings, table by table, in the order in which they were
/// added. It prints a line for each.
pub struct Faults<A: Allocator = Global> {
  // each with its table's place, and its own
  all: Vec<(u32, u32, Fault), A>,
  lost: bool,
}

impl<A: Allocator> Faults<A> {
  pub(crate) fn new_in(alloc: A) -> Self {
    Self {
      all: Vec::new_in(alloc),
      lost: false,
    }
  }

  /// One more, which stands with that table.
  pub(crate) fn tell(&mut self, table: u32, fault: Fault) -> Result<(), OutOfMemory> {
    let place = self.all.len() as u32;
    self.all.give((table, place, fault))
  }

  /// There may be more, and no memory to say so.
  pub(crate) fn lose(&mut self) {
    self.lost = true
  }

  /// They are told table by table, and each once: `other` says for one of a table, by its place among
  /// all, which other one would stand for it, and with which table.
  pub(crate) fn settle(&mut self, other: impl Fn(u32, u32, Fault) -> Option<(u32, Fault)>) {
    (self.all).sort_unstable_by_key(|(table, place, _)| (*table, *place));
    let mut n = 0;
    while let Some((table, place, fault)) = self.all.get(n) {
      let other = other(*table, *place, *fault);
      if other.is_some_and(|(table, other)| self.has(table, |fault| *fault == other)) {
        self.all.remove(n);
      } else {
        n += 1
      }
    }
  }

  /// Whether one like that stands with that table already.
  pub(crate) fn has(&self, table: u32, is_it: impl Fn(&Fault) -> bool) -> bool {
    (self.all.iter()).any(|(n, _, fault)| *n == table && is_it(fault))
  }

  /// Each of them.
  pub fn iter(&self) -> impl Iterator<Item = Fault> {
    let lost = self.lost.then_some(Fault::OutOfMemory);
    let all = self.all.iter().map(|(.., fault)| *fault);
    all.chain(lost)
  }

  /// How many they are.
  pub fn len(&self) -> usize {
    self.all.len() + usize::from(self.lost)
  }

  /// Whether there is none. No set is refused without one.
  pub fn is_empty(&self) -> bool {
    self.len() == 0
  }
}

impl<A: Allocator> fmt::Display for Faults<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let lines = iter::once("").chain(iter::repeat("\n"));
    let mut all = lines.zip(self.iter());
    all.try_for_each(|(line, fault)| write!(f, "{line}{fault}"))
  }
}

impl<A: Allocator> fmt::Debug for Faults<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_list().entries(self.iter()).finish()
  }
}

impl<A: Allocator> core::error::Error for Faults<A> {}
