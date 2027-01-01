//! Entities written by hand: between them, one of each shape that a member or a relation can have.
use crate::{enums::*, guard::*, ops, path::*, *};
use core::{
  marker::PhantomData,
  sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
use std::{boxed::Box, string::String, vec::Vec};

/// A small source of numbers that is the same in every run.
pub(crate) struct Dice(pub(crate) u64);

impl Dice {
  pub(crate) fn roll(&mut self, sides: u64) -> u64 {
    self.0 ^= self.0 << 13;
    self.0 ^= self.0 >> 7;
    self.0 ^= self.0 << 17;
    self.0 % sides
  }

  pub(crate) fn of<T: Held>(&mut self, n: usize) -> Vec<T> {
    (0..n).map(|_| T::some(self)).collect()
  }
}

/// What `each` of a row by hand does with its elements, and what it says then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Loop {
  /// As it should: it stops at the first true, and says whether there was one.
  Right,
  /// It goes on, and says that.
  OnRight,
  /// It goes on, and says that nothing was true.
  OnFalse,
  /// It goes on, and says what the last one was.
  OnLast,
  /// It goes on, and says that there is no collection.
  OnNone,
  /// It stops, and says that nothing was true.
  StopFalse,
  /// It stops, and says that there is no collection.
  StopNone,
  /// It says that one was true, always.
  True,
}

impl Loop {
  pub(crate) const ALL: [Self; 8] = [
    Self::Right,
    Self::OnRight,
    Self::OnFalse,
    Self::OnLast,
    Self::OnNone,
    Self::StopFalse,
    Self::StopNone,
    Self::True,
  ];

  /// Whether it says that there is no collection, though it shows one.
  pub(crate) const fn is_none(self) -> bool {
    matches!(self, Self::OnNone | Self::StopNone)
  }

  fn each(self, ids: &[i64], f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    let one = |id: &i64| f(Cell::Value(Number::int((*id).into()).into()));
    let goes_on = matches!(
      self,
      Self::OnRight | Self::OnFalse | Self::OnLast | Self::OnNone
    );
    let (met, last) = if goes_on {
      let said: Vec<bool> = ids.iter().map(one).collect();
      (said.contains(&true), said.last() == Some(&true))
    } else {
      let met = ids.iter().any(one);
      (met, met)
    };
    match self {
      Self::Right | Self::OnRight => Some(met),
      Self::OnLast => Some(last),
      Self::OnFalse | Self::StopFalse => Some(false),
      Self::OnNone | Self::StopNone => None,
      Self::True => Some(true),
    }
  }
}

/// A row by hand of an entity whose member 0 is its key, here 1, and whose member 1 is a list of ids.
pub(crate) struct Listed<E>(
  pub(crate) &'static [i64],
  pub(crate) Loop,
  PhantomData<fn() -> E>,
);

impl<E> Listed<E> {
  pub(crate) const fn new(ids: &'static [i64], how: Loop) -> Self {
    Self(ids, how, PhantomData)
  }
}

impl<E: Members> Row for Listed<E> {
  type Of = E;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(1).into()),
      1 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    if member == 1 {
      self.1.each(self.0, f)
    } else {
      None
    }
  }
}

/// Texts that a fold, a prefix or the end of the alphabet could get wrong.
pub(crate) const TEXTS: &[&str] = &[
  "",
  "a",
  "A",
  "ab",
  "aB",
  "b",
  "ba",
  "é",
  "É",
  "a\u{D7FF}",
  "a\u{E000}",
  "a\u{10FFFF}",
  "\u{10FFFF}",
  "\u{10FFFF}a",
];

/// How a field is read, and some value of it out of a few, so that rows meet.
pub(crate) trait Held {
  fn cell(&self) -> Cell<'_>;

  fn each(&self, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }

  fn some(dice: &mut Dice) -> Self;
}

impl<T: Held> Held for Option<T> {
  fn cell(&self) -> Cell<'_> {
    self.as_ref().map_or(Cell::Null, Held::cell)
  }

  fn each(&self, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    self.as_ref().and_then(|v| v.each(f))
  }

  fn some(dice: &mut Dice) -> Self {
    (dice.roll(3) > 0).then(|| T::some(dice))
  }
}

impl<T: Held> Held for Vec<T> {
  fn cell(&self) -> Cell<'_> {
    Cell::List
  }

  fn each(&self, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    Some(self.iter().any(|v| f(v.cell())))
  }

  fn some(dice: &mut Dice) -> Self {
    let n = dice.roll(4) as usize;
    dice.of(n)
  }
}

