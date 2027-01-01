use super::*;
use crate::Set;

struct EqualKey {
  state: State,
}

impl Row for EqualKey {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(State::lower(&self.state).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for EqualKey {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "EqualKey",
    &[Path::<Self, State>::new(0).named("state")],
    &[],
  );
}

impl Entity for EqualKey {
  type Key = String;
  type KeyPaths = (Path<Self, String>,);
  const KEY: Self::KeyPaths = (Path::new(0),);
}

struct OpaqueKey {
  id: OpaqueId,
}

impl Row for OpaqueKey {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(OpaqueId::lower(&self.id).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for OpaqueKey {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "OpaqueKey",
    &[Path::<Self, OpaqueId>::new(0).named("id")],
    &[],
  );
}

impl Entity for OpaqueKey {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Path::new(0),);
}

struct KeyThroughMaybeComposite;

impl Row for KeyThroughMaybeComposite {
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

impl Members for KeyThroughMaybeComposite {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "KeyThroughMaybeComposite",
    &[Path::<Self, Whole<Sorts>, Maybe>::new(0).named("about")],
    &[],
  );
}

impl Entity for KeyThroughMaybeComposite {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths =
    (Path::<Self, Whole<Sorts>>::new(0).then(Path::<Sorts, i64>::new(1)),);
}

struct BoxedOpaque {
  secret: OpaqueId,
}

impl Row for BoxedOpaque {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(OpaqueId::lower(&self.secret).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for BoxedOpaque {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "BoxedOpaque",
    &[Path::<Self, OpaqueId>::new(0).named("secret")],
    &[],
  );
}

impl Composite for BoxedOpaque {
  type Ops = ops::Opaque;
}

struct OpaqueUnique {
  id: i64,
  boxed: BoxedOpaque,
}

impl Row for OpaqueUnique {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => Cell::Row(&self.boxed),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for OpaqueUnique {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "OpaqueUnique",
    &[
      Path::<Self, i64>::new(0).named("id"),
      Path::<Self, Whole<BoxedOpaque>>::new(1).named("boxed"),
    ],
    &[],
  );
}

impl Entity for OpaqueUnique {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Path::new(0),);
  const UNIQUE: &'static [&'static [Steps]] = &[&[Path::<Self, Whole<BoxedOpaque>>::new(1)
    .then(Path::<BoxedOpaque, OpaqueId>::new(0))
    .steps()]];
}

/// A key requires ordered members through non-null composites; a `unique` requires equality.
#[test]
fn key_and_unique_refuse_unordered_opaque_and_nullable_intermediate_members() {
  let err = |r: Result<(), RowError>| r.map_err(|e| (e.of(), e.name(), e.fault()));

  assert_eq!(
    err(check_row(&EqualKey { state: State::Todo })),
    Err(("EqualKey", None, RowFault::Key))
  );
  assert_eq!(
    err(check_row(&OpaqueKey { id: OpaqueId(1) })),
    Err(("OpaqueKey", None, RowFault::Key))
  );
  assert_eq!(
    err(check_row(&KeyThroughMaybeComposite)),
    Err(("KeyThroughMaybeComposite", None, RowFault::Key))
  );
  assert_eq!(
    err(check_row(&OpaqueUnique {
      id: 1,
      boxed: BoxedOpaque {
        secret: OpaqueId(7),
      },
    })),
    Err(("OpaqueUnique", None, RowFault::Unique))
  );
}

struct NonNullSet {
  has_null: bool,
}

impl Row for NonNullSet {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    if member != 0 {
      return None;
    }
    let cells = if self.has_null {
      [number(), Cell::Null]
    } else {
      [number(), number()]
    };
    Some(cells.into_iter().any(f))
  }
}

impl Members for NonNullSet {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "NonNullSet",
    &[Path::<Self, Set<i64>>::new(0).named("ids")],
    &[],
  );
}

impl Composite for NonNullSet {
  type Ops = ops::Opaque;
}

