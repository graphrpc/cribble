use super::*;
use crate::{
  Composite, Entity, Link, List, Many, Number, One, Parts, Path, Scalar, ValueRef, Whole,
  fixture::entities::*,
  guard::{Anywhere, ReachedFrom, Ready},
  kind, ops, pair,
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

struct OpaqueId(i64);

impl Scalar for OpaqueId {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Opaque;

  fn lower(v: &Self) -> Number<'_> {
    Number::int(v.0.into())
  }
}

struct BadOwnerList {
  id: i64,
  owner_ids: Vec<i64>,
}

impl BadOwnerList {
  const ID: Path<Self, i64> = Path::new(0);
  const OWNER_IDS: Path<Self, List<i64>> = Path::new(1);
  const OWNER_BY_LIST: Link<Self, Label, One> = Link::reference(
    0,
    "owner_by_list",
    &[pair(Path::<Self, i64>::new(1), Label::ID)],
  );
}

impl Row for BadOwnerList {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    match member {
      1 => Some(
        self
          .owner_ids
          .iter()
          .any(|v| f(Cell::Value(Number::int((*v).into()).into()))),
      ),
      _ => None,
    }
  }
}

impl Members for BadOwnerList {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "BadOwnerList",
    &[Self::ID.named("id"), Self::OWNER_IDS.named("owner_ids")],
    &[Self::OWNER_BY_LIST.raw()],
  );
}

impl Entity for BadOwnerList {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
}

struct BadOwnerOpaque {
  id: i64,
  secret_owner: OpaqueId,
}

impl BadOwnerOpaque {
  const ID: Path<Self, i64> = Path::new(0);
  const SECRET_OWNER: Path<Self, OpaqueId> = Path::new(1);
  const OWNER_BY_OPAQUE: Link<Self, Label, One> = Link::reference(
    0,
    "owner_by_opaque",
    &[pair(Path::<Self, i64>::new(1), Label::ID)],
  );
}

impl Row for BadOwnerOpaque {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => Cell::Value(Number::int(self.secret_owner.0.into()).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for BadOwnerOpaque {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "BadOwnerOpaque",
    &[
      Self::ID.named("id"),
      Self::SECRET_OWNER.named("secret_owner"),
    ],
    &[Self::OWNER_BY_OPAQUE.raw()],
  );
}

impl Entity for BadOwnerOpaque {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
}

#[test]
fn relation_rejects_collection_and_opaque_holding_sides() {
  let by_list = check_row(&BadOwnerList {
    id: 1,
    owner_ids: std::vec![10, 20],
  })
  .unwrap_err();
  assert_eq!(
    (by_list.of(), by_list.name(), by_list.fault()),
    ("BadOwnerList", Some("owner_by_list"), RowFault::Pair)
  );

  let by_opaque = check_row(&BadOwnerOpaque {
    id: 1,
    secret_owner: OpaqueId(10),
  })
  .unwrap_err();
  assert_eq!(
    (by_opaque.of(), by_opaque.name(), by_opaque.fault()),
    ("BadOwnerOpaque", Some("owner_by_opaque"), RowFault::Pair)
  );
}

struct LineItem {
  id: i64,
}

impl LineItem {
  const ID: Path<Self, i64> = Path::new(0);
}

impl Row for LineItem {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for LineItem {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new("LineItem", &[Self::ID.named("id")], &[]);
}

impl Composite for LineItem {
  type Ops = ops::Opaque;
}

struct OrderDetails {
  lines: Vec<LineItem>,
}

impl OrderDetails {
  const LINES: Path<Self, List<Whole<LineItem>>> = Path::new(0);
}

impl Row for OrderDetails {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    match member {
      0 => Some(self.lines.iter().any(|line| f(Cell::Row(line)))),
      _ => None,
    }
  }
}

impl Members for OrderDetails {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new("OrderDetails", &[Self::LINES.named("lines")], &[]);
}

impl Composite for OrderDetails {
  type Ops = ops::Opaque;
}

struct KeyThroughList {
  details: OrderDetails,
}

impl KeyThroughList {
  const DETAILS: Path<Self, Whole<OrderDetails>> = Path::new(0);
  const THROUGH_LIST: Path<Self, i64> = Path::<Self, Whole<OrderDetails>>::new(0)
    .then(Path::<OrderDetails, Whole<LineItem>>::new(0))
    .then(LineItem::ID);
}

impl Row for KeyThroughList {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Row(&self.details),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for KeyThroughList {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new("KeyThroughList", &[Self::DETAILS.named("details")], &[]);
}

impl Entity for KeyThroughList {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::THROUGH_LIST,);
}

struct UniqueThroughList {
  id: i64,
  details: OrderDetails,
}

impl UniqueThroughList {
  const ID: Path<Self, i64> = Path::new(0);
  const DETAILS: Path<Self, Whole<OrderDetails>> = Path::new(1);
  const THROUGH_LIST: Path<Self, i64> = Path::<Self, Whole<OrderDetails>>::new(1)
    .then(Path::<OrderDetails, Whole<LineItem>>::new(0))
    .then(LineItem::ID);
}

impl Row for UniqueThroughList {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => Cell::Row(&self.details),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for UniqueThroughList {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "UniqueThroughList",
    &[Self::ID.named("id"), Self::DETAILS.named("details")],
    &[],
  );
}

impl Entity for UniqueThroughList {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
  const UNIQUE: &'static [&'static [Steps]] = &[&[Self::THROUGH_LIST.steps()]];
}