impl<T: Held> Held for Box<T> {
  fn cell(&self) -> Cell<'_> {
    (**self).cell()
  }

  fn some(dice: &mut Dice) -> Self {
    Box::new(T::some(dice))
  }
}

macro_rules! held {
  ($($t:ty, $dice:ident => $some:expr;)*) => { $(impl Held for $t {
    fn cell(&self) -> Cell<'_> {
      Cell::Value(<$t>::lower(self).into())
    }

    fn some($dice: &mut Dice) -> Self {
      $some
    }
  })* };
}

held! {
  bool, dice => dice.roll(2) == 0;
  i64, dice => dice.roll(4) as i64;
  f64, dice => dice.roll(4) as f64 / 2.0;
  String, dice => TEXTS[dice.roll(TEXTS.len() as u64) as usize].into();
  State, dice => [State::Todo, State::Done, State::Other(7)][dice.roll(3) as usize].clone();
  Size, dice => Size(State::some(dice));
  Rights, dice => Rights(dice.roll(8) as u32);
  Wide, dice => Wide {
    negative: dice.roll(2) == 0,
    limbs: [0; 2].map(|_| [0, 0, 1, 1 << 63, u64::MAX][dice.roll(5) as usize]),
  };
  Secret, dice => Secret(String::some(dice));
}

/// Stored by name, and open: a number that it does not know has no name.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum State {
  #[default]
  Todo,
  Done,
  Other(u32),
}

impl Scalar for State {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Equal;
  const ENUM: Option<&'static EnumMeta> = Some(
    &EnumMeta::by_name(
      "state",
      &[
        EnumValue::new("todo").with_number(1),
        EnumValue::new("done").with_number(2),
      ],
    )
    .with_unknown::<u32>(),
  );

  fn lower(v: &Self) -> &str {
    match v {
      Self::Todo => "todo",
      Self::Done => "done",
      Self::Other(_) => NO_NAME,
    }
  }

  fn storable(v: &Self) -> Result<(), Unstorable> {
    match v {
      Self::Other(n) => Err(Unstorable::no_name("state", *n)),
      _ => Ok(()),
    }
  }
}

/// The same with an order, so that it can stand in a key.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Size(pub(crate) State);

impl Scalar for Size {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Ordered;
  const ENUM: Option<&'static EnumMeta> = State::ENUM;

  fn lower(v: &Self) -> &str {
    State::lower(&v.0)
  }

  fn storable(v: &Self) -> Result<(), Unstorable> {
    State::storable(&v.0)
  }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rights(pub(crate) u32);

impl Scalar for Rights {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Flags;
  const HOLDS: Holds = Holds::flags(0b111);

  fn lower(v: &Self) -> Number<'_> {
    Number::int(i128::from(v.0))
  }
}

/// Flags of 128 bits and a sign, which has no limb of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Wide {
  pub(crate) negative: bool,
  pub(crate) limbs: [u64; 2],
}

impl Limbs for Wide {
  fn negative(&self) -> bool {
    self.negative
  }

  fn limbs(&self) -> usize {
    2
  }

  fn limb(&self, i: usize) -> u64 {
    self.limbs[i]
  }
}

impl Scalar for Wide {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Flags;
  const HOLDS: Holds = Holds::signed(129);

  fn lower(v: &Self) -> Number<'_> {
    Number::wide(v)
  }
}

/// Nothing can be asked of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Secret(pub(crate) String);

impl Scalar for Secret {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Opaque;
  const LENGTH: Length = Length::at_most(64);

  fn lower(v: &Self) -> &str {
    &v.0
  }
}

/// A type with members: its fields, its constants, how it is read, and what it says of itself.
macro_rules! members {
  ($T:ident: $guarding:ty {
    $($n:literal $C:ident $f:ident: $t:ty => $k:ty, $null:ident $(, $with:ident($($arg:tt)*))*;)+
  } [$($r:expr),*] $($more:ident($($of:tt)*))*) => {
    #[derive(Clone, Debug, Default, PartialEq)]
    pub(crate) struct $T {
      $(pub(crate) $f: $t),+
    }

    impl $T {
      $(pub(crate) const $C: Path<$T, $k, $null> = Path::new($n);)+
    }

    impl Row for $T {
      type Of = Self;

      fn cell(&self, member: u16) -> Cell<'_> {
        match member {
          $($n => Held::cell(&self.$f),)+
          _ => Cell::Null,
        }
      }

      fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        match member {
          $($n => Held::each(&self.$f, f),)+
          _ => None,
        }
      }
    }

    impl Held for $T {
      fn cell(&self) -> Cell<'_> {
        Cell::Row(self)
      }

      fn some(dice: &mut Dice) -> Self {
        Self { $($f: Held::some(dice)),+ }
      }
    }

    impl Members for $T {
      type Guarding = $guarding;
      const PARTS: Parts = Parts::new(
        stringify!($T),
        &[$($T::$C.named(stringify!($f))$(.$with($($arg)*))*),+],
        &[$($r.raw()),*],
      )$(.$more($($of)*))*;
    }
  };
}

