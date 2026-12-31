use super::*;
use crate::{
  Composite, Entity, Link, Many, Parts, Path, Whole,
  fixture::entities::*,
  guard::{Anywhere, ReachedFrom, Ready},
  ops, pair,
  path::{Maybe, Never, Stored},
};
use std::{format, string::String, vec::Vec};

fn agree<T: Held + Members>(n: usize) {
  for row in Dice(1).of::<T>(n) {
    assert_eq!(check_row(&row), Ok(()));
  }
}

#[test]
fn a_row_gives_what_its_type_says() {
  agree::<Project>(50);
  agree::<Issue>(200);
  agree::<User>(50);
  agree::<Desk>(50);
  agree::<Label>(50);
  agree::<Note>(50);
}

/// What stands in it is what a test tells it: at each number a cell, and a collection's elements.
struct Told(fn(u16) -> (Cell<'static>, Option<Vec<Cell<'static>>>));

impl Row for Told {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    self.0(member).0
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    self.0(member).1.map(|all| all.into_iter().any(f))
  }
}

impl Members for Told {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "Told",
    &[
      Path::<Self, i64>::new(0).named("no"),
      Path::<Self, String, Maybe>::new(1).named("title"),
      Path::<Self, crate::List<crate::Nullable<i64>>>::new(2).named("ids"),
      Path::<Self, Whole<IssueKey>>::new(3).named("about"),
    ],
    &[],
  );
}

impl Composite for Told {
  type Ops = ops::Opaque;
}

const NO: Cell<'static> = Cell::Value(crate::ValueRef::Bool(true));
const KEY: Cell<'static> = Cell::Row(&IssueKey {
  project_id: 1,
  no: 2,
});

fn number() -> Cell<'static> {
  Cell::Value(crate::Number::int(7).into())
}

/// As its type says.
fn whole(member: u16) -> (Cell<'static>, Option<Vec<Cell<'static>>>) {
  match member {
    0 => (number(), None),
    2 => (Cell::List, Some([number(), Cell::Null].into())),
    3 => (KEY, None),
    _ => (Cell::Null, None),
  }
}

#[test]
fn a_row_that_breaks_its_word_is_found() {
  macro_rules! said {
    ($($n:literal => $cell:expr, $each:expr;)*) => { [$({
      let row = Told(|member| match member {
        $n => ($cell, $each),
        _ => whole(member),
      });
      check_row(&row).map_err(|e| (e.of(), e.name(), e.fault()))
    }),*] };
  }
  assert_eq!(check_row(&Told(whole)), Ok(()));
  use RowFault::*;
  let told = |name, fault| Err(("Told", Some(name), fault));
  let found = said! {
    0 => Cell::Null, None;
    0 => NO, None;
    0 => KEY, None;
    0 => Cell::List, Some([].into());
    0 => number(), Some([].into());
    1 => number(), None;
    2 => Cell::Null, None;
    2 => Cell::List, None;
    2 => Cell::Null, Some([].into());
    2 => Cell::List, Some([number(), NO].into());
    3 => number(), None;
    3 => Cell::Null, None;
    4 => number(), None;
  };
  let wanted = [
    told("no", Null),
    told("no", Kind),
    told("no", Kind),
    told("no", Kind),
    told("no", Kind),
    told("title", Kind),
    told("ids", Null),
    told("ids", Kind),
    told("ids", Kind),
    told("ids", Kind),
    told("about", Kind),
    told("about", Null),
    Err(("Told", None, Beyond)),
  ];
  assert_eq!(found, wanted);
}

/// It goes on into a composite, and names the member there.
#[test]
fn a_composite_answers_for_its_own_members() {
  let error = check_row(&Strange {
    of: Loose { n: Shaky(-1) },
    ..Strange::default()
  });
  let error = error.unwrap_err();
  assert_eq!(
    (error.of(), error.name(), error.fault()),
    ("Loose", Some("n"), RowFault::Null)
  );
  assert_eq!(
    format!("{error}"),
    "`Loose.n` is said to be never null, and the row gives a null"
  );
}