struct PairThroughList {
  id: i64,
  details: OrderDetails,
}

impl PairThroughList {
  const ID: Path<Self, i64> = Path::new(0);
  const DETAILS: Path<Self, Whole<OrderDetails>> = Path::new(1);
  const THROUGH_LIST: Path<Self, i64> = Path::<Self, Whole<OrderDetails>>::new(1)
    .then(Path::<OrderDetails, Whole<LineItem>>::new(0))
    .then(LineItem::ID);
  const BY_LINE: Link<Self, Label, Many> =
    Link::join(0, "by_line", &[pair(Self::THROUGH_LIST, Label::ID)]);
}

impl Row for PairThroughList {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => Cell::Row(&self.details),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for PairThroughList {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "PairThroughList",
    &[Self::ID.named("id"), Self::DETAILS.named("details")],
    &[Self::BY_LINE.raw()],
  );
}

impl Entity for PairThroughList {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
}

#[test]
fn key_unique_and_pair_reject_intermediate_collection_hops() {
  let details = || OrderDetails {
    lines: std::vec![LineItem { id: 1 }, LineItem { id: 2 }],
  };

  let key_err = check_row(&KeyThroughList { details: details() }).unwrap_err();
  assert_eq!(
    (key_err.of(), key_err.name(), key_err.fault()),
    ("KeyThroughList", None, RowFault::Key)
  );

  let unique_err = check_row(&UniqueThroughList {
    id: 1,
    details: details(),
  })
  .unwrap_err();
  assert_eq!(
    (unique_err.of(), unique_err.name(), unique_err.fault()),
    ("UniqueThroughList", None, RowFault::Unique)
  );

  let pair_err = check_row(&PairThroughList {
    id: 1,
    details: details(),
  })
  .unwrap_err();
  assert_eq!(
    (pair_err.of(), pair_err.name(), pair_err.fault()),
    ("PairThroughList", Some("by_line"), RowFault::Pair)
  );
}

struct WrongNestedKeyKind;