macro_rules! keyed {
  ($T:ident, $value:ty, ($($C:ident: $k:ty),+) $(, unique $unique:expr)?) => {
    impl Entity for $T {
      type Key = $value;
      type KeyPaths = ($(Path<$T, $k>,)+);
      const KEY: Self::KeyPaths = ($($T::$C,)+);
      $(const UNIQUE: &'static [&'static [Steps]] = $unique;)?
    }
  };
}

pub(crate) use {keyed, members};

/// Who asks.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Viewer {
  pub(crate) tenant: i64,
}

macro_rules! by_tenant {
  ($($T:ident)*) => { $(impl Guarded for $T {
    type By = Viewer;
    fn guard(by: &Viewer) -> Filter<Self> {
      $T::TENANT.eq(by.tenant)
    }
  })* };
}

pub(crate) use by_tenant;

by_tenant!(Project Issue Desk User Key);

members!(Project: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 TENANT tenant: i64 => i64, Never, with_policy(PolicyWord::Restricted);
  2 NAME name: String => String, Never, with_max(200), with_was(&["title"]);
  3 LEAD_ID lead_id: Option<i64> => i64, Maybe;
} [Project::LEAD, Project::ISSUES] with_was(&["Board"]) with_revision(2));

keyed!(Project, i64, (ID: i64));

impl Project {
  pub(crate) const LEAD: Link<Project, User, One> =
    Link::reference(0, "lead", &[pair(Project::LEAD_ID, User::KEY.0)]);
  pub(crate) const ISSUES: Link<Project, Issue, Many> = Issue::PROJECT.back(1, "issues");
}

// A key of two parts, one of them a reference; a reference to itself that shares that part; stored
// lists of keys, and of composites that hold one; composites that hold a reference and a list.
members!(Issue: NeedsGuard<Viewer> {
  0 PROJECT_ID project_id: i64 => i64, Never;
  1 NO no: i64 => i64, Never;
  2 TENANT tenant: i64 => i64, Never;
  3 TITLE title: Option<String> => String, Maybe, with_nulls(NullPlace::Last), with_client_nulls();
  4 STATE state: State => State, Never;
  5 PARENT_NO parent_no: Option<i64> => i64, Maybe;
  6 LABEL_IDS label_ids: Vec<Option<i64>> => Set<Nullable<i64>>, Never;
  7 TIES ties: Vec<Tie> => List<Whole<Tie>>, Never;
  8 FILED filed: Option<Place> => Whole<Place>, Maybe;
  9 TAGS tags: Option<Vec<String>> => List<String>, Maybe;
  10 RIGHTS rights: Rights => Rights, Never;
  11 SHIFT shift: Option<Shift> => Whole<Shift>, Maybe;
  12 TOKEN token: Secret => Secret, Never, with_max(32);
  13 BATCH batch: Batch => Whole<Batch>, Never;
  14 BATCHES batches: Vec<Batch> => List<Whole<Batch>>, Never;
} [
  Issue::PROJECT,
  Issue::PARENT,
  Issue::PARTS,
  Issue::LABELS,
  Issue::TIED,
  Issue::TIED_FROM,
  Issue::NAMESAKES,
  Issue::NAMED
]);

keyed!(Issue, (i64, i64), (PROJECT_ID: i64, NO: i64));

impl Issue {
  pub(crate) const PROJECT: Link<Issue, Project, One> =
    Link::reference(0, "project", &[pair(Issue::PROJECT_ID, Project::KEY.0)]);
  pub(crate) const PARENT: Link<Issue, Issue, One> = Link::reference(
    1,
    "parent",
    &[
      pair(Issue::PROJECT_ID, Issue::KEY.0),
      pair(Issue::PARENT_NO, Issue::KEY.1),
    ],
  );
  pub(crate) const PARTS: Link<Issue, Issue, Many> = Issue::PARENT.back(2, "parts");
  pub(crate) const LABELS: Link<Issue, Label, Many> = Link::references(
    3,
    "labels",
    Issue::LABEL_IDS,
    &[pair(Issue::LABEL_IDS.item(), Label::KEY.0)],
  );
  pub(crate) const TIED: Link<Issue, Issue, Many> = Link::references(
    4,
    "tied",
    Issue::TIES,
    &[
      pair(Tie::KEY.then(IssueKey::PROJECT_ID), Issue::KEY.0),
      pair(Tie::KEY.then(IssueKey::NO), Issue::KEY.1),
    ],
  );