/// A composite with members that a key and a `unique` may not name.
struct Sorts;

impl Row for Sorts {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 | 1 => number(),
      3 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    (member == 3).then_some(false)
  }
}

impl Members for Sorts {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "Sorts",
    &[
      Path::<Self, i64>::new(0).named("project_id"),
      Path::<Self, i64>::new(1).named("no"),
      Path::<Self, i64, Maybe>::new(2).named("maybe"),
      Path::<Self, crate::List<i64>>::new(3).named("many"),
    ],
    &[],
  );
}

impl Composite for Sorts {
  type Ops = ops::Opaque;
}

/// An entity whose key, `unique` and relation a test chooses. Its one member is a composite, whose
/// members no constant can look at.
macro_rules! entity {
  ($T:ident, $key:expr, [$($unique:expr),*], [$($mine:expr => $its:expr),*]) => {
    struct $T;

    impl Row for $T {
      type Of = Self;

      fn cell(&self, member: u16) -> Cell<'_> {
        if member == 0 {
          Cell::Row(&Sorts)
        } else {
          Cell::Null
        }
      }

      fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        None
      }
    }

    impl $T {
      const LINKS: &'static [crate::RawLink] = &[$({
        let link: Link<$T, Label, Many> = Link::join(0, "tied", &[pair($mine, $its)]);
        link.raw()
      }),*];
    }

    impl Members for $T {
      type Guarding = Ready;
      const PARTS: Parts =
        Parts::new(stringify!($T), &[about::<$T>().named("about")], Self::LINKS);
    }

    impl Entity for $T {
      type Key = i64;
      type KeyPaths = (Path<$T, i64>,);
      const KEY: Self::KeyPaths = ($key,);
      const UNIQUE: &'static [&'static [Steps]] = &[$(&[$unique.steps()]),*];
    }
  };
}

const fn about<T>() -> Path<T, Whole<Sorts>> {
  Path::new(0)
}

/// A member of the composite, whether it has it or not, and whatever it is.
const fn inside<T: Members, K, N: Stored>(number: u16) -> Path<T, K, N>
where
  Anywhere: ReachedFrom<T::Guarding>,
{
  about::<T>().then(Path::<Sorts, K, N>::new(number))
}

entity!(Right, inside(1), [inside::<Right, i64, Never>(0)], [inside::<Right, i64, Never>(1) => Label::ID]);
entity!(NoSuchPart, inside(4), [], []);
entity!(NullPart, inside(2), [], []);
entity!(ListPart, inside(3), [], []);
entity!(
  NoSuchUnique,
  inside(1),
  [inside::<NoSuchUnique, i64, Never>(4)],
  []
);
entity!(
  ListInUnique,
  inside(1),
  [inside::<ListInUnique, i64, Never>(3)],
  []
);
entity!(NoSuchPair, inside(1), [], [inside::<NoSuchPair, i64, Never>(4) => Label::ID]);
entity!(OtherKind, inside(1), [], [inside::<OtherKind, String, Never>(1) => Label::NAME]);

#[test]
fn a_key_a_unique_and_a_pair_name_what_they_may() {
  assert_eq!(check_row(&Right), Ok(()));
  let found = [
    check_row(&NoSuchPart),
    check_row(&NullPart),
    check_row(&ListPart),
    check_row(&NoSuchUnique),
    check_row(&ListInUnique),
    check_row(&NoSuchPair),
    check_row(&OtherKind),
  ];
  let found = found.map(|e| e.map_err(|e| (e.of(), e.name(), e.fault())));
  assert_eq!(
    found,
    [
      Err(("NoSuchPart", None, RowFault::Key)),
      Err(("NullPart", None, RowFault::Key)),
      Err(("ListPart", None, RowFault::Key)),
      Err(("NoSuchUnique", None, RowFault::Unique)),
      Err(("ListInUnique", None, RowFault::Unique)),
      Err(("NoSuchPair", Some("tied"), RowFault::Pair)),
      Err(("OtherKind", Some("tied"), RowFault::Pair)),
    ]
  );
}
