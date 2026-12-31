//! The entities of this crate's tests, as another crate has them.
use cribble::{
  BadValue, Borrows, Filter, Guarded, Holds, LiftIn, Nanos, Number, Scalar, Unstorable, ValueRef,
  kind, ops,
};
use std::{boxed::Box, collections::BTreeSet, string::String, vec::Vec};

/// An instant, in milliseconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct At(pub(crate) i64);

impl Scalar for At {
  type Value = Self;
  type Kind = kind::Time;
  type Ops = ops::Ordered;

  fn lower(v: &Self) -> Nanos {
    Nanos::new(i128::from(v.0) * 1_000_000)
  }
}

impl Borrows<Self> for At {
  fn lower_borrowed(v: &Self) -> Nanos {
    Self::lower(v)
  }

  fn storable_borrowed(v: &Self) -> Result<(), Unstorable> {
    Self::storable(v)
  }
}

impl<A> LiftIn<A> for At {
  fn lift_in(v: ValueRef<'_>, _: &A) -> Result<Self, BadValue> {
    let ValueRef::Time(v) = v else {
      return Err(BadValue::Form("an instant"));
    };
    let ms = i64::try_from(v.get() / 1_000_000);
    ms.map(Self).map_err(|_| BadValue::Range)
  }
}

/// An amount of nine digits, two of them behind the point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cents(pub(crate) i32);

impl Scalar for Cents {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;

  const HOLDS: Holds = Holds::decimal(9, 2);

  fn lower(v: &Self) -> Number<'_> {
    Number::int(v.0.into()).over(2)
  }
}

impl Borrows<Self> for Cents {
  fn lower_borrowed(v: &Self) -> Number<'_> {
    Self::lower(v)
  }

  fn storable_borrowed(v: &Self) -> Result<(), Unstorable> {
    Self::storable(v)
  }
}

impl<A> LiftIn<A> for Cents {
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<Self, BadValue> {
    i32::lift_in(v, alloc).map(Self)
  }
}

/// A number whose type does not say which ones it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Any(pub(crate) i64);

impl Scalar for Any {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;

  fn lower(v: &Self) -> Number<'_> {
    Number::int(v.0.into())
  }
}

impl<A> LiftIn<A> for Any {
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<Self, BadValue> {
    i64::lift_in(v, alloc).map(Self)
  }
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Eq, Ord, cribble::Scalar)]
pub(crate) struct ProjectId(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(store = number)]
pub(crate) enum State {
  #[cribble(number = 1)]
  Todo,
  #[cribble(number = 2)]
  Done,
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
pub(crate) enum Colour {
  Red,
  DarkBlue,
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(flags(READ = 1, WRITE = 2, ADMIN = 0x40))]
pub(crate) struct Rights(pub(crate) u8);

#[derive(cribble::Entity)]
#[cribble(unguarded, backref(issues = Issue::PROJECT), backref(plan = Plan::PROJECT, one))]
pub(crate) struct Project {
  #[cribble(key)]
  pub(crate) id: ProjectId,
  #[cribble(unique, max = 80)]
  pub(crate) name: String,
  pub(crate) opened: At,
  pub(crate) colour: Colour,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, key(project_id, no))]
#[cribble(ref(parent = Issue, by(project_id, parent_no)))]
#[cribble(backref(parts = Issue::PARENT))]
#[cribble(backref(tied = Board::TIES.each(Tie::ISSUE)))]
#[cribble(join(plan = Plan, one, on(project_id = project_id)))]
pub(crate) struct Issue {
  // the key has its parts in another order
  pub(crate) no: i64,
  #[cribble(ref(project = Project))]
  pub(crate) project_id: ProjectId,
  pub(crate) parent_no: Option<i64>,
  pub(crate) title: Option<String>,
  pub(crate) state: State,
  pub(crate) budget: Option<Cents>,
  pub(crate) hash: u128,
  pub(crate) seen: Option<At>,
  pub(crate) tags: Vec<String>,
  #[cribble(ref(watched = Project))]
  pub(crate) watches: BTreeSet<ProjectId>,
  pub(crate) phones: Option<Vec<Phone>>,
  pub(crate) home: Option<Home>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
pub(crate) struct Phone {
  pub(crate) kind: Option<String>,
  pub(crate) number: String,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
pub(crate) struct Home {
  pub(crate) city: Option<String>,
  #[cribble(ref(owner = Project))]
  pub(crate) owner_id: Option<ProjectId>,
  pub(crate) spot: Option<Spot>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
pub(crate) struct Spot {
  pub(crate) x: f64,
  pub(crate) y: f64,
}

#[derive(cribble::Entity)]
#[cribble(guarded, ref(issue = Issue, by(project_id, issue_no)))]
pub(crate) struct Comment {
  #[cribble(key)]
  pub(crate) id: i64,
  pub(crate) project_id: ProjectId,
  pub(crate) issue_no: i64,
  pub(crate) body: String,
}

impl Guarded for Comment {
  type By = i64;

  fn guard(by: &i64) -> Filter<Self> {
    Comment::ID.gt(*by)
  }
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
pub(crate) struct Plan {
  #[cribble(key)]
  pub(crate) id: i32,
  #[cribble(unique, ref(project = Project))]
  pub(crate) project_id: ProjectId,
  pub(crate) amount: Cents,
}

/// Its elements refer to rows of another table.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
pub(crate) struct Board {
  #[cribble(key)]
  pub(crate) name: String,
  pub(crate) ties: Vec<Tie>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ref(issue = Issue, by(project_id, no)))]
pub(crate) struct Tie {
  pub(crate) project_id: ProjectId,
  pub(crate) no: Option<i64>,
  pub(crate) at: Option<At>,
}

/// One of each form that a type has by itself, and a name of three parts.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
pub(crate) struct HTTPLogLine {
  #[cribble(key, bytes)]
  pub(crate) digest: [u8; 16],
  pub(crate) ok: bool,
  pub(crate) took: f64,
  pub(crate) letter: char,
  pub(crate) rights: Rights,
  pub(crate) size: i128,
  #[cribble(nullable(bytes), max = 1000)]
  pub(crate) body: Option<Vec<u8>>,
  pub(crate) shift: Shift,
  pub(crate) shifts: Vec<Option<Shift>>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
pub(crate) struct Shift {
  pub(crate) start: i64,
  pub(crate) end: i64,
  #[cribble(derived(start, end))]
  pub(crate) hours: i64,
}

/// A number that says nothing of its width.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
pub(crate) struct Meter {
  #[cribble(key)]
  pub(crate) id: i64,
  pub(crate) value: Any,
}

/// None of its collections has a table before a word is said of it.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
pub(crate) struct Album {
  #[cribble(key)]
  pub(crate) id: i64,
  pub(crate) notes: Vec<Option<Note>>,
  pub(crate) marks: BTreeSet<Mark>,
  pub(crate) tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
pub(crate) struct Note {
  pub(crate) text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, PartialOrd, Eq, Ord, cribble::Composite)]
pub(crate) struct Mark {
  pub(crate) name: String,
  pub(crate) colour: Option<String>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
pub(crate) struct Track {
  pub(crate) title: String,
  pub(crate) singers: Vec<String>,
}

/// It holds itself.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
pub(crate) struct Nest {
  #[cribble(key)]
  pub(crate) id: i64,
  pub(crate) inner: Option<Box<Egg>>,
}

#[derive(Clone, cribble::Composite)]
pub(crate) struct Egg {
  pub(crate) size: i64,
  pub(crate) inner: Option<Box<Egg>>,
}