  /// Back from a reference that an element holds.
  pub(crate) const TIED_FROM: Link<Issue, Issue, Many> =
    Issue::TIES.each(Tie::ISSUE).back(5, "tied_from");

  /// Equal members, and no reference.
  pub(crate) const NAMESAKES: Link<Issue, User, Many> =
    Link::join(6, "namesakes", &[pair(Issue::TITLE, User::NAME)]);
  pub(crate) const NAMED: Link<Issue, Label, Many> =
    Link::join(7, "named", &[pair(Issue::TITLE, Label::NAME)]);
}

// A key of several parts as one value.
members!(IssueKey: Anywhere {
  0 PROJECT_ID project_id: i64 => i64, Never;
  1 NO no: i64 => i64, Never;
} []);

members!(Tie: Inside<Viewer> {
  0 KEY key: IssueKey => Whole<IssueKey>, Never;
  1 NOTE note: Option<String> => String, Maybe;
} [Tie::ISSUE]);

impl Tie {
  pub(crate) const ISSUE: Link<Tie, Issue, One> = Link::reference(
    0,
    "issue",
    &[
      pair(Tie::KEY.then(IssueKey::PROJECT_ID), Issue::KEY.0),
      pair(Tie::KEY.then(IssueKey::NO), Issue::KEY.1),
    ],
  );
}

// Every member may be null, so nothing in it says whether it is there.
members!(Place: Inside<Viewer> {
  0 CITY city: Option<String> => String, Maybe, with_policy(PolicyWord::Restricted);
  1 KEEPER_ID keeper_id: Option<i64> => i64, Maybe;
  2 STATE state: Option<State> => State, Maybe;
} [Place::KEEPER]);

impl Place {
  pub(crate) const KEEPER: Link<Place, User, One> =
    Link::reference(0, "keeper", &[pair(Place::KEEPER_ID, User::KEY.0)]);
}

// Closed, with an open member in it: its relation says no word, and so is restricted.
members!(Batch: Anywhere {
  0 LABEL_IDS label_ids: Vec<i64> => List<i64>, Never, with_policy(PolicyWord::Open);
} [Batch::LABELS] closed());

impl Batch {
  pub(crate) const LABELS: Link<Batch, Label, Many> = Link::references(
    0,
    "labels",
    Batch::LABEL_IDS,
    &[pair(Batch::LABEL_IDS.item(), Label::KEY.0)],
  );
}

members!(Shift: Anywhere {
  0 START start: i64 => i64, Never;
  1 END end: i64 => i64, Never;
} []);

impl Ranged for Shift {
  type Point = i64;
  const START: Path<Self, i64> = Shift::START;
  const END: Path<Self, i64> = Shift::END;
}

// A member that follows from others, and one that holds a composite.
members!(Price: Inside<Viewer> {
  0 NET net: i64 => i64, Never;
  1 TAX tax: Option<i64> => i64, Maybe;
  2 SUM sum: Option<i64> => i64, Maybe, with_derived(&[0, 1]);
  3 AT at: Option<Place> => Whole<Place>, Maybe;
} []);

members!(Span: Anywhere {
  0 FROM from: Option<i64> => i64, Maybe;
  1 TO to: i64 => i64, Never;
} []);

// It holds itself, and so has no longest path.
members!(Deep: Anywhere {
  0 INNER inner: Option<Box<Deep>> => Whole<Deep>, Maybe;
  1 N n: i64 => i64, Never;
} []);

// It holds itself, once and in a collection. Its relations start seven and eight steps away.
members!(Nest: Anywhere {
  0 INNER inner: Option<Box<Nest>> => Whole<Nest>, Maybe;
  1 N n: i64 => i64, Never;
  2 ALL all: Vec<Nest> => List<Whole<Nest>>, Never;
} [Nest::NEAR, Nest::FAR]);