impl Row for WrongNestedKeyKind {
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

impl Members for WrongNestedKeyKind {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new("WrongNestedKeyKind", &[about::<Self>().named("about")], &[]);
}

impl Entity for WrongNestedKeyKind {
  type Key = String;
  type KeyPaths = (Path<Self, String>,);
  const KEY: Self::KeyPaths = (inside::<Self, String, Never>(1),);
}

struct OtherOrderedKey {
  a: i64,
}

impl OtherOrderedKey {
  const A: Path<Self, i64> = Path::new(0);
}

impl Row for OtherOrderedKey {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.a.into()).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for OtherOrderedKey {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new("OtherOrderedKey", &[Self::A.named("a")], &[]);
}

impl Composite for OtherOrderedKey {
  type Ops = ops::Ordered;
}

struct WrongCompositeKey {
  key: IssueKey,
}

impl Row for WrongCompositeKey {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Row(&self.key),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for WrongCompositeKey {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "WrongCompositeKey",
    &[Path::<Self, Whole<IssueKey>>::new(0).named("key")],
    &[],
  );
}

impl Entity for WrongCompositeKey {
  type Key = OtherOrderedKey;
  type KeyPaths = (Path<Self, Whole<OtherOrderedKey>>,);
  const KEY: Self::KeyPaths = (Path::<Self, Whole<OtherOrderedKey>>::new(0),);
}

#[test]
fn key_rejects_mismatched_kind_and_composite_type() {
  let nested = check_row(&WrongNestedKeyKind).unwrap_err();
  assert_eq!(
    (nested.of(), nested.name(), nested.fault()),
    ("WrongNestedKeyKind", None, RowFault::Key)
  );

  let composite = check_row(&WrongCompositeKey {
    key: IssueKey {
      project_id: 1,
      no: 2,
    },
  })
  .unwrap_err();
  assert_eq!(
    (composite.of(), composite.name(), composite.fault()),
    ("WrongCompositeKey", None, RowFault::Key)
  );
}

struct BrokenAddress {
  postcode: String,
}

impl BrokenAddress {
  const POSTCODE: Path<Self, String> = Path::new(0);
  const COUNTRY: Link<Self, Label, One> =
    Link::reference(0, "country", &[pair(Path::<Self, i64>::new(0), Label::ID)]);
}

impl Row for BrokenAddress {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(ValueRef::Text(&self.postcode)),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for BrokenAddress {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "BrokenAddress",
    &[Self::POSTCODE.named("postcode")],
    &[Self::COUNTRY.raw()],
  );
}

impl Composite for BrokenAddress {
  type Ops = ops::Opaque;
}

struct OrderWithBrokenAddress {
  id: i64,
  address: Option<BrokenAddress>,
}

impl OrderWithBrokenAddress {
  const ID: Path<Self, i64> = Path::new(0);
  const ADDRESS: Path<Self, Whole<BrokenAddress>, Maybe> = Path::new(1);
}

impl Row for OrderWithBrokenAddress {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => self.address.as_ref().map_or(Cell::Null, |a| Cell::Row(a)),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for OrderWithBrokenAddress {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "OrderWithBrokenAddress",
    &[Self::ID.named("id"), Self::ADDRESS.named("address")],
    &[],
  );
}

impl Entity for OrderWithBrokenAddress {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
}

#[test]
fn nested_composite_relations_are_checked_when_present_and_skipped_when_absent() {
  let present = check_row(&OrderWithBrokenAddress {
    id: 1,
    address: Some(BrokenAddress {
      postcode: String::from("0150"),
    }),
  })
  .unwrap_err();
  assert_eq!(
    (present.of(), present.name(), present.fault()),
    ("BrokenAddress", Some("country"), RowFault::Pair)
  );

  // A composite not present on this row is not looked at.
  assert_eq!(
    check_row(&OrderWithBrokenAddress {
      id: 1,
      address: None,
    }),
    Ok(())
  );
}

struct IgnoringEach {
  cells: [Cell<'static>; 2],
}

impl Row for IgnoringEach {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    match member {
      0 => {
        let _ = f(self.cells[0]);
        Some(f(self.cells[1]))
      }
      _ => None,
    }
  }
}

impl Members for IgnoringEach {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "IgnoringEach",
    &[Path::<Self, List<i64>>::new(0).named("ids")],
    &[],
  );
}

impl Composite for IgnoringEach {
  type Ops = ops::Opaque;
}