/// A non-null `Set<T>` refuses a null element.
#[test]
fn non_null_set_refuses_null_element() {
  assert_eq!(check_row(&NonNullSet { has_null: false }), Ok(()));
  let err = check_row(&NonNullSet { has_null: true }).unwrap_err();
  assert_eq!(
    (err.of(), err.name(), err.fault()),
    ("NonNullSet", Some("ids"), RowFault::Null)
  );
}

// Helper composite and entity whose nested list-of-ids reference is marked unique so
// `back_to_one` can construct a to-one link whose `way()` crosses a collection.
struct IdBox;

impl IdBox {
  const TARGET_IDS: Path<Self, List<i64>> = Path::new(0);
}

impl Row for IdBox {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    if member == 0 { Cell::List } else { Cell::Null }
  }

  fn each(&self, member: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    (member == 0).then_some(false)
  }
}

impl Members for IdBox {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new("IdBox", &[Self::TARGET_IDS.named("target_ids")], &[]);
}

impl Composite for IdBox {
  type Ops = ops::Opaque;
}

struct ListHolder;

impl ListHolder {
  const ID: Path<Self, i64> = Path::new(0);
  const IDS: Path<Self, Whole<IdBox>> = Path::new(1);
  const TARGET_IDS: Path<Self, List<i64>> = Self::IDS.then(IdBox::TARGET_IDS);
  const TARGETS: Link<Self, ToOneThroughList, Many> = Link::references(
    0,
    "targets",
    Self::TARGET_IDS,
    &[pair(Self::TARGET_IDS.item(), ToOneThroughList::KEY.0)],
  );
}

impl Row for ListHolder {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => number(),
      1 => Cell::Row(&IdBox),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for ListHolder {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "ListHolder",
    &[Self::ID.named("id"), Self::IDS.named("ids")],
    &[Self::TARGETS.raw()],
  );
}

impl Entity for ListHolder {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
  const UNIQUE: &'static [&'static [Steps]] = &[&[Self::TARGET_IDS.steps()]];
}

struct ToOneThroughList {
  id: i64,
}

impl ToOneThroughList {
  const ID: Path<Self, i64> = Path::new(0);
  const OWNER: Link<Self, ListHolder, One> = ListHolder::TARGETS.back_to_one(0, "owner");
}

impl Row for ToOneThroughList {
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

impl Members for ToOneThroughList {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "ToOneThroughList",
    &[Self::ID.named("id")],
    &[Self::OWNER.raw()],
  );
}

impl Entity for ToOneThroughList {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
}

struct ManyThroughTwoLists {
  id: i64,
}

impl ManyThroughTwoLists {
  const ID: Path<Self, i64> = Path::new(0);
  const BATCHES: Path<Self, List<Whole<Batch>>> = Path::new(1);
  const THROUGH_TWO: Path<Self, List<i64>> =
    Path::<Self, Whole<Batch>>::new(1).then(Batch::LABEL_IDS);
  const LABELS: Link<Self, Label, Many> = Link::references(
    0,
    "labels",
    Self::THROUGH_TWO,
    &[pair(Self::THROUGH_TWO.item(), Label::KEY.0)],
  );
}

impl Row for ManyThroughTwoLists {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    (member == 1).then_some(false)
  }
}

impl Members for ManyThroughTwoLists {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "ManyThroughTwoLists",
    &[Self::ID.named("id"), Self::BATCHES.named("batches")],
    &[Self::LABELS.raw()],
  );
}

impl Entity for ManyThroughTwoLists {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
}

/// A relation's `way()` may cross no collection on a to-one link and at most one on a to-many link.
#[test]
fn relation_way_refuses_collection_on_to_one_and_two_collections_on_to_many() {
  let to_one = check_row(&ToOneThroughList { id: 1 }).unwrap_err();
  assert_eq!(
    (to_one.of(), to_one.name(), to_one.fault()),
    ("ToOneThroughList", Some("owner"), RowFault::Pair)
  );

  let two_lists = check_row(&ManyThroughTwoLists { id: 1 }).unwrap_err();
  assert_eq!(
    (two_lists.of(), two_lists.name(), two_lists.fault()),
    ("ManyThroughTwoLists", Some("labels"), RowFault::Pair)
  );
}