impl Nest {
  const THREE: Path<Nest, Whole<Nest>, Maybe> = Nest::INNER.then(Nest::INNER).then(Nest::INNER);
  const SIX: Path<Nest, Whole<Nest>, Maybe> = Nest::THREE.then(Nest::THREE);
  pub(crate) const NEAR: Link<Nest, Label, Many> =
    Link::join(0, "near", &[pair(Nest::SIX.then(Nest::N), Label::ID)]);
  pub(crate) const FAR: Link<Nest, Label, Many> = Link::join(
    1,
    "far",
    &[pair(Nest::SIX.then(Nest::INNER).then(Nest::N), Label::ID)],
  );
}

/// A composite with one in it, and a number that follows from that one.
pub(crate) struct Around<T>(PhantomData<fn() -> T>);

impl<T> Around<T> {
  pub(crate) const MARK: Path<Self, i64> = Path::new(1);
}

impl<T: 'static> Row for Around<T> {
  type Of = Self;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Null
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl<T: Composite> Members for Around<T> {
  type Guarding = Inside<Viewer>;
  const PARTS: Parts = Parts::new(
    "Around",
    &[
      Path::<Self, Whole<T>>::new(0).named("of"),
      Self::MARK.named("mark").with_derived(&[0]),
    ],
    &[],
  );
}

impl<T: Composite> Composite for Around<T> {
  type Ops = ops::Opaque;
}

type Four<T> = Around<Around<Around<Around<T>>>>;
type Fifteen<T> = Four<Four<Four<Around<Around<Around<T>>>>>>;

/// So many of them, one in the other.
pub(crate) type SixtyThree<T> = Fifteen<Fifteen<Fifteen<Fifteen<Around<Around<Around<T>>>>>>>;

macro_rules! composites {
  ($($T:ident $ops:ident)*) => { $(impl Composite for $T {
    type Ops = ops::$ops;
  })* };
}

composites!(IssueKey Ordered Tie Equal Place Equal Batch Opaque Shift Equal Price Equal);

composites!(Span Equal Deep Equal Nest Opaque);

// Its own key names its user, so it is the user's only one. `pass` may be null, and names one row.
members!(Desk: NeedsGuard<Viewer> {
  0 OWNER_ID owner_id: i64 => i64, Never, with_policy(PolicyWord::Restricted);
  1 TENANT tenant: i64 => i64, Never;
  2 PASS pass: Option<i64> => i64, Maybe;
  3 PRICE price: Price => Whole<Price>, Never;
  4 MARK mark: i64 => i64, Never, with_derived(&[0]);
} [Desk::OWNER, Desk::TWIN, Desk::OWNERS, Desk::MARKED]);

keyed!(Desk, i64, (OWNER_ID: i64), unique &[&[Desk::PASS.steps()]]);

impl Desk {
  pub(crate) const OWNER: Link<Desk, User, One> =
    Link::reference(0, "owner", &[pair(Desk::OWNER_ID, User::KEY.0)]);

  /// To one, by a `unique` that may hold nulls.
  pub(crate) const TWIN: Link<Desk, Desk, One> =
    Link::join_one(1, "twin", &[pair(Desk::PASS, Desk::PASS)]);

  /// Restricted on both sides.
  pub(crate) const OWNERS: Link<Desk, Desk, Many> =
    Link::join(2, "owners", &[pair(Desk::OWNER_ID, Desk::OWNER_ID)]);

  /// By a member that follows from a restricted one.
  pub(crate) const MARKED: Link<Desk, User, Many> =
    Link::join(3, "marked", &[pair(Desk::MARK, User::ID)]);
}

members!(User: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 TENANT tenant: i64 => i64, Never;
  2 NAME name: String => String, Never;
  3 HOME home: Place => Whole<Place>, Never;
  4 WORK work: Option<Place> => Whole<Place>, Maybe, with_policy(PolicyWord::Restricted);
  5 HEIGHT height: f64 => f64, Never;
  6 TOWN town: String => String, Never, with_derived(&[3]);
} [User::DESK, User::KEEPS, User::WORKED_BY, User::LEADS, User::TOWNS]);

keyed!(User, i64, (ID: i64));

impl User {
  pub(crate) const DESK: Link<User, Desk, One> = Desk::OWNER.back_to_one(0, "desk");

  /// Back through a composite, once for each place where it stands.
  pub(crate) const KEEPS: Link<User, User, Many> = User::HOME.to(Place::KEEPER).back(1, "keeps");
  pub(crate) const WORKED_BY: Link<User, User, Many> =
    User::WORK.to(Place::KEEPER).back(2, "worked_by");
  pub(crate) const LEADS: Link<User, Project, Many> = Project::LEAD.back(3, "leads").open();