#[test]
fn non_short_circuiting_each_keeps_first_fault() {
  let null_then_valid = check_row(&IgnoringEach {
    cells: [Cell::Null, number()],
  })
  .unwrap_err();
  assert_eq!(
    (
      null_then_valid.of(),
      null_then_valid.name(),
      null_then_valid.fault()
    ),
    ("IgnoringEach", Some("ids"), RowFault::Null)
  );

  let wrong_kind_then_valid = check_row(&IgnoringEach {
    cells: [NO, number()],
  })
  .unwrap_err();
  assert_eq!(
    (
      wrong_kind_then_valid.of(),
      wrong_kind_then_valid.name(),
      wrong_kind_then_valid.fault()
    ),
    ("IgnoringEach", Some("ids"), RowFault::Kind)
  );

  let null_then_wrong_kind = check_row(&IgnoringEach {
    cells: [Cell::Null, NO],
  })
  .unwrap_err();
  assert_eq!(
    (
      null_then_wrong_kind.of(),
      null_then_wrong_kind.name(),
      null_then_wrong_kind.fault()
    ),
    ("IgnoringEach", Some("ids"), RowFault::Null)
  );
}

struct ExtraMembers {
  extra_cell_at_1: bool,
  extra_each_at_1: bool,
  extra_cell_at_2: bool,
}

impl Row for ExtraMembers {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => number(),
      1 if self.extra_cell_at_1 => number(),
      2 if self.extra_cell_at_2 => number(),
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    match member {
      1 if self.extra_each_at_1 => Some(false),
      _ => None,
    }
  }
}

impl Members for ExtraMembers {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "ExtraMembers",
    &[Path::<Self, i64>::new(0).named("id")],
    &[],
  );
}

impl Composite for ExtraMembers {
  type Ops = ops::Opaque;
}

#[test]
fn beyond_checks_both_cell_and_each_at_first_undeclared_number() {
  let each_at_1 = check_row(&ExtraMembers {
    extra_cell_at_1: false,
    extra_each_at_1: true,
    extra_cell_at_2: false,
  })
  .unwrap_err();
  assert_eq!(
    (each_at_1.of(), each_at_1.name(), each_at_1.fault()),
    ("ExtraMembers", None, RowFault::Beyond)
  );

  let cell_at_1 = check_row(&ExtraMembers {
    extra_cell_at_1: true,
    extra_each_at_1: false,
    extra_cell_at_2: false,
  })
  .unwrap_err();
  assert_eq!(
    (cell_at_1.of(), cell_at_1.name(), cell_at_1.fault()),
    ("ExtraMembers", None, RowFault::Beyond)
  );

  // Only the first number past the declared members is probed.
  assert_eq!(
    check_row(&ExtraMembers {
      extra_cell_at_1: false,
      extra_each_at_1: false,
      extra_cell_at_2: true,
    }),
    Ok(())
  );
}

/// A list that may be missing.
mod maybe {
  use crate::{fixture::entities::*, guard::*, path::*, *};
  use std::vec::Vec;

  members!(Box: Ready {
    0 ID id: i64 => i64, Never;
    1 IDS ids: Option<Vec<i64>> => List<i64>, Maybe;
  } []);
  keyed!(Box, i64, (ID: i64));
}

/// The list is missing by its cell, and shows an element.
struct Ghost(Loop);

impl Row for Ghost {
  type Of = maybe::Box;

  fn cell(&self, member: u16) -> Cell<'_> {
    if member == 0 { number() } else { Cell::Null }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    Listed::<maybe::Box>::new(&[1], self.0).each(member, f)
  }
}

#[test]
fn a_loop_that_breaks_its_word_is_found() {
  let fault = |said: Result<(), RowError>| said.map_err(|e| (e.name(), e.fault()));
  for how in Loop::ALL {
    let want = match how {
      Loop::Right => Ok(()),
      // the cell says that there is a collection
      how if how.is_none() => Err((Some("ids"), RowFault::Kind)),
      _ => Err((Some("ids"), RowFault::Each)),
    };
    let row = Listed::<maybe::Box>::new(&[1, 2], how);
    assert_eq!(fault(check_row(&row)), want, "{how:?}")
  }
  // without an element there is nothing to stop
  let none = |how| fault(check_row(&Listed::<maybe::Box>::new(&[], how)));
  assert_eq!(none(Loop::Right), Ok(()));
  assert_eq!(none(Loop::True), Err((Some("ids"), RowFault::Each)));
  for how in [Loop::OnNone, Loop::StopNone] {
    assert_eq!(
      fault(check_row(&Ghost(how))),
      Err((Some("ids"), RowFault::Each))
    )
  }
}

mod laws;