  /// By a member that follows from a composite with a restricted one in it.
  pub(crate) const TOWNS: Link<User, User, Many> =
    Link::join(4, "towns", &[pair(User::TOWN, User::NAME)]);
}

// Its guard asks for a row of another guarded entity.
members!(Memo: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 PROJECT_ID project_id: Option<i64> => i64, Maybe;
  2 TEXT text: String => String, Never;
} [Memo::PROJECT, Memo::BESIDE]);

keyed!(Memo, i64, (ID: i64));

impl Memo {
  pub(crate) const PROJECT: Link<Memo, Project, One> =
    Link::reference(0, "project", &[pair(Memo::PROJECT_ID, Project::KEY.0)]);
  pub(crate) const BESIDE: Link<Memo, Memo, Many> =
    Link::join(1, "beside", &[pair(Memo::PROJECT_ID, Memo::PROJECT_ID)]);
}

impl Guarded for Memo {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    match by.tenant {
      // more than a filter may hold
      i64::MIN => Memo::ID.is_in(0..),
      // many rows behind one
      i64::MAX => Memo::BESIDE.any(Memo::ID.eq(1)),
      tenant => Memo::PROJECT.then(Project::TENANT).eq(tenant),
    }
  }
}

// Its guard asks for the keys that a viewer does not see, and one of them hides it if it is sealed. So
// it is seen where those keys are asked for as they are, and hidden keys stand behind one that is seen.
members!(Vault: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
} [Vault::KEYS]);

keyed!(Vault, i64, (ID: i64));

impl Vault {
  pub(crate) const KEYS: Link<Vault, Key, Many> = Key::VAULT.back(0, "keys");
}

impl Guarded for Vault {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Vault::KEYS.none(Key::TENANT.ne(by.tenant).and(Key::SEALED.eq(true)))
  }
}

members!(Key: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 VAULT_ID vault_id: Option<i64> => i64, Maybe;
  2 TENANT tenant: i64 => i64, Never;
  3 SEALED sealed: bool => bool, Never;
} [Key::VAULT]);

keyed!(Key, i64, (ID: i64));

impl Key {
  pub(crate) const VAULT: Link<Key, Vault, One> =
    Link::reference(0, "vault", &[pair(Key::VAULT_ID, Vault::KEY.0)]);
}

// Its guard asks nothing of the heap.
members!(Sprint: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 TENANT tenant: i64 => i64, Never;
} []);

keyed!(Sprint, i64, (ID: i64));

impl GuardIn for Sprint {
  type By = Viewer;

  fn guard_in<'m>(by: &Viewer, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    Sprint::TENANT.within(memory).eq(by.tenant)
  }
}

// No guard, and closed: what does not say `open` is restricted.
members!(Label: Ready {
  0 ID id: i64 => i64, Never, with_policy(PolicyWord::Open);
  1 NAME name: String => String, Never;
  2 SPAN span: Option<Span> => Whole<Span>, Maybe;
} [Label::SAME, Label::ALIKE, Label::NOTES, Label::SPANS, Label::BADGES] closed());

keyed!(Label, i64, (ID: i64));

impl Label {
  pub(crate) const SAME: Link<Label, Label, Many> =
    Link::join(0, "same", &[pair(Label::ID, Label::ID)]);
  pub(crate) const ALIKE: Link<Label, Label, Many> =
    Link::join(1, "alike", &[pair(Label::NAME, Label::NAME)]).open();
  pub(crate) const NOTES: Link<Label, Note, Many> =
    Link::join(2, "notes", &[pair(Label::ID, Note::FROM)]);

  /// One pair of two composites, which may be null, and may have a null in them.
  pub(crate) const SPANS: Link<Label, Label, Many> =
    Link::join(3, "spans", &[pair(Label::SPAN, Label::SPAN)]).open();

  /// A key there is an element by itself.
  pub(crate) const BADGES: Link<Label, Badge, Many> = Badge::LABELS.back(4, "badges");
}

// No guard. Its flags are wider than any number of std's, and its labels are elements without members.
members!(Badge: Ready {
  0 ID id: i64 => i64, Never;
  1 LABEL_IDS label_ids: Vec<i64> => List<i64>, Never;
  2 BITS bits: Wide => Wide, Never;
  3 MORE more: Option<Wide> => Wide, Maybe;
} [Badge::LABELS]);

keyed!(Badge, i64, (ID: i64));

impl Badge {
  pub(crate) const LABELS: Link<Badge, Label, Many> = Link::references(
    0,
    "labels",
    Badge::LABEL_IDS,
    &[pair(Badge::LABEL_IDS.item(), Label::KEY.0)],
  );
}

// No guard, and a composite in it whose reference leads to a guarded entity. No path of it reaches
// that one; a way without its type does.
members!(Open: Ready {
  0 ID id: i64 => i64, Never;
  1 PLACE place: Option<Place> => Whole<Place>, Maybe;
} []);

keyed!(Open, i64, (ID: i64));

// A key of a whole composite and of a member inside another.
members!(Note: Ready {
  0 ABOUT about: IssueKey => Whole<IssueKey>, Never;
  1 SHIFT shift: Shift => Whole<Shift>, Never;
  2 STATE state: State => State, Never;
  3 DEEP deep: Deep => Whole<Deep>, Never;
  4 DEPTH depth: i64 => i64, Never, with_derived(&[3]);
} [Note::ALIKE, Note::AS_DEEP, Note::LABELS, Note::AS_LOW]);

keyed!(Note, (IssueKey, i64), (ABOUT: Whole<IssueKey>, FROM: i64));

impl Note {
  pub(crate) const FROM: Path<Note, i64> = Note::SHIFT.then(Shift::START);

  /// A pair of an enum, which may have no stored form, and one of two composites.
  pub(crate) const ALIKE: Link<Note, Note, Many> = Link::join(
    0,
    "alike",
    &[
      pair(Note::STATE, Note::STATE),
      pair(Note::ABOUT, Note::ABOUT),
    ],
  );

  /// A whole that has no end.
  pub(crate) const AS_DEEP: Link<Note, Note, Many> =
    Link::join(1, "as_deep", &[pair(Note::DEEP, Note::DEEP)]);

  /// The closed type is at the other end.
  pub(crate) const LABELS: Link<Note, Label, Many> = Label::NOTES.back(2, "labels");

  /// By a member that follows from the whole without an end.
  pub(crate) const AS_LOW: Link<Note, Note, Many> =
    Link::join(3, "as_low", &[pair(Note::DEPTH, Note::DEPTH)]);
}

// A `Row` that breaks its word: a member is null that never is, of another shape than its path, or
// of another kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Shaky(pub(crate) i64);

impl Held for Shaky {
  fn cell(&self) -> Cell<'_> {
    match self.0 {
      -1 => Cell::Null,
      -2 => Cell::Row(&IssueKey {
        project_id: 0,
        no: 0,
      }),
      -3 => Cell::Value(ValueRef::Text("three")),
      _ => self.0.cell(),
    }
  }

  fn some(dice: &mut Dice) -> Self {
    Self(i64::some(dice))
  }
}

members!(Loose: Anywhere {
  0 N n: Shaky => i64, Never;
} []);

composites!(Loose Ordered);

members!(Strange: Ready {
  0 NO no: i64 => i64, Never;
  1 OF of: Loose => Whole<Loose>, Never;
  2 AT at: Shaky => Whole<Loose>, Never;
  3 BY by: Option<Loose> => Whole<Loose>, Maybe;
} [Strange::SAME]);

keyed!(Strange, (i64, Loose, i64), (NO: i64, OF: Whole<Loose>, NO: i64));

impl Strange {
  pub(crate) const SAME: Link<Strange, Strange, Many> =
    Link::join(0, "same", &[pair(Strange::AT, Strange::AT)]);
}

// What lies in its one member is not marked, and the member is.
members!(Shelf: Anywhere {
  0 SPAN span: Span => Whole<Span>, Never, with_policy(PolicyWord::Restricted);
} []);

composites!(Shelf Equal);

// A key of a composite that may break its word, of an enum, which may have no stored form, and of a
// text. One member follows from what is restricted two composites below.
members!(Word: Ready {
  0 OF of: Loose => Whole<Loose>, Never;
  1 SIZE size: Size => Size, Never;
  2 TEXT text: String => String, Never;
  3 SHELF shelf: Shelf => Whole<Shelf>, Never;
  4 BEHIND behind: i64 => i64, Never, with_derived(&[3]);
  5 SPAN span: Span => Whole<Span>, Never, with_policy(PolicyWord::Restricted);
  6 LENGTH length: i64 => i64, Never, with_derived(&[5]);
  7 SHIFT shift: Shift => Whole<Shift>, Never;
  8 ABOUT about: IssueKey => Whole<IssueKey>, Never;
  9 LETTERS letters: Vec<String> => List<String>, Never, with_derived(&[2]);
} [Word::SAME, Word::ALIKE]);

keyed!(Word, (Loose, Size, String), (OF: Whole<Loose>, SIZE: Size, TEXT: String));

impl Word {
  /// The key against the key.
  pub(crate) const SAME: Link<Word, Word, Many> = Link::join(
    0,
    "same",
    &[
      pair(Word::OF, Word::OF),
      pair(Word::SIZE, Word::SIZE),
      pair(Word::TEXT, Word::TEXT),
    ],
  );
  pub(crate) const ALIKE: Link<Word, Word, Many> =
    Link::join(1, "alike", &[pair(Word::TEXT, Word::TEXT)]);
}

/// A row that counts how often it is read.
pub(crate) struct Counted<'a, E>(pub(crate) E, pub(crate) &'a AtomicUsize);

impl<E: Row> Row for Counted<'_, E> {
  type Of = E::Of;

  fn cell(&self, member: u16) -> Cell<'_> {
    self.1.fetch_add(1, Relaxed);
    self.0.cell(member)
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    self.1.fetch_add(1, Relaxed);
    self.0.each(member, f)
  }
}

/// Of these paths none says what stands there.
pub(crate) mod odd {
  use super::*;
  use std::{string::String, vec::Vec};

  members!(Near: Ready {
    0 ID id: i64 => i64, Never;
    1 SPAN span: Option<Span> => Whole<Span>, Maybe;
  } [Near::MORE, Near::OTHER, Near::NOWHERE, Near::ALIKE, Near::IN_LIST]);
  members!(Odd: Ready {
    0 ID id: i64 => i64, Never;
    1 AT at: i64 => i64, Never;
    2 NAME name: String => String, Never;
    3 SHIFT shift: Shift => Whole<Shift>, Never;
    4 IDS ids: Vec<i64> => List<i64>, Never;
    5 TOKEN token: Secret => Secret, Never;
    6 SPANS spans: Vec<Span> => List<Whole<Span>>, Never;
  } [Odd::FEWER, Odd::LISTED, Odd::PASSED, Odd::HIDDEN, Odd::HIDES]);
  keyed!(Near, i64, (ID: i64));
  keyed!(Odd, i64, (ID: i64));

  impl Near {
    pub(crate) const MORE: Link<Near, Odd, Many> = Link::join(
      0,
      "more",
      &[pair(Near::SPAN, Path::<Odd, Whole<Span>>::new(1))],
    );
    pub(crate) const OTHER: Link<Near, Odd, Many> =
      Link::join(1, "other", &[pair(Near::ID, Path::<Odd, i64>::new(2))]);
    pub(crate) const NOWHERE: Link<Near, Odd, Many> =
      Link::join(2, "nowhere", &[pair(Near::ID, Path::<Odd, i64>::new(9))]);
    /// Another composite, which has as many members.
    pub(crate) const ALIKE: Link<Near, Odd, Many> = Link::join(
      3,
      "alike",
      &[pair(Near::SPAN, Path::<Odd, Whole<Span>>::new(3))],
    );
    /// Many values on the far side.
    pub(crate) const IN_LIST: Link<Near, Odd, Many> =
      Link::join(4, "in_list", &[pair(Near::ID, Path::<Odd, i64>::new(4))]);
  }

  impl Odd {
    pub(crate) const FEWER: Link<Odd, Near, Many> = Link::join(
      0,
      "fewer",
      &[pair(Path::<Odd, Whole<Span>>::new(1), Near::SPAN)],
    );
    /// Many values on this side.
    pub(crate) const LISTED: Link<Odd, Near, Many> =
      Link::join(1, "listed", &[pair(Path::<Odd, i64>::new(4), Near::ID)]);
    /// A way through a collection, as if it were a composite.
    pub(crate) const PASSED: Link<Odd, Near, Many> = Link::join(
      2,
      "passed",
      &[pair(
        Path::<Odd, Whole<Span>>::new(6).then(Span::TO),
        Near::ID,
      )],
    );
    /// Nothing can be asked of the member, on this side and on the far one.
    pub(crate) const HIDDEN: Link<Odd, Odd, Many> =
      Link::join(3, "hidden", &[pair(Path::<Odd, String>::new(5), Odd::NAME)]);
    pub(crate) const HIDES: Link<Odd, Odd, Many> =
      Link::join(4, "hides", &[pair(Odd::NAME, Path::<Odd, String>::new(5))]);
  }
}
