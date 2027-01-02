//! End-to-end behavioural laws for filters, nulls, empty groups and lists, text folding,
//! collections, composites, relations, sorting, and cursor pagination over in-memory rows.
//!
//! case_text_search_on_equal_scalar: E0277, "this type's operators do not include text search"
#![allow(dead_code, unexpected_cfgs)]

use cribble::{
  Borrows, Filter, FilterInput, Gate, Guarded, Limit, Limits, Loaded, More, Nanos, Number,
  Rejection, Request, Scalar, Settings, SortKey, Take,
  input::{Matching, Ordered, Presence, TextualOrNull},
  kind, ops,
  read::Reader,
};
use packvec::{Bytes, Utf8Bytes};
use std::alloc::Allocator;

// ---- custom scalars

/// Arbitrary-precision decimal value `coeff / 10^scale`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Dec {
  coeff: i128,
  scale: u16,
}

impl Dec {
  const fn new(coeff: i128, scale: u16) -> Self {
    Self { coeff, scale }
  }
}

impl Scalar for Dec {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;

  fn lower(v: &Self) -> Number<'_> {
    Number::int(v.coeff).over(v.scale)
  }
}

/// Open enum stored by name whose catch-all carries a number with no stored name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, cribble::Scalar)]
#[cribble(store = name)]
enum Status {
  Active,
  Paused,
  Closed,
  #[cribble(unknown)]
  Other(u32),
}

/// Text-kind opaque identifier that supports equality only, never text search or ordering.
#[derive(Clone, Debug, PartialEq, Eq, cribble::Scalar)]
#[cribble(ops = equal)]
struct OpaqueId(String);

/// Nanosecond timestamp scalar wrapper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp(Nanos);

impl Stamp {
  const fn new(ns: i128) -> Self {
    Self(Nanos::new(ns))
  }
}

impl Scalar for Stamp {
  type Value = Self;
  type Kind = kind::Time;
  type Ops = ops::Ordered;

  fn lower(v: &Self) -> Nanos {
    v.0
  }
}

/// Text scalar whose operator set declares regular expression support so client inputs reach check.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PatternText(String);

impl Scalar for PatternText {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Ops<true, true, true, false, true>;

  fn lower(v: &Self) -> &str {
    &v.0
  }
}

impl Borrows<PatternText> for PatternText {
  fn lower_borrowed(v: &PatternText) -> &str {
    &v.0
  }

  fn storable_borrowed(_: &PatternText) -> Result<(), cribble::Unstorable> {
    Ok(())
  }
}

// ---- composites

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = equal)]
struct Detail {
  code: String,
  weight: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = equal)]
struct Address {
  city: String,
  zip: Option<i64>,
  detail: Option<Detail>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = equal)]
struct TagPair {
  name: String,
  score: Option<i64>,
}

// ---- primary unguarded entity for scalar, null, text, collection, composite, and logical tests

#[derive(Clone, cribble::Entity)]
#[cribble(unguarded)]
struct Item {
  #[cribble(key)]
  id: i64,
  signed: i64,
  unsigned: u64,
  amount: Dec,
  ratio: f64,
  active: bool,
  name: String,
  raw: Bytes,
  at: Stamp,
  status: Status,
  tag_id: OpaqueId,
  pattern: PatternText,
  opt_num: Option<i64>,
  opt_text: Option<String>,
  tags: Vec<String>,
  nums: Vec<i64>,
  floats: Vec<f64>,
  decs: Vec<Dec>,
  flags: Vec<bool>,
  #[cribble(list(bytes))]
  blobs: Vec<Bytes>,
  times: Vec<Stamp>,
  statuses: Vec<Status>,
  opt_tags: Option<Vec<String>>,
  sparse: Vec<Option<i64>>,
  pairs: Vec<TagPair>,
  addr: Option<Address>,
  fixed_addr: Address,
}

impl Item {
  fn base(id: i64) -> Self {
    Self {
      id,
      signed: 0,
      unsigned: 0,
      amount: Dec::new(0, 0),
      ratio: 0.0,
      active: false,
      name: String::new(),
      raw: Bytes::from(&b""[..]),
      at: Stamp::new(0),
      status: Status::Active,
      tag_id: OpaqueId(String::new()),
      pattern: PatternText(String::new()),
      opt_num: None,
      opt_text: None,
      tags: Vec::new(),
      nums: Vec::new(),
      floats: Vec::new(),
      decs: Vec::new(),
      flags: Vec::new(),
      blobs: Vec::new(),
      times: Vec::new(),
      statuses: Vec::new(),
      opt_tags: None,
      sparse: Vec::new(),
      pairs: Vec::new(),
      addr: None,
      fixed_addr: Address {
        city: String::new(),
        zip: None,
        detail: None,
      },
    }
  }
}

/// Client filter input over `Item` for testing empty sub-filters, `not`, `or`, and `matches`.
#[derive(Clone, Default)]
struct ItemFilter {
  and: Presence<Vec<Presence<ItemFilter>>>,
  or: Presence<Vec<Presence<ItemFilter>>>,
  not: Presence<Box<ItemFilter>>,
  signed: Presence<Ordered<i64>>,
  opt_text: Presence<TextualOrNull<String>>,
  pattern: Presence<Matching<PatternText>>,
}

impl FilterInput for ItemFilter {
  type Of = Item;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Item, A>) {
    r.and(&self.and);
    r.or(&self.or);
    r.not(&self.not);
    r.member(Item::SIGNED, &self.signed);
    r.member(Item::OPT_TEXT, &self.opt_text);
    r.member(Item::PATTERN, &self.pattern);
  }
}

// ---- sorting & pagination entities

#[derive(Clone, cribble::Entity)]
#[cribble(unguarded)]
struct SortRow {
  #[cribble(key)]
  id: String,
  k1: i64,
  k2: String,
  k3: i64,
  k4: i64,
  n1: Option<i64>,
  n2: Option<String>,
  addr: Option<Address>,
}

impl SortRow {
  fn new(id: &str, k1: i64) -> Self {
    Self {
      id: id.into(),
      k1,
      k2: String::new(),
      k3: 0,
      k4: 0,
      n1: None,
      n2: None,
      addr: None,
    }
  }
}

#[derive(Clone, cribble::Entity)]
#[cribble(unguarded)]
struct WideKeyRow {
  #[cribble(key)]
  id: i64,
  bucket: i64,
}

// ---- guarded relation graph (3-hop, 1:1, 1:m, m:n, self-relations)

#[derive(Clone, Copy)]
struct Viewer {
  tenant: i64,
}

#[derive(Clone, cribble::Entity)]
#[cribble(guarded, backref(teams = Team::ORG))]
struct Org {
  #[cribble(key)]
  id: i64,
  tenant: i64,
  name: String,
  tier: Option<i64>,
  hq: Option<Address>,
}

impl Guarded for Org {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Org::TENANT.eq(by.tenant)
  }
}

#[derive(Clone, cribble::Entity)]
#[cribble(guarded, backref(members = Member::TEAM))]
struct Team {
  #[cribble(key)]
  id: i64,
  tenant: i64,
  name: String,
  #[cribble(ref(org = Org))]
  org_id: Option<i64>,
}

impl Guarded for Team {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Team::TENANT.eq(by.tenant)
  }
}

#[derive(Clone, cribble::Entity)]
#[cribble(guarded, backref(members = Member::GROUPS))]
struct Group {
  #[cribble(key)]
  id: i64,
  tenant: i64,
  label: String,
}

impl Guarded for Group {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Group::TENANT.eq(by.tenant)
  }
}

#[derive(Clone, cribble::Entity)]
#[cribble(
  guarded,
  backref(children = Member::PARENT),
  backref(partner_of = Member::PARTNER, one),
  backref(peer_of = Member::PEERS)
)]
struct Member {
  #[cribble(key)]
  id: i64,
  tenant: i64,
  name: String,
  rank: Option<i64>,
  #[cribble(ref(team = Team))]
  team_id: Option<i64>,
  #[cribble(ref(groups = Group))]
  group_ids: Vec<i64>,
  #[cribble(ref(parent = Member))]
  parent_id: Option<i64>,
  #[cribble(unique, ref(partner = Member))]
  partner_id: Option<i64>,
  #[cribble(ref(peers = Member))]
  peer_ids: Vec<i64>,
}

impl Guarded for Member {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Member::TENANT.eq(by.tenant)
  }
}

impl Member {
  fn new(id: i64, tenant: i64, name: &str) -> Self {
    Self {
      id,
      tenant,
      name: name.into(),
      rank: None,
      team_id: None,
      group_ids: Vec::new(),
      parent_id: None,
      partner_id: None,
      peer_ids: Vec::new(),
    }
  }
}

// ---- compound foreign key entities

#[derive(Clone, cribble::Entity)]
#[cribble(unguarded, key(region, code))]
struct Zone {
  region: String,
  code: i64,
  label: String,
}

#[derive(Clone, cribble::Entity)]
#[cribble(unguarded, ref(zone = Zone, by(zone_region, zone_code)))]
struct Node {
  #[cribble(key)]
  id: i64,
  zone_region: Option<String>,
  zone_code: Option<i64>,
}

// ---- helpers

fn match_items(filter: Filter<Item>, rows: &[Item]) -> Vec<i64> {
  let settings = Settings::new();
  let query = Gate::trusted(&settings).check(filter).unwrap();
  let matcher = query.matcher().unwrap();
  rows
    .iter()
    .filter(|r| matcher.matches(*r))
    .map(|r| r.id)
    .collect()
}

fn match_client_items(input: &ItemFilter, rows: &[Item]) -> Vec<i64> {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let req = gate.read(input);
  let query = gate.check(req).unwrap();
  let matcher = query.matcher().unwrap();
  rows
    .iter()
    .filter(|r| matcher.matches(*r))
    .map(|r| r.id)
    .collect()
}

fn sort_ids<K: IntoIterator<Item = SortKey<SortRow>>>(order: K, rows: &[SortRow]) -> Vec<String> {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let req = Request::list().order(order).take(Take::first(100));
  let query = gate.check(req).unwrap();
  let matcher = query.matcher().unwrap();
  matcher
    .page(&gate, rows)
    .unwrap()
    .items()
    .iter()
    .map(|r| r.id.clone())
    .collect()
}

fn walk_forward<E, R>(
  gate: &Gate<'_>,
  base: &Request<E>,
  rows: &[R],
  size: u32,
  id_of: impl Fn(&R) -> String,
) -> Vec<String>
where
  E: cribble::Entity<Guarding = cribble::guard::Ready>,
  R: cribble::Row<Of = E>,
{
  let mut out = Vec::new();
  let mut cursor: Option<String> = None;
  loop {
    let take = match cursor.as_deref() {
      None => Take::first(size),
      Some(tok) => Take::first(size).after(tok),
    };
    let req = base.clone().take(take);
    let query = gate.check(req).unwrap();
    let matcher = query.matcher().unwrap();
    let page = matcher.page(gate, rows).unwrap();
    for item in page.items() {
      out.push(id_of(item));
    }
    match page.after() {
      More::Yes => cursor = Some(page.end().unwrap().as_str().to_owned()),
      More::No => break,
      More::Perhaps => panic!("forward page returned More::Perhaps for after"),
    }
  }
  out
}

fn walk_backward<E, R>(
  gate: &Gate<'_>,
  base: &Request<E>,
  rows: &[R],
  size: u32,
  id_of: impl Fn(&R) -> String,
) -> Vec<String>
where
  E: cribble::Entity<Guarding = cribble::guard::Ready>,
  R: cribble::Row<Of = E>,
{
  let mut chunks: Vec<Vec<String>> = Vec::new();
  let mut cursor: Option<String> = None;
  loop {
    let take = match cursor.as_deref() {
      None => Take::last(size),
      Some(tok) => Take::last(size).before(tok),
    };
    let req = base.clone().take(take);
    let query = gate.check(req).unwrap();
    let matcher = query.matcher().unwrap();
    let page = matcher.page(gate, rows).unwrap();
    chunks.push(page.items().iter().map(|r| id_of(*r)).collect());
    match page.before() {
      More::Yes => cursor = Some(page.start().unwrap().as_str().to_owned()),
      More::No => break,
      More::Perhaps => panic!("backward page returned More::Perhaps for before"),
    }
  }
  chunks.into_iter().rev().flatten().collect()
}

// ---- 1. Scalar comparisons

#[test]
fn scalar_integer_comparisons() {
  let rows = [
    Item {
      signed: i64::MIN,
      unsigned: 0,
      ..Item::base(1)
    },
    Item {
      signed: -1,
      unsigned: 1,
      ..Item::base(2)
    },
    Item {
      signed: 0,
      unsigned: 42,
      ..Item::base(3)
    },
    Item {
      signed: 1,
      unsigned: u64::MAX - 1,
      ..Item::base(4)
    },
    Item {
      signed: i64::MAX,
      unsigned: u64::MAX,
      ..Item::base(5)
    },
  ];
  assert_eq!(match_items(Item::SIGNED.eq(i64::MIN), &rows), [1]);
  assert_eq!(match_items(Item::SIGNED.ne(0), &rows), [1, 2, 4, 5]);
  assert_eq!(match_items(Item::SIGNED.lt(0), &rows), [1, 2]);
  assert_eq!(match_items(Item::SIGNED.le(0), &rows), [1, 2, 3]);
  assert_eq!(match_items(Item::SIGNED.gt(0), &rows), [4, 5]);
  assert_eq!(match_items(Item::SIGNED.ge(0), &rows), [3, 4, 5]);
  assert_eq!(
    match_items(Item::SIGNED.is_in([i64::MIN, 0, i64::MAX]), &rows),
    [1, 3, 5]
  );
  assert_eq!(
    match_items(Item::SIGNED.not_in([i64::MIN, 0, i64::MAX]), &rows),
    [2, 4]
  );

  assert_eq!(match_items(Item::UNSIGNED.eq(u64::MAX), &rows), [5]);
  assert_eq!(match_items(Item::UNSIGNED.ne(0), &rows), [2, 3, 4, 5]);
  assert_eq!(match_items(Item::UNSIGNED.lt(42), &rows), [1, 2]);
  assert_eq!(match_items(Item::UNSIGNED.le(42), &rows), [1, 2, 3]);
  assert_eq!(match_items(Item::UNSIGNED.gt(42), &rows), [4, 5]);
  assert_eq!(match_items(Item::UNSIGNED.ge(u64::MAX - 1), &rows), [4, 5]);
  assert_eq!(
    match_items(Item::UNSIGNED.is_in([0, u64::MAX]), &rows),
    [1, 5]
  );
  assert_eq!(
    match_items(Item::UNSIGNED.not_in([0, u64::MAX]), &rows),
    [2, 3, 4]
  );
}

#[test]
fn scalar_decimal_comparisons() {
  let rows = [
    Item {
      amount: Dec::new(-150, 2), // -1.50
      ..Item::base(1)
    },
    Item {
      amount: Dec::new(0, 3), // 0.000
      ..Item::base(2)
    },
    Item {
      amount: Dec::new(10, 1), // 1.0
      ..Item::base(3)
    },
    Item {
      amount: Dec::new(100, 2), // 1.00
      ..Item::base(4)
    },
    Item {
      amount: Dec::new(1_000_000_000_000_000_001, 18), // 1.000000000000000001
      ..Item::base(5)
    },
  ];
  assert_eq!(match_items(Item::AMOUNT.eq(Dec::new(1, 0)), &rows), [3, 4]);
  assert_eq!(match_items(Item::AMOUNT.eq(Dec::new(0, 0)), &rows), [2]);
  assert_eq!(
    match_items(Item::AMOUNT.ne(Dec::new(1, 0)), &rows),
    [1, 2, 5]
  );
  assert_eq!(match_items(Item::AMOUNT.lt(Dec::new(1, 0)), &rows), [1, 2]);
  assert_eq!(
    match_items(Item::AMOUNT.le(Dec::new(1000, 3)), &rows),
    [1, 2, 3, 4]
  );
  assert_eq!(match_items(Item::AMOUNT.gt(Dec::new(1, 0)), &rows), [5]);
  assert_eq!(
    match_items(Item::AMOUNT.ge(Dec::new(-15, 1)), &rows),
    [1, 2, 3, 4, 5]
  );
  assert_eq!(
    match_items(
      Item::AMOUNT.is_in([Dec::new(-15, 1), Dec::new(1, 0)]),
      &rows
    ),
    [1, 3, 4]
  );
  assert_eq!(
    match_items(
      Item::AMOUNT.not_in([Dec::new(-15, 1), Dec::new(1, 0)]),
      &rows
    ),
    [2, 5]
  );
}

#[test]
fn scalar_float_precision_and_special_values() {
  let rows = [
    Item {
      ratio: f64::NEG_INFINITY,
      ..Item::base(1)
    },
    Item {
      ratio: -0.0,
      ..Item::base(2)
    },
    Item {
      ratio: 0.0,
      ..Item::base(3)
    },
    Item {
      ratio: 100.5,
      ..Item::base(4)
    },
    Item {
      ratio: 100.500000000001,
      ..Item::base(5)
    },
    Item {
      ratio: f64::INFINITY,
      ..Item::base(6)
    },
    Item {
      ratio: f64::NAN,
      ..Item::base(7)
    },
  ];
  assert_eq!(match_items(Item::RATIO.eq(0.0), &rows), [2, 3]);
  assert_eq!(match_items(Item::RATIO.eq(-0.0), &rows), [2, 3]);
  assert_eq!(match_items(Item::RATIO.eq(100.5), &rows), [4]);
  assert_eq!(match_items(Item::RATIO.eq(100.500000000001), &rows), [5]);
  assert_eq!(match_items(Item::RATIO.eq(f64::NAN), &rows), [7]);
  assert_eq!(
    match_items(Item::RATIO.ne(f64::NAN), &rows),
    [1, 2, 3, 4, 5, 6]
  );
  assert_eq!(match_items(Item::RATIO.gt(f64::INFINITY), &rows), [7]);
  assert_eq!(
    match_items(Item::RATIO.lt(f64::NAN), &rows),
    [1, 2, 3, 4, 5, 6]
  );
  assert_eq!(match_items(Item::RATIO.gt(100.5), &rows), [5, 6, 7]);
  assert_eq!(
    match_items(Item::RATIO.is_in([0.0, 100.500000000001, f64::NAN]), &rows),
    [2, 3, 5, 7]
  );
  assert_eq!(
    match_items(Item::RATIO.not_in([0.0, f64::NAN]), &rows),
    [1, 4, 5, 6]
  );
}

#[test]
fn scalar_boolean_comparisons() {
  let rows = [
    Item {
      active: true,
      ..Item::base(1)
    },
    Item {
      active: false,
      ..Item::base(2)
    },
    Item {
      active: true,
      ..Item::base(3)
    },
  ];
  assert_eq!(match_items(Item::ACTIVE.eq(true), &rows), [1, 3]);
  assert_eq!(match_items(Item::ACTIVE.eq(false), &rows), [2]);
  assert_eq!(match_items(Item::ACTIVE.ne(true), &rows), [2]);
  assert_eq!(match_items(Item::ACTIVE.ne(false), &rows), [1, 3]);
  assert_eq!(match_items(Item::ACTIVE.is_in([true]), &rows), [1, 3]);
  assert_eq!(match_items(Item::ACTIVE.not_in([false]), &rows), [1, 3]);
}

#[test]
fn scalar_text_exact_comparisons() {
  let rows = [
    Item {
      name: "$price".into(),
      ..Item::base(1)
    },
    Item {
      name: "a,b;c".into(),
      ..Item::base(2)
    },
    Item {
      name: "café".into(),
      ..Item::base(3)
    },
    Item {
      name: "Case".into(),
      ..Item::base(4)
    },
    Item {
      name: "case".into(),
      ..Item::base(5)
    },
  ];
  assert_eq!(match_items(Item::NAME.eq("$price".into()), &rows), [1]);
  assert_eq!(match_items(Item::NAME.eq("café".into()), &rows), [3]);
  assert_eq!(match_items(Item::NAME.eq("case".into()), &rows), [5]);
  assert_eq!(
    match_items(Item::NAME.ne("Case".into()), &rows),
    [1, 2, 3, 5]
  );
  assert_eq!(
    match_items(Item::NAME.is_in(["$price".into(), "a,b;c".into()]), &rows),
    [1, 2]
  );
  assert_eq!(
    match_items(Item::NAME.not_in(["$price".into(), "café".into()]), &rows),
    [2, 4, 5]
  );
}

#[test]
fn scalar_bytes_comparisons() {
  let rows = [
    Item {
      raw: Bytes::from(&b""[..]),
      ..Item::base(1)
    },
    Item {
      raw: Bytes::from(&b"\x00\x01"[..]),
      ..Item::base(2)
    },
    Item {
      raw: Bytes::from(&b"\x00\x02"[..]),
      ..Item::base(3)
    },
    Item {
      raw: Bytes::from(&b"\xff"[..]),
      ..Item::base(4)
    },
  ];
  let b = |s: &'static [u8]| Bytes::from(s);
  assert_eq!(match_items(Item::RAW.eq(b(b"")), &rows), [1]);
  assert_eq!(match_items(Item::RAW.eq(b(b"\x00\x01")), &rows), [2]);
  assert_eq!(match_items(Item::RAW.ne(b(b"\x00\x01")), &rows), [1, 3, 4]);
  assert_eq!(match_items(Item::RAW.lt(b(b"\x00\x02")), &rows), [1, 2]);
  assert_eq!(match_items(Item::RAW.gt(b(b"\x00\x01")), &rows), [3, 4]);
  assert_eq!(
    match_items(Item::RAW.is_in([b(b""), b(b"\xff")]), &rows),
    [1, 4]
  );
  assert_eq!(
    match_items(Item::RAW.not_in([b(b""), b(b"\xff")]), &rows),
    [2, 3]
  );
}

#[test]
fn scalar_timestamp_comparisons() {
  let rows = [
    Item {
      at: Stamp::new(-1_000_000_000),
      ..Item::base(1)
    },
    Item {
      at: Stamp::new(0),
      ..Item::base(2)
    },
    Item {
      at: Stamp::new(1_700_000_000_000_000_000),
      ..Item::base(3)
    },
    Item {
      at: Stamp::new(1_700_000_000_000_000_001),
      ..Item::base(4)
    },
  ];
  let t3 = Stamp::new(1_700_000_000_000_000_000);
  let t4 = Stamp::new(1_700_000_000_000_000_001);
  assert_eq!(match_items(Item::AT.eq(t3), &rows), [3]);
  assert_eq!(match_items(Item::AT.ne(t3), &rows), [1, 2, 4]);
  assert_eq!(match_items(Item::AT.lt(t3), &rows), [1, 2]);
  assert_eq!(match_items(Item::AT.le(t3), &rows), [1, 2, 3]);
  assert_eq!(match_items(Item::AT.gt(t3), &rows), [4]);
  assert_eq!(match_items(Item::AT.ge(t3), &rows), [3, 4]);
  assert_eq!(
    match_items(Item::AT.is_in([Stamp::new(-1_000_000_000), t4]), &rows),
    [1, 4]
  );
  assert_eq!(
    match_items(Item::AT.not_in([Stamp::new(0), t3]), &rows),
    [1, 4]
  );
}

#[test]
fn scalar_enum_and_unstorable_variant() {
  let rows = [
    Item {
      status: Status::Active,
      ..Item::base(1)
    },
    Item {
      status: Status::Paused,
      ..Item::base(2)
    },
    Item {
      status: Status::Closed,
      ..Item::base(3)
    },
    Item {
      status: Status::Other(7),
      ..Item::base(4)
    },
  ];
  assert_eq!(match_items(Item::STATUS.eq(Status::Active), &rows), [1]);
  // An unknown catch-all variant has no stored name, so it differs from every declared variant.
  assert_eq!(
    match_items(Item::STATUS.ne(Status::Active), &rows),
    [2, 3, 4]
  );
  assert_eq!(
    match_items(Item::STATUS.is_in([Status::Active, Status::Closed]), &rows),
    [1, 3]
  );
  assert_eq!(
    match_items(Item::STATUS.not_in([Status::Active]), &rows),
    [2, 3, 4]
  );
  let settings = Settings::new();
  let err = Gate::trusted(&settings)
    .check(Item::STATUS.eq(Status::Other(7)))
    .unwrap_err();
  assert!(matches!(err, Rejection::Unstorable(_)), "{err:?}");
}

#[test]
fn scalar_range_bounds_and_reversed_range() {
  let rows = [9, 10, 15, 20, 21].map(|v| Item {
    signed: v,
    ..Item::base(v)
  });
  assert_eq!(match_items(Item::SIGNED.in_range(10..20), &rows), [10, 15]);
  assert_eq!(
    match_items(!Item::SIGNED.in_range(10..20), &rows),
    [9, 20, 21]
  );
  assert!(match_items(Item::SIGNED.in_range(10..10), &rows).is_empty());
  let closed = Item::SIGNED.ge(10).and(Item::SIGNED.le(20));
  assert_eq!(match_items(closed.clone(), &rows), [10, 15, 20]);
  assert_eq!(match_items(!closed, &rows), [9, 21]);

  let settings = Settings::new();
  let err = Gate::trusted(&settings)
    .check(Item::SIGNED.in_range(20..10))
    .unwrap_err();
  assert!(matches!(err, Rejection::ReversedRange(_)), "{err:?}");
}

#[test]
fn scalar_in_list_with_duplicates_and_many_values() {
  let rows: Vec<Item> = (1..=10)
    .map(|v| Item {
      signed: v,
      ..Item::base(v)
    })
    .collect();
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let req = Request::list()
    .filter(Item::SIGNED.is_in([5, 2, 2, 8, 5, 2, 8]))
    .order([Item::ID.asc()])
    .take(Take::first(20));
  let query = gate.check(req).unwrap();
  let matcher = query.matcher().unwrap();
  let page = matcher.page(&gate, &rows).unwrap();
  let ids: Vec<i64> = page.items().iter().map(|r| r.id).collect();
  assert_eq!(ids, [2, 5, 8]);

  let many: Vec<i64> = (1..=60).flat_map(|n| [n, n]).collect();
  assert_eq!(
    match_items(Item::SIGNED.is_in(many), &rows),
    (1..=10).collect::<Vec<_>>()
  );
}

#[test]
fn unfiltered_query_returns_all_or_empty() {
  let rows = [Item::base(1), Item::base(2), Item::base(3)];
  assert_eq!(match_items(Filter::always(), &rows), [1, 2, 3]);
  assert!(match_items(Filter::always(), &[]).is_empty());

  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let query = gate
    .check(Request::<Item>::list().take(Take::first(10)))
    .unwrap();
  let matcher = query.matcher().unwrap();
  let page = matcher.page(&gate, &rows).unwrap();
  let ids: Vec<i64> = page.items().iter().map(|r| r.id).collect();
  assert_eq!(ids, [1, 2, 3]);
  let empty = matcher.page(&gate, std::iter::empty::<&Item>()).unwrap();
  assert!(empty.items().is_empty());
}

// ---- 2. Null semantics

#[test]
fn null_presence_and_complement_identities() {
  let rows = [
    Item {
      opt_num: Some(1),
      ..Item::base(1)
    },
    Item {
      opt_num: None,
      ..Item::base(2)
    },
    Item {
      opt_num: Some(2),
      ..Item::base(3)
    },
    Item {
      opt_num: None,
      ..Item::base(4)
    },
  ];
  assert_eq!(match_items(Item::OPT_NUM.is_null(), &rows), [2, 4]);
  assert_eq!(match_items(Item::OPT_NUM.is_present(), &rows), [1, 3]);
  assert_eq!(match_items(!Item::OPT_NUM.is_null(), &rows), [1, 3]);
  assert_eq!(
    match_items(
      Item::OPT_NUM.is_null().or(Item::OPT_NUM.is_present()),
      &rows
    ),
    [1, 2, 3, 4]
  );
  assert!(
    match_items(
      Item::OPT_NUM.is_null().and(Item::OPT_NUM.is_present()),
      &rows
    )
    .is_empty()
  );
}

#[test]
fn null_excluded_by_negated_eq_and_not_in_included_by_differs_from() {
  let rows = [
    Item {
      opt_num: Some(1),
      ..Item::base(1)
    },
    Item {
      opt_num: Some(2),
      ..Item::base(2)
    },
    Item {
      opt_num: None,
      ..Item::base(3)
    },
  ];
  assert_eq!(match_items(Item::OPT_NUM.ne(1), &rows), [2]);
  assert_eq!(match_items(!Item::OPT_NUM.eq(1), &rows), [2]);
  assert_eq!(match_items(Item::OPT_NUM.not_in([1]), &rows), [2]);
  assert_eq!(match_items(!Item::OPT_NUM.is_in([1]), &rows), [2]);
  assert_eq!(match_items(Item::OPT_NUM.differs_from(1), &rows), [2, 3]);
}

#[test]
fn null_fails_equality_in_and_ordered_ranges_and_negations() {
  let rows = [
    Item {
      opt_num: Some(5),
      ..Item::base(1)
    },
    Item {
      opt_num: Some(15),
      ..Item::base(2)
    },
    Item {
      opt_num: None,
      ..Item::base(3)
    },
  ];
  for filter in [
    Item::OPT_NUM.eq(5),
    Item::OPT_NUM.is_in([5, 15]),
    Item::OPT_NUM.lt(10),
    Item::OPT_NUM.le(10),
    Item::OPT_NUM.gt(10),
    Item::OPT_NUM.ge(10),
    Item::OPT_NUM.in_range(0..20),
    !Item::OPT_NUM.lt(10),
    !Item::OPT_NUM.le(10),
    !Item::OPT_NUM.gt(10),
    !Item::OPT_NUM.ge(10),
    !Item::OPT_NUM.in_range(0..20),
  ] {
    assert!(!match_items(filter, &rows).contains(&3));
  }
}

#[test]
fn null_fails_text_predicates_and_negations() {
  let rows = [
    Item {
      opt_text: Some("alpha".into()),
      ..Item::base(1)
    },
    Item {
      opt_text: Some("beta".into()),
      ..Item::base(2)
    },
    Item {
      opt_text: None,
      ..Item::base(3)
    },
  ];
  for filter in [
    Item::OPT_TEXT.starts_with("a"),
    !Item::OPT_TEXT.starts_with("a"),
    Item::OPT_TEXT.ends_with("a"),
    !Item::OPT_TEXT.ends_with("a"),
    Item::OPT_TEXT.contains("ph"),
    !Item::OPT_TEXT.contains("ph"),
    Item::OPT_TEXT.ascii_ci().starts_with("A"),
    !Item::OPT_TEXT.ascii_ci().starts_with("A"),
    Item::OPT_TEXT.ascii_ci().contains("PH"),
    !Item::OPT_TEXT.ascii_ci().contains("PH"),
  ] {
    assert!(!match_items(filter, &rows).contains(&3));
  }
}

#[test]
fn null_three_valued_boolean_combinations() {
  let rows = [
    Item {
      opt_num: Some(5),
      ..Item::base(1)
    },
    Item {
      opt_num: Some(15),
      ..Item::base(2)
    },
    Item {
      opt_num: None,
      ..Item::base(3)
    },
  ];
  // !(Unknown AND false) = !false = true
  let not_lt_and_present = !(Item::OPT_NUM.lt(10).and(Item::OPT_NUM.is_present()));
  assert_eq!(match_items(not_lt_and_present, &rows), [2, 3]);
  // !(Unknown OR false) = !Unknown = Unknown -> false
  let not_lt_or_present = !(Item::OPT_NUM.lt(10).or(Item::OPT_NUM.is_present()));
  assert!(match_items(not_lt_or_present, &rows).is_empty());
  // is_null OR (is_present AND x < 10)
  let null_or_lt = Item::OPT_NUM
    .is_null()
    .or(Item::OPT_NUM.is_present().and(Item::OPT_NUM.lt(10)));
  assert_eq!(match_items(null_or_lt, &rows), [1, 3]);
}

// ---- 3. Empty lists and filters

#[test]
fn empty_in_and_not_in_lists() {
  let rows = [
    Item {
      opt_num: Some(1),
      ..Item::base(1)
    },
    Item {
      opt_num: None,
      ..Item::base(2)
    },
  ];
  assert!(match_items(Item::OPT_NUM.is_in([]), &rows).is_empty());
  assert_eq!(match_items(Item::OPT_NUM.not_in([]), &rows), [1, 2]);
  assert_eq!(match_items(!Item::OPT_NUM.is_in([]), &rows), [1, 2]);
}

#[test]
fn empty_all_and_any_boolean_identities() {
  let rows = [Item::base(1), Item::base(2)];
  assert_eq!(match_items(Filter::all([]), &rows), [1, 2]);
  assert!(match_items(Filter::any([]), &rows).is_empty());
  assert_eq!(
    match_items(Filter::all([]).or(Filter::any([])), &rows),
    [1, 2]
  );
  assert!(match_items(Filter::all([]).and(Filter::any([])), &rows).is_empty());
  assert_eq!(
    match_items(!((!Filter::all([])).and(!Filter::any([]))), &rows),
    [1, 2]
  );
}

#[test]
fn negated_empty_filter_and_absent_not() {
  let rows = [Item::base(1), Item::base(2)];
  assert!(match_items(!Filter::always(), &rows).is_empty());

  let not_empty = ItemFilter {
    not: Presence::Value(Box::default()),
    ..ItemFilter::default()
  };
  assert!(match_client_items(&not_empty, &rows).is_empty());

  let absent_not = ItemFilter::default();
  assert_eq!(match_client_items(&absent_not, &rows), [1, 2]);
}

#[test]
fn empty_subfilter_in_and_or_and_absent_entries() {
  let rows = [
    Item {
      signed: 1,
      ..Item::base(1)
    },
    Item {
      signed: 2,
      ..Item::base(2)
    },
  ];
  assert_eq!(
    match_items(Item::SIGNED.eq(1).and(Filter::always()), &rows),
    [1]
  );
  assert_eq!(
    match_items(Item::SIGNED.eq(1).or(Filter::always()), &rows),
    [1, 2]
  );

  let eq1 = ItemFilter {
    signed: Presence::Value(Ordered::default().with_eq(1)),
    ..ItemFilter::default()
  };
  // Present empty sub-filter inside `or` matches every row.
  let or_with_empty = ItemFilter {
    or: Presence::Value(vec![
      Presence::Value(eq1.clone()),
      Presence::Value(ItemFilter::default()),
    ]),
    ..ItemFilter::default()
  };
  assert_eq!(match_client_items(&or_with_empty, &rows), [1, 2]);

  // Absent entry inside `or` is skipped, leaving only the active branch.
  let or_with_absent = ItemFilter {
    or: Presence::Value(vec![Presence::Value(eq1), Presence::Absent]),
    ..ItemFilter::default()
  };
  assert_eq!(match_client_items(&or_with_absent, &rows), [1]);
}

#[test]
fn empty_collection_operator_operands() {
  let rows = [
    Item {
      tags: vec![],
      ..Item::base(1)
    },
    Item {
      tags: vec!["a".into()],
      ..Item::base(2)
    },
    Item {
      tags: vec!["a".into(), "b".into()],
      ..Item::base(3)
    },
  ];
  assert_eq!(match_items(Item::TAGS.has_all([]), &rows), [1, 2, 3]);
  assert!(match_items(!Item::TAGS.has_all([]), &rows).is_empty());
  assert!(match_items(Item::TAGS.has_any([]), &rows).is_empty());
  assert_eq!(match_items(Item::TAGS.within_set([]), &rows), [1]);
  assert_eq!(match_items(Item::TAGS.is_empty(), &rows), [1]);
}

#[test]
fn empty_inner_filter_under_collection_and_relation_quantifiers() {
  let items = [
    Item {
      tags: vec![],
      ..Item::base(1)
    },
    Item {
      tags: vec!["x".into()],
      ..Item::base(2)
    },
  ];
  assert_eq!(match_items(Item::TAGS.any(Filter::always()), &items), [2]);
  assert_eq!(match_items(Item::TAGS.none(Filter::always()), &items), [1]);
  assert_eq!(
    match_items(Item::TAGS.all(Filter::always()), &items),
    [1, 2]
  );

  let viewer = Viewer { tenant: 1 };
  let teams = [
    Team {
      id: 1,
      tenant: 1,
      name: "has-member".into(),
      org_id: None,
    },
    Team {
      id: 2,
      tenant: 1,
      name: "empty".into(),
      org_id: None,
    },
  ];
  let members = [
    Member {
      team_id: Some(1),
      ..Member::new(10, 1, "m1")
    },
    Member {
      team_id: None,
      ..Member::new(11, 1, "m2")
    },
  ];
  let loaded = Loaded::new().with(&teams).with(&members);
  let settings = Settings::new();
  let team_ids = |f: Filter<Team>| -> Vec<i64> {
    let q = Gate::trusted(&settings)
      .check(f)
      .unwrap()
      .guard(&viewer)
      .unwrap();
    let m = q.matcher_with(&loaded).unwrap();
    teams
      .iter()
      .filter(|t| m.matches(*t))
      .map(|t| t.id)
      .collect()
  };
  assert_eq!(team_ids(Team::MEMBERS.any(Filter::always())), [1]);
  assert_eq!(team_ids(Team::MEMBERS.none(Filter::always())), [2]);
  assert_eq!(team_ids(Team::MEMBERS.all(Filter::always())), [1, 2]);

  let q = Gate::trusted(&settings)
    .check(Member::TEAM.is(Filter::always()))
    .unwrap()
    .guard(&viewer)
    .unwrap();
  let m = q.matcher_with(&loaded).unwrap();
  let got: Vec<i64> = members
    .iter()
    .filter(|r| m.matches(*r))
    .map(|r| r.id)
    .collect();
  assert_eq!(got, [10]);
}

// ---- 4. Text, escapes, case, non-ASCII

#[test]
fn text_prefix_suffix_infix_and_empty_needle() {
  let rows = [
    Item {
      opt_text: Some("alpha_beta_gamma".into()),
      ..Item::base(1)
    },
    Item {
      opt_text: Some("alpha".into()),
      ..Item::base(2)
    },
    Item {
      opt_text: Some("".into()),
      ..Item::base(3)
    },
    Item {
      opt_text: None,
      ..Item::base(4)
    },
  ];
  assert_eq!(
    match_items(Item::OPT_TEXT.starts_with("alpha"), &rows),
    [1, 2]
  );
  assert_eq!(
    match_items(!Item::OPT_TEXT.starts_with("alpha"), &rows),
    [3]
  );
  assert_eq!(match_items(Item::OPT_TEXT.ends_with("gamma"), &rows), [1]);
  assert_eq!(
    match_items(!Item::OPT_TEXT.ends_with("gamma"), &rows),
    [2, 3]
  );
  assert_eq!(match_items(Item::OPT_TEXT.contains("beta"), &rows), [1]);
  assert_eq!(match_items(!Item::OPT_TEXT.contains("beta"), &rows), [2, 3]);

  assert_eq!(
    match_items(Item::OPT_TEXT.starts_with(""), &rows),
    [1, 2, 3]
  );
  assert_eq!(match_items(Item::OPT_TEXT.ends_with(""), &rows), [1, 2, 3]);
  assert_eq!(match_items(Item::OPT_TEXT.contains(""), &rows), [1, 2, 3]);
  assert!(match_items(!Item::OPT_TEXT.starts_with(""), &rows).is_empty());
  assert!(match_items(!Item::OPT_TEXT.ends_with(""), &rows).is_empty());
  assert!(match_items(!Item::OPT_TEXT.contains(""), &rows).is_empty());
}

#[test]
fn text_metacharacters_matched_literally() {
  let rows = [
    Item {
      name: "50%off".into(),
      ..Item::base(1)
    },
    Item {
      name: "500off".into(),
      ..Item::base(2)
    },
    Item {
      name: "a_b".into(),
      ..Item::base(3)
    },
    Item {
      name: "axb".into(),
      ..Item::base(4)
    },
    Item {
      name: r"dir\file".into(),
      ..Item::base(5)
    },
    Item {
      name: "dirfile".into(),
      ..Item::base(6)
    },
    Item {
      name: "$100".into(),
      ..Item::base(7)
    },
    Item {
      name: "100".into(),
      ..Item::base(8)
    },
  ];
  assert_eq!(match_items(Item::NAME.contains("%"), &rows), [1]);
  assert_eq!(match_items(Item::NAME.starts_with("50%"), &rows), [1]);
  assert_eq!(match_items(Item::NAME.starts_with("a_b"), &rows), [3]);
  assert_eq!(match_items(Item::NAME.ends_with("_b"), &rows), [3]);
  assert_eq!(match_items(Item::NAME.contains(r"\"), &rows), [5]);
  assert_eq!(match_items(Item::NAME.starts_with("$"), &rows), [7]);
  assert_eq!(match_items(Item::NAME.eq("a_b".into()), &rows), [3]);
}

#[test]
fn text_ascii_case_folding_and_boundary_chars() {
  let rows = [
    Item {
      name: "HelloWorld".into(),
      ..Item::base(1)
    },
    Item {
      name: "helloworld".into(),
      ..Item::base(2)
    },
    Item {
      name: "X@1".into(),
      ..Item::base(3)
    },
    Item {
      name: "x[1".into(),
      ..Item::base(4)
    },
    Item {
      name: "xa1".into(),
      ..Item::base(5)
    },
    Item {
      name: "other".into(),
      ..Item::base(6)
    },
  ];
  assert_eq!(
    match_items(Item::NAME.ascii_ci().eq("HELLOWORLD".into()), &rows),
    [1, 2]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().ne("HELLOWORLD".into()), &rows),
    [3, 4, 5, 6]
  );
  assert_eq!(
    match_items(
      Item::NAME
        .ascii_ci()
        .is_in(["helloworld".into(), "OTHER".into()]),
      &rows
    ),
    [1, 2, 6]
  );
  assert_eq!(
    match_items(
      Item::NAME
        .ascii_ci()
        .not_in(["helloworld".into(), "OTHER".into()]),
      &rows
    ),
    [3, 4, 5]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().starts_with("hElLo"), &rows),
    [1, 2]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().ends_with("WORLD"), &rows),
    [1, 2]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().contains("LoWo"), &rows),
    [1, 2]
  );
  assert_eq!(
    match_items(!Item::NAME.ascii_ci().contains("LoWo"), &rows),
    [3, 4, 5, 6]
  );
  // '@' (0x40) is immediately before 'A' (0x41) while '[' (0x5B) is after 'Z'.
  assert_eq!(
    match_items(Item::NAME.ascii_ci().starts_with("x@"), &rows),
    [3]
  );
}

#[test]
fn text_ascii_ci_does_not_fold_non_ascii() {
  let rows = [
    Item {
      name: "æon".into(),
      ..Item::base(1)
    },
    Item {
      name: "Æon".into(),
      ..Item::base(2)
    },
    Item {
      name: "café".into(),
      ..Item::base(3)
    },
    Item {
      name: "cafÉ".into(),
      ..Item::base(4)
    },
    Item {
      name: "über".into(),
      ..Item::base(5)
    },
    Item {
      name: "Über".into(),
      ..Item::base(6)
    },
    Item {
      name: "straße".into(),
      ..Item::base(7)
    },
  ];
  assert_eq!(
    match_items(Item::NAME.ascii_ci().eq("æON".into()), &rows),
    [1]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().eq("ÆON".into()), &rows),
    [2]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().is_in(["CAFé".into()]), &rows),
    [3]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().ends_with("É"), &rows),
    [4]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().starts_with("ü"), &rows),
    [5]
  );
  assert_eq!(
    match_items(Item::NAME.ascii_ci().starts_with("Ü"), &rows),
    [6]
  );
  assert!(match_items(Item::NAME.ascii_ci().contains("SS"), &rows).is_empty());
}

#[test]
fn text_ordering_exact_utf8_codepoints() {
  let rows = [
    Item {
      name: "Z".into(),
      ..Item::base(1)
    },
    Item {
      name: "a".into(),
      ..Item::base(2)
    },
    Item {
      name: "\u{00E9}".into(), // é
      ..Item::base(3)
    },
    Item {
      name: "\u{D7FF}".into(),
      ..Item::base(4)
    },
    Item {
      name: "\u{E000}".into(),
      ..Item::base(5)
    },
    Item {
      name: "\u{10FFFF}".into(),
      ..Item::base(6)
    },
  ];
  assert_eq!(match_items(Item::NAME.lt("a".into()), &rows), [1]);
  assert_eq!(
    match_items(Item::NAME.le("\u{00E9}".into()), &rows),
    [1, 2, 3]
  );
  assert_eq!(match_items(Item::NAME.gt("\u{D7FF}".into()), &rows), [5, 6]);
  assert_eq!(
    match_items(Item::NAME.ge("\u{D7FF}".into()), &rows),
    [4, 5, 6]
  );
  assert_eq!(
    match_items(Item::NAME.lt("\u{10FFFF}".into()), &rows),
    [1, 2, 3, 4, 5]
  );
}

#[test]
fn text_ops_unavailable_on_equality_only_scalar() {
  let rows = [
    Item {
      tag_id: OpaqueId("00000000-0000-0000-0000-000000000001".into()),
      ..Item::base(1)
    },
    Item {
      tag_id: OpaqueId("00000000-0000-0000-0000-000000000002".into()),
      ..Item::base(2)
    },
  ];
  let u1 = OpaqueId("00000000-0000-0000-0000-000000000001".into());
  let u2 = OpaqueId("00000000-0000-0000-0000-000000000002".into());
  assert_eq!(match_items(Item::TAG_ID.eq(u1.clone()), &rows), [1]);
  assert_eq!(match_items(Item::TAG_ID.ne(u1), &rows), [2]);
  assert_eq!(match_items(Item::TAG_ID.is_in([u2.clone()]), &rows), [2]);
  assert_eq!(match_items(Item::TAG_ID.not_in([u2]), &rows), [1]);
}

#[cfg(case_text_search_on_equal_scalar)]
fn text_search_on_equal_scalar() -> Filter<Item> {
  Item::TAG_ID.contains("0001")
}

#[test]
fn regex_matches_rejected_as_not_yet() {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let input = ItemFilter {
    pattern: Presence::Value(Matching::default().with_matches(Utf8Bytes::from("^alpha$"))),
    ..ItemFilter::default()
  };
  let req = gate.read(&input);
  let err = gate.check(req).unwrap_err();
  assert!(
    matches!(err, Rejection::NotYet(why) if why.what() == "a regular expression"),
    "{err:?}"
  );
}

// ---- 5. Collections and composites

#[test]
fn scalar_collection_operators_across_types() {
  let b = |s: &'static [u8]| Bytes::from(s);
  let rows = [
    Item {
      tags: vec!["a".into(), "b".into()],
      nums: vec![1, 2],
      floats: vec![1.5, 2.5],
      decs: vec![Dec::new(10, 1), Dec::new(25, 1)],
      flags: vec![true],
      blobs: vec![b(b"\x01"), b(b"\x02")],
      times: vec![Stamp::new(10), Stamp::new(20)],
      statuses: vec![Status::Active, Status::Paused],
      ..Item::base(1)
    },
    Item {
      tags: vec!["b".into(), "c".into()],
      nums: vec![2, 3],
      floats: vec![2.5],
      decs: vec![Dec::new(100, 2)],
      flags: vec![true, false],
      blobs: vec![b(b"\x02")],
      times: vec![Stamp::new(20)],
      statuses: vec![Status::Closed],
      ..Item::base(2)
    },
    Item::base(3),
  ];
  assert_eq!(match_items(Item::TAGS.has("a".into()), &rows), [1]);
  assert_eq!(match_items(!Item::TAGS.has("a".into()), &rows), [2, 3]);
  assert_eq!(
    match_items(Item::TAGS.has_all(["a".into(), "b".into()]), &rows),
    [1]
  );
  assert_eq!(
    match_items(Item::TAGS.has_any(["a".into(), "c".into()]), &rows),
    [1, 2]
  );
  assert_eq!(
    match_items(Item::TAGS.within_set(["a".into(), "b".into()]), &rows),
    [1, 3]
  );
  assert_eq!(match_items(Item::TAGS.is_empty(), &rows), [3]);
  assert_eq!(match_items(!Item::TAGS.is_empty(), &rows), [1, 2]);
  assert_eq!(match_items(Item::TAGS.count().eq(2), &rows), [1, 2]);
  assert_eq!(match_items(Item::TAGS.count().lt(2), &rows), [3]);
  assert_eq!(match_items(Item::NUMS.has_all([1, 2]), &rows), [1]);
  assert_eq!(match_items(Item::FLOATS.has(1.5), &rows), [1]);
  assert_eq!(match_items(Item::DECS.has(Dec::new(1, 0)), &rows), [1, 2]);
  assert_eq!(match_items(Item::FLAGS.has(false), &rows), [2]);
  assert_eq!(match_items(Item::BLOBS.has(b(b"\x01")), &rows), [1]);
  assert_eq!(match_items(Item::TIMES.has(Stamp::new(10)), &rows), [1]);
  assert_eq!(
    match_items(
      Item::STATUSES.has_any([Status::Active, Status::Closed]),
      &rows
    ),
    [1, 2]
  );
}

#[test]
fn collection_element_quantifiers_nested_logic() {
  let rows = [
    Item {
      tags: vec!["Alpha".into(), "Beta".into()],
      pairs: vec![
        TagPair {
          name: "x".into(),
          score: Some(10),
        },
        TagPair {
          name: "y".into(),
          score: Some(20),
        },
      ],
      ..Item::base(1)
    },
    Item {
      tags: vec!["ALPHA".into(), "gamma".into()],
      pairs: vec![
        TagPair {
          name: "x".into(),
          score: Some(5),
        },
        TagPair {
          name: "z".into(),
          score: None,
        },
      ],
      ..Item::base(2)
    },
    Item {
      tags: vec![],
      pairs: vec![],
      ..Item::base(3)
    },
  ];
  let item = Item::TAGS.item();
  let has_folded = Item::TAGS.any(
    item
      .ascii_ci()
      .starts_with("al")
      .and(!item.ascii_ci().contains("zz")),
  );
  assert_eq!(match_items(has_folded, &rows), [1, 2]);
  assert_eq!(
    match_items(Item::TAGS.none(item.ascii_ci().eq("GAMMA".into())), &rows),
    [1, 3]
  );
  assert_eq!(
    match_items(
      Item::TAGS.all(
        item
          .ascii_ci()
          .starts_with("a")
          .or(item.ascii_ci().starts_with("b"))
      ),
      &rows
    ),
    [1, 3]
  );

  assert_eq!(
    match_items(
      Item::PAIRS.any(TagPair::NAME.eq("x".into()).and(TagPair::SCORE.ge(10))),
      &rows
    ),
    [1]
  );
  assert_eq!(
    match_items(Item::PAIRS.all(TagPair::SCORE.ge(10)), &rows),
    [1, 3]
  );
  assert_eq!(
    match_items(Item::PAIRS.none(TagPair::SCORE.is_null()), &rows),
    [1, 3]
  );
}

#[test]
fn nullable_collection_null_differs_from_empty() {
  let rows = [
    Item {
      opt_tags: None,
      ..Item::base(1)
    },
    Item {
      opt_tags: Some(vec![]),
      ..Item::base(2)
    },
    Item {
      opt_tags: Some(vec!["a".into()]),
      ..Item::base(3)
    },
  ];
  assert_eq!(match_items(Item::OPT_TAGS.is_null(), &rows), [1]);
  assert_eq!(match_items(Item::OPT_TAGS.is_present(), &rows), [2, 3]);

  // Empty `has_all([])` reduces to `Filter::always()` (every row, including null).
  assert_eq!(match_items(Item::OPT_TAGS.has_all([]), &rows), [1, 2, 3]);
  assert!(match_items(!Item::OPT_TAGS.has_all([]), &rows).is_empty());

  let item = Item::OPT_TAGS.item();
  for filter in [
    Item::OPT_TAGS.has("a".into()),
    !Item::OPT_TAGS.has("a".into()),
    Item::OPT_TAGS.has_all(["a".into()]),
    !Item::OPT_TAGS.has_all(["a".into()]),
    Item::OPT_TAGS.has_any(["a".into()]),
    !Item::OPT_TAGS.has_any(["a".into()]),
    Item::OPT_TAGS.within_set([]),
    !Item::OPT_TAGS.within_set([]),
    Item::OPT_TAGS.any(item.eq("a".into())),
    !Item::OPT_TAGS.any(item.eq("a".into())),
    Item::OPT_TAGS.all(item.eq("a".into())),
    !Item::OPT_TAGS.all(item.eq("a".into())),
    Item::OPT_TAGS.none(item.eq("a".into())),
    !Item::OPT_TAGS.none(item.eq("a".into())),
    Item::OPT_TAGS.is_empty(),
    !Item::OPT_TAGS.is_empty(),
    Item::OPT_TAGS.count().eq(0),
    !Item::OPT_TAGS.count().eq(0),
  ] {
    assert!(!match_items(filter, &rows).contains(&1));
  }
  assert_eq!(match_items(Item::OPT_TAGS.is_empty(), &rows), [2]);
  assert_eq!(match_items(Item::OPT_TAGS.count().eq(0), &rows), [2]);
}

#[test]
fn nullable_elements_inside_collection() {
  let rows = [
    Item {
      sparse: vec![Some(1), None],
      ..Item::base(1)
    },
    Item {
      sparse: vec![Some(1), Some(2)],
      ..Item::base(2)
    },
    Item {
      sparse: vec![],
      ..Item::base(3)
    },
    Item {
      sparse: vec![None],
      ..Item::base(4)
    },
  ];
  let el = Item::SPARSE.item();
  assert_eq!(match_items(Item::SPARSE.count().eq(2), &rows), [1, 2]);
  assert_eq!(match_items(Item::SPARSE.count().eq(1), &rows), [4]);
  assert_eq!(match_items(Item::SPARSE.any(el.is_null()), &rows), [1, 4]);
  assert_eq!(match_items(Item::SPARSE.all(el.gt(0)), &rows), [2, 3]);
  assert_eq!(match_items(Item::SPARSE.none(el.is_null()), &rows), [2, 3]);
}

#[test]
fn composite_member_nested_nullable_and_whole_equality() {
  let a1 = Address {
    city: "Oslo".into(),
    zip: Some(100),
    detail: Some(Detail {
      code: "N1".into(),
      weight: Some(5),
    }),
  };
  let a2 = Address {
    city: "Paris".into(),
    zip: Some(200),
    detail: None,
  };
  let rows = [
    Item {
      addr: Some(a1.clone()),
      fixed_addr: a1.clone(),
      ..Item::base(1)
    },
    Item {
      addr: Some(a2.clone()),
      fixed_addr: a2.clone(),
      ..Item::base(2)
    },
    Item {
      addr: None,
      fixed_addr: a2,
      ..Item::base(3)
    },
  ];
  assert_eq!(
    match_items(Item::ADDR.then(Address::CITY).eq("Oslo".into()), &rows),
    [1]
  );
  assert_eq!(
    match_items(
      Item::ADDR
        .then(Address::DETAIL)
        .then(Detail::CODE)
        .eq("N1".into()),
      &rows
    ),
    [1]
  );
  assert_eq!(
    match_items(
      Item::ADDR
        .then(Address::DETAIL)
        .then(Detail::WEIGHT)
        .is_null(),
      &rows
    ),
    [2, 3]
  );
  assert_eq!(
    match_items(Item::ADDR.then(Address::CITY).is_null(), &rows),
    [3]
  );
  assert_eq!(match_items(Item::FIXED_ADDR.eq(a1.clone()), &rows), [1]);
  assert_eq!(match_items(Item::FIXED_ADDR.ne(a1.clone()), &rows), [2, 3]);
  assert_eq!(
    match_items(Item::FIXED_ADDR.is_in([a1.clone()]), &rows),
    [1]
  );
  assert_eq!(
    match_items(Item::FIXED_ADDR.not_in([a1.clone()]), &rows),
    [2, 3]
  );
  assert_eq!(match_items(Item::ADDR.eq(a1.clone()), &rows), [1]);
  assert_eq!(match_items(Item::ADDR.ne(a1.clone()), &rows), [2]);
  assert_eq!(match_items(Item::ADDR.differs_from(a1), &rows), [2, 3]);
}

// ---- 6. Relations

fn relation_fixture() -> (Vec<Org>, Vec<Team>, Vec<Group>, Vec<Member>) {
  let orgs = vec![
    Org {
      id: 1,
      tenant: 1,
      name: "Core".into(),
      tier: Some(1),
      hq: Some(Address {
        city: "Bern".into(),
        zip: Some(3000),
        detail: Some(Detail {
          code: "CH".into(),
          weight: Some(9),
        }),
      }),
    },
    Org {
      id: 2,
      tenant: 1,
      name: "Labs".into(),
      tier: None,
      hq: None,
    },
    Org {
      id: 3,
      tenant: 2, // hidden from tenant 1
      name: "SecretOrg".into(),
      tier: Some(1),
      hq: None,
    },
  ];
  let teams = vec![
    Team {
      id: 10,
      tenant: 1,
      name: "Alpha".into(),
      org_id: Some(1),
    },
    Team {
      id: 11,
      tenant: 1,
      name: "Beta".into(),
      org_id: Some(2),
    },
    Team {
      id: 12,
      tenant: 1,
      name: "HiddenOrgTeam".into(),
      org_id: Some(3),
    },
    Team {
      id: 13,
      tenant: 2, // hidden from tenant 1
      name: "ForeignTeam".into(),
      org_id: Some(3),
    },
  ];
  let groups = vec![
    Group {
      id: 100,
      tenant: 1,
      label: "rust".into(),
    },
    Group {
      id: 101,
      tenant: 1,
      label: "sql".into(),
    },
    Group {
      id: 102,
      tenant: 2, // hidden from tenant 1
      label: "secret".into(),
    },
  ];
  let members = vec![
    Member {
      rank: Some(10),
      team_id: Some(10),
      group_ids: vec![100, 101],
      parent_id: None,
      partner_id: Some(2),
      peer_ids: vec![2, 3],
      ..Member::new(1, 1, "alice")
    },
    Member {
      rank: Some(20),
      team_id: Some(11),
      group_ids: vec![100],
      parent_id: Some(1),
      partner_id: Some(1),
      peer_ids: vec![1],
      ..Member::new(2, 1, "bob")
    },
    Member {
      rank: None,
      team_id: None, // null FK
      group_ids: vec![],
      parent_id: Some(2),
      partner_id: None,
      peer_ids: vec![],
      ..Member::new(3, 1, "carol")
    },
    Member {
      rank: Some(5),
      team_id: Some(999),   // dangling FK
      group_ids: vec![102], // points only to hidden group
      parent_id: None,
      partner_id: None,
      peer_ids: vec![],
      ..Member::new(4, 1, "dave")
    },
    Member {
      rank: Some(30),
      team_id: Some(13), // guard-hidden target
      group_ids: vec![101],
      parent_id: None,
      partner_id: None,
      peer_ids: vec![],
      ..Member::new(5, 1, "erin")
    },
    Member {
      rank: Some(99),
      team_id: Some(10),
      group_ids: vec![100],
      parent_id: None,
      partner_id: None,
      peer_ids: vec![],
      ..Member::new(6, 2, "hidden-member")
    },
  ];
  (orgs, teams, groups, members)
}

fn match_members(
  filter: Filter<Member>,
  orgs: &[Org],
  teams: &[Team],
  groups: &[Group],
  members: &[Member],
) -> Vec<i64> {
  let settings = Settings::new();
  let query = Gate::trusted(&settings)
    .check(filter)
    .unwrap()
    .guard(&Viewer { tenant: 1 })
    .unwrap();
  let loaded = Loaded::new()
    .with(orgs)
    .with(teams)
    .with(groups)
    .with(members);
  let matcher = query.matcher_with(&loaded).unwrap();
  members
    .iter()
    .filter(|m| matcher.matches(*m))
    .map(|m| m.id)
    .collect()
}

#[test]
fn relation_to_one_is_excludes_null_dangling_and_hidden() {
  let (orgs, teams, groups, members) = relation_fixture();
  assert_eq!(
    match_members(
      Member::TEAM.is(Team::NAME.eq("Alpha".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1]
  );
  // Target row 13 exists with name "ForeignTeam" but is hidden by Viewer { tenant: 1 }.
  assert!(
    match_members(
      Member::TEAM.is(Team::NAME.eq("ForeignTeam".into())),
      &orgs,
      &teams,
      &groups,
      &members
    )
    .is_empty()
  );
}

#[test]
fn relation_to_one_negation_vs_missing_union() {
  let (orgs, teams, groups, members) = relation_fixture();
  let neg = !Member::TEAM.is(Team::NAME.eq("Alpha".into()));
  let inside_neg = Member::TEAM.is(!Team::NAME.eq("Alpha".into()));
  // Only member 2 has a visible team whose name is not "Alpha"; 3 (null), 4 (dangling), 5 (hidden) are excluded.
  assert_eq!(match_members(neg, &orgs, &teams, &groups, &members), [2]);
  assert_eq!(
    match_members(inside_neg.clone(), &orgs, &teams, &groups, &members),
    [2]
  );
  // Including missing/hidden targets requires explicitly disjoining `!is_found()`.
  let or_missing = (!Member::TEAM.is_found()).or(inside_neg);
  assert_eq!(
    match_members(or_missing, &orgs, &teams, &groups, &members),
    [2, 3, 4, 5]
  );
}

#[test]
fn relation_to_one_is_found_and_not_found() {
  let (orgs, teams, groups, members) = relation_fixture();
  assert_eq!(
    match_members(Member::TEAM.is_found(), &orgs, &teams, &groups, &members),
    [1, 2]
  );
  assert_eq!(
    match_members(!Member::TEAM.is_found(), &orgs, &teams, &groups, &members),
    [3, 4, 5]
  );
}

#[test]
fn relation_to_many_quantifiers_one_to_many_and_many_to_many() {
  let (orgs, teams, groups, members) = relation_fixture();
  let loaded = Loaded::new()
    .with(&orgs)
    .with(&teams)
    .with(&groups)
    .with(&members);
  let settings = Settings::new();
  let viewer = Viewer { tenant: 1 };
  let team_ids = |f: Filter<Team>| -> Vec<i64> {
    let q = Gate::trusted(&settings)
      .check(f)
      .unwrap()
      .guard(&viewer)
      .unwrap();
    let m = q.matcher_with(&loaded).unwrap();
    teams
      .iter()
      .filter(|t| m.matches(*t))
      .map(|t| t.id)
      .collect()
  };
  // 1:m Team -> Members (tenant 1 sees members 1 on team 10, 2 on team 11, none on team 12)
  assert_eq!(team_ids(Team::MEMBERS.any(Member::RANK.ge(15))), [11]);
  assert_eq!(team_ids(Team::MEMBERS.all(Member::RANK.ge(15))), [11, 12]);
  assert_eq!(team_ids(Team::MEMBERS.none(Member::RANK.ge(15))), [10, 12]);
  assert_eq!(team_ids(Team::MEMBERS.is_empty()), [12]);
  assert_eq!(team_ids(Team::MEMBERS.count().eq(1)), [10, 11]);
  assert_eq!(team_ids(Team::MEMBERS.count().eq(0)), [12]);

  // m:n Member -> Groups (member 4's only group 102 is hidden by tenant guard!)
  assert_eq!(
    match_members(
      Member::GROUPS.any(Group::LABEL.eq("rust".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1, 2]
  );
  assert_eq!(
    match_members(
      Member::GROUPS.all(Group::LABEL.eq("rust".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [2, 3, 4]
  );
  assert_eq!(
    match_members(
      Member::GROUPS.none(Group::LABEL.eq("sql".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [2, 3, 4]
  );
  assert_eq!(
    match_members(Member::GROUPS.is_empty(), &orgs, &teams, &groups, &members),
    [3, 4]
  );
  assert_eq!(
    match_members(
      Member::GROUPS.count().ge(2),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1]
  );

  // Backref m:n Group -> Members (member 6 is tenant 2, excluded by guard)
  let q = Gate::trusted(&settings)
    .check(Group::MEMBERS.count().eq(2))
    .unwrap()
    .guard(&viewer)
    .unwrap();
  let m = q.matcher_with(&loaded).unwrap();
  let g_ids: Vec<i64> = groups
    .iter()
    .filter(|g| m.matches(*g))
    .map(|g| g.id)
    .collect();
  assert_eq!(g_ids, [100, 101]);
}

#[test]
fn relation_multihop_chains_and_guards_at_every_hop() {
  let (orgs, teams, groups, members) = relation_fixture();
  let loaded = Loaded::new()
    .with(&orgs)
    .with(&teams)
    .with(&groups)
    .with(&members);
  let settings = Settings::new();
  let viewer = Viewer { tenant: 1 };

  // 2-hop to-one: Member -> Team -> Org
  assert_eq!(
    match_members(
      Member::TEAM.is(Team::ORG.is(Org::NAME.eq("Core".into()))),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1]
  );

  // 3-hop to-many: Org -> Team -> Member -> Group
  let org_ids = |f: Filter<Org>| -> Vec<i64> {
    let q = Gate::trusted(&settings)
      .check(f)
      .unwrap()
      .guard(&viewer)
      .unwrap();
    let m = q.matcher_with(&loaded).unwrap();
    orgs
      .iter()
      .filter(|o| m.matches(*o))
      .map(|o| o.id)
      .collect()
  };
  assert_eq!(
    org_ids(Org::TEAMS.any(Team::MEMBERS.any(Member::GROUPS.any(Group::LABEL.eq("sql".into()))))),
    [1]
  );
  assert_eq!(
    org_ids(Org::TEAMS.any(Team::MEMBERS.all(Member::RANK.ge(20)))),
    [2]
  );
  assert_eq!(
    org_ids(Org::TEAMS.any(Team::MEMBERS.none(Member::GROUPS.any(Group::LABEL.eq("sql".into()))))),
    [2]
  );

  // Relation -> composite -> nested composite -> scalar, and guard at Org blocks Team 12 -> Org 3.
  let team_ids = |f: Filter<Team>| -> Vec<i64> {
    let q = Gate::trusted(&settings)
      .check(f)
      .unwrap()
      .guard(&viewer)
      .unwrap();
    let m = q.matcher_with(&loaded).unwrap();
    teams
      .iter()
      .filter(|t| m.matches(*t))
      .map(|t| t.id)
      .collect()
  };
  assert_eq!(
    team_ids(
      Team::ORG.is(
        Org::HQ
          .then(Address::DETAIL)
          .then(Detail::CODE)
          .eq("CH".into())
      )
    ),
    [10]
  );
  assert!(team_ids(Team::ORG.is(Org::NAME.eq("SecretOrg".into()))).is_empty());
}

#[test]
fn self_relations_one_to_one_one_to_many_and_many_to_many() {
  let (orgs, teams, groups, members) = relation_fixture();
  // Self 1:1 partner / partner_of
  assert_eq!(
    match_members(
      Member::PARTNER.is(Member::NAME.eq("bob".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1]
  );
  assert_eq!(
    match_members(
      Member::PARTNER_OF.is(Member::NAME.eq("alice".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [2]
  );
  assert_eq!(
    match_members(
      !Member::PARTNER.is_found(),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [3, 4, 5]
  );

  // Self 1:m parent / children (1-hop & 2-hop grandparent: carol -> bob -> alice)
  assert_eq!(
    match_members(
      Member::PARENT.is(Member::PARENT.is(Member::NAME.eq("alice".into()))),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [3]
  );
  assert_eq!(
    match_members(
      Member::CHILDREN.any(Member::CHILDREN.any(Member::NAME.eq("carol".into()))),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1]
  );
  assert_eq!(
    match_members(
      Member::CHILDREN.none(Filter::always()),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [3, 4, 5]
  );

  // Self m:n peers / peer_of
  assert_eq!(
    match_members(
      Member::PEERS.any(Member::NAME.eq("carol".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1]
  );
  assert_eq!(
    match_members(
      Member::PEER_OF.any(Member::NAME.eq("alice".into())),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [2, 3]
  );
}

#[test]
fn relation_compound_foreign_key_and_partial_null() {
  let zones = [
    Zone {
      region: "eu".into(),
      code: 1,
      label: "west".into(),
    },
    Zone {
      region: "eu".into(),
      code: 2,
      label: "east".into(),
    },
  ];
  let nodes = [
    Node {
      id: 1,
      zone_region: Some("eu".into()),
      zone_code: Some(1),
    },
    Node {
      id: 2,
      zone_region: Some("eu".into()),
      zone_code: None, // partial null
    },
    Node {
      id: 3,
      zone_region: None,
      zone_code: Some(1), // partial null
    },
    Node {
      id: 4,
      zone_region: Some("eu".into()),
      zone_code: Some(9), // mismatched second part
    },
  ];
  let loaded = Loaded::new().with(&zones).with(&nodes);
  let settings = Settings::new();
  let run = |f: Filter<Node>| -> Vec<i64> {
    let q = Gate::trusted(&settings).check(f).unwrap();
    let m = q.matcher_with(&loaded).unwrap();
    nodes
      .iter()
      .filter(|n| m.matches(*n))
      .map(|n| n.id)
      .collect()
  };
  assert_eq!(run(Node::ZONE.is(Zone::LABEL.eq("west".into()))), [1]);
  assert_eq!(run(Node::ZONE.is_found()), [1]);
  assert_eq!(run(!Node::ZONE.is_found()), [2, 3, 4]);
}

#[test]
fn relation_quantifiers_with_scalar_and_nested_boolean_filters() {
  let (orgs, teams, groups, members) = relation_fixture();
  let f = Member::RANK.is_present().and(
    Member::TEAM
      .is(Team::ORG.is(Org::TIER.is_null().or(Org::NAME.eq("Core".into()))))
      .and(
        Member::GROUPS.any(
          Group::LABEL
            .eq("rust".into())
            .and(!Group::LABEL.eq("sql".into())),
        ),
      ),
  );
  assert_eq!(match_members(f, &orgs, &teams, &groups, &members), [1, 2]);

  let only_non_null_tier = Member::TEAM.is(Team::ORG.is(Org::TIER.eq(1)));
  assert_eq!(
    match_members(only_non_null_tier, &orgs, &teams, &groups, &members),
    [1]
  );
}

#[test]
fn relation_path_through_to_one_value_and_is_null() {
  let (orgs, teams, groups, members) = relation_fixture();
  let team_name = Member::TEAM.then(Team::NAME);
  let org_tier = Member::TEAM.then(Team::ORG.then(Org::TIER));

  assert_eq!(
    match_members(
      team_name.eq("Alpha".into()),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [1]
  );
  // Negated value test still requires a visible target.
  assert_eq!(
    match_members(
      team_name.ne("Alpha".into()),
      &orgs,
      &teams,
      &groups,
      &members
    ),
    [2]
  );
  // Missing/dangling/hidden target counts as null for `is_null()`.
  assert_eq!(
    match_members(team_name.is_null(), &orgs, &teams, &groups, &members),
    [3, 4, 5]
  );
  assert_eq!(
    match_members(team_name.is_present(), &orgs, &teams, &groups, &members),
    [1, 2]
  );
  // 2-hop nullable field: member 1 has tier=Some(1); member 2 has Org(2) with tier=None; 3/4/5 have no visible team.
  assert_eq!(
    match_members(org_tier.is_present(), &orgs, &teams, &groups, &members),
    [1]
  );
  assert_eq!(
    match_members(org_tier.is_null(), &orgs, &teams, &groups, &members),
    [2, 3, 4, 5]
  );
}

// ---- 7. Nested logical filters

#[test]
fn logical_conjunction_forms_agree() {
  let rows = [1, 5, 10, 15, 20].map(|v| Item {
    signed: v,
    ..Item::base(v)
  });
  let by_and = match_items(Item::SIGNED.ge(5).and(Item::SIGNED.le(15)), &rows);
  let by_all = match_items(
    Filter::all([Item::SIGNED.ge(5), Item::SIGNED.le(15)]),
    &rows,
  );

  let settings = Settings::new();
  let chained_q = Gate::trusted(&settings)
    .check(
      Request::list()
        .filter(Item::SIGNED.ge(5))
        .filter(Item::SIGNED.le(15)),
    )
    .unwrap();
  let chained = chained_q.matcher().unwrap();
  let by_req: Vec<i64> = rows
    .iter()
    .filter(|r| chained.matches(*r))
    .map(|r| r.id)
    .collect();

  let input = ItemFilter {
    signed: Presence::Value(Ordered::default().with_ge(5).with_le(15)),
    ..ItemFilter::default()
  };
  let by_input = match_client_items(&input, &rows);

  assert_eq!(by_and, [5, 10, 15]);
  assert_eq!(by_all, by_and);
  assert_eq!(by_req, by_and);
  assert_eq!(by_input, by_and);
}

#[test]
fn logical_disjunction_forms_agree() {
  let rows = [1, 5, 10, 15, 20].map(|v| Item {
    signed: v,
    ..Item::base(v)
  });
  let by_or = match_items(Item::SIGNED.eq(1).or(Item::SIGNED.eq(15)), &rows);
  let by_any = match_items(
    Filter::any([Item::SIGNED.eq(1), Item::SIGNED.eq(15)]),
    &rows,
  );
  assert_eq!(by_or, [1, 15]);
  assert_eq!(by_any, by_or);
}

#[test]
fn logical_negation_double_and_triple_with_nulls() {
  let rows = [
    Item {
      opt_num: Some(1),
      ..Item::base(1)
    },
    Item {
      opt_num: Some(2),
      ..Item::base(2)
    },
    Item {
      opt_num: None,
      ..Item::base(3)
    },
  ];
  let base = Item::OPT_NUM.eq(1);
  assert_eq!(match_items(base.clone(), &rows), [1]);
  assert_eq!(match_items(!base.clone(), &rows), [2]);
  assert_eq!(match_items(!!base.clone(), &rows), [1]);
  assert_eq!(match_items(!!!base, &rows), [2]);

  assert_eq!(match_items(!Item::OPT_NUM.is_null(), &rows), [1, 2]);
  assert_eq!(match_items(!!Item::OPT_NUM.is_null(), &rows), [3]);
}

#[test]
fn logical_precedence_and_de_morgan_laws() {
  let rows = [
    Item {
      signed: 1,
      active: true,
      opt_num: Some(1),
      ..Item::base(1)
    },
    Item {
      signed: 1,
      active: false,
      opt_num: Some(2),
      ..Item::base(2)
    },
    Item {
      signed: 2,
      active: true,
      opt_num: None,
      ..Item::base(3)
    },
    Item {
      signed: 2,
      active: false,
      opt_num: Some(1),
      ..Item::base(4)
    },
  ];
  let a = || Item::SIGNED.eq(1);
  let b = || Item::ACTIVE.eq(true);
  let c = || Item::OPT_NUM.eq(1);

  // (a OR b) AND c  vs  a OR (b AND c)
  assert_eq!(match_items(a().or(b()).and(c()), &rows), [1]);
  assert_eq!(match_items(a().or(b().and(c())), &rows), [1, 2]);

  // !(a AND b)  vs  (!a) AND b
  assert_eq!(match_items(!(a().and(b())), &rows), [2, 3, 4]);
  assert_eq!(match_items((!a()).and(b()), &rows), [3]);

  // De Morgan laws hold identically even with nullable c.
  assert_eq!(
    match_items(!(b().or(c())), &rows),
    match_items((!b()).and(!c()), &rows)
  );
  assert_eq!(
    match_items(!(b().and(c())), &rows),
    match_items((!b()).or(!c()), &rows)
  );
}

#[test]
fn logical_deep_and_wide_trees_respect_limits() {
  let deep_settings = Settings::new().with_limits(Limits::untrusted().with(Limit::Depth, 4));
  let deep_gate = Gate::untrusted(&deep_settings);

  // Nested alternation of AND/OR groups exceeds depth 4 cleanly without stack overflow.
  let mut deep = Item::SIGNED.eq(1);
  for i in 0..8u32 {
    deep = if i.is_multiple_of(2) {
      Filter::all([deep, Item::ACTIVE.eq(true)])
    } else {
      Filter::any([deep, Item::ACTIVE.eq(false)])
    };
  }
  let err = deep_gate.check(deep).unwrap_err();
  assert!(
    matches!(err, Rejection::Limit(l) if l.which() == Limit::Depth),
    "{err:?}"
  );

  let wide_settings = Settings::new().with_limits(Limits::untrusted().with(Limit::Nodes, 12));
  let wide_gate = Gate::untrusted(&wide_settings);
  let ok_wide = Filter::any((0..6).map(|i| Item::SIGNED.eq(i)));
  assert!(wide_gate.check(ok_wide).is_ok());

  let too_wide = Filter::any((0..20).map(|i| Item::SIGNED.eq(i)));
  let err = wide_gate.check(too_wide).unwrap_err();
  assert!(
    matches!(err, Rejection::Limit(l) if l.which() == Limit::Nodes),
    "{err:?}"
  );
}

// ---- 8. Orders and nulls placement

#[test]
fn order_single_key_asc_and_desc_across_scalar_types() {
  let rows = [
    Item {
      active: true,
      signed: 10,
      amount: Dec::new(200, 2), // 2.00
      ratio: f64::NAN,
      name: "charlie".into(),
      raw: Bytes::from(&b"\x02"[..]),
      at: Stamp::new(300),
      ..Item::base(1)
    },
    Item {
      active: false,
      signed: -5,
      amount: Dec::new(5, 1), // 0.5
      ratio: -0.0,
      name: "alpha".into(),
      raw: Bytes::from(&b"\x00"[..]),
      at: Stamp::new(-100),
      ..Item::base(2)
    },
    Item {
      active: true,
      signed: 0,
      amount: Dec::new(150, 2), // 1.50
      ratio: 1.0,
      name: "bravo".into(),
      raw: Bytes::from(&b"\x01"[..]),
      at: Stamp::new(50),
      ..Item::base(3)
    },
  ];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let ordered = |key: SortKey<Item>| -> Vec<i64> {
    let req = Request::list().order([key]).take(Take::first(10));
    let q = gate.check(req).unwrap();
    let m = q.matcher().unwrap();
    m.page(&gate, &rows)
      .unwrap()
      .items()
      .iter()
      .map(|r| r.id)
      .collect()
  };
  assert_eq!(ordered(Item::ACTIVE.asc()), [2, 1, 3]);
  assert_eq!(ordered(Item::ACTIVE.desc()), [3, 1, 2]);
  assert_eq!(ordered(Item::SIGNED.asc()), [2, 3, 1]);
  assert_eq!(ordered(Item::SIGNED.desc()), [1, 3, 2]);
  assert_eq!(ordered(Item::AMOUNT.asc()), [2, 3, 1]);
  assert_eq!(ordered(Item::AMOUNT.desc()), [1, 3, 2]);
  assert_eq!(ordered(Item::RATIO.asc()), [2, 3, 1]);
  assert_eq!(ordered(Item::RATIO.desc()), [1, 3, 2]);
  assert_eq!(ordered(Item::NAME.asc()), [2, 3, 1]);
  assert_eq!(ordered(Item::NAME.desc()), [1, 3, 2]);
  assert_eq!(ordered(Item::RAW.asc()), [2, 3, 1]);
  assert_eq!(ordered(Item::RAW.desc()), [1, 3, 2]);
  assert_eq!(ordered(Item::AT.asc()), [2, 3, 1]);
  assert_eq!(ordered(Item::AT.desc()), [1, 3, 2]);
}

#[test]
fn order_multi_key_priority_and_mixed_directions() {
  let rows = [
    SortRow {
      k2: "a".into(),
      k3: 2,
      ..SortRow::new("r1", 1)
    },
    SortRow {
      k2: "b".into(),
      k3: 1,
      ..SortRow::new("r2", 1)
    },
    SortRow {
      k2: "b".into(),
      k3: 2,
      ..SortRow::new("r3", 1)
    },
    SortRow {
      k2: "a".into(),
      k3: 1,
      ..SortRow::new("r4", 2)
    },
  ];
  assert_eq!(
    sort_ids(
      [SortRow::K1.asc(), SortRow::K2.desc(), SortRow::K3.asc()],
      &rows
    ),
    ["r2", "r3", "r1", "r4"]
  );
}

#[test]
fn order_single_nullable_key_nulls_first_and_last() {
  let rows = [
    SortRow {
      n1: Some(2),
      ..SortRow::new("a", 0)
    },
    SortRow {
      n1: None,
      ..SortRow::new("b", 0)
    },
    SortRow {
      n1: Some(1),
      ..SortRow::new("c", 0)
    },
    SortRow {
      n1: None,
      ..SortRow::new("d", 0)
    },
  ];
  assert_eq!(
    sort_ids([SortRow::N1.asc().nulls_first()], &rows),
    ["b", "d", "c", "a"]
  );
  assert_eq!(
    sort_ids([SortRow::N1.asc().nulls_last()], &rows),
    ["c", "a", "b", "d"]
  );
  assert_eq!(
    sort_ids([SortRow::N1.desc().nulls_first()], &rows),
    ["d", "b", "a", "c"]
  );
  assert_eq!(
    sort_ids([SortRow::N1.desc().nulls_last()], &rows),
    ["a", "c", "d", "b"]
  );
}

#[test]
fn order_two_nullable_keys_all_direction_and_null_combinations() {
  let rows = [
    SortRow {
      n1: None,
      n2: None,
      ..SortRow::new("r1", 0)
    },
    SortRow {
      n1: None,
      n2: Some("a".into()),
      ..SortRow::new("r2", 0)
    },
    SortRow {
      n1: None,
      n2: Some("b".into()),
      ..SortRow::new("r3", 0)
    },
    SortRow {
      n1: Some(1),
      n2: None,
      ..SortRow::new("r4", 0)
    },
    SortRow {
      n1: Some(1),
      n2: Some("a".into()),
      ..SortRow::new("r5", 0)
    },
    SortRow {
      n1: Some(2),
      n2: None,
      ..SortRow::new("r6", 0)
    },
    SortRow {
      n1: Some(2),
      n2: Some("b".into()),
      ..SortRow::new("r7", 0)
    },
  ];
  fn cmp_opt<T: Ord>(
    a: &Option<T>,
    b: &Option<T>,
    desc: bool,
    nulls_first: bool,
  ) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a, b) {
      (None, None) => Ordering::Equal,
      (None, Some(_)) => {
        if nulls_first {
          Ordering::Less
        } else {
          Ordering::Greater
        }
      }
      (Some(_), None) => {
        if nulls_first {
          Ordering::Greater
        } else {
          Ordering::Less
        }
      }
      (Some(x), Some(y)) => {
        if desc {
          y.cmp(x)
        } else {
          x.cmp(y)
        }
      }
    }
  }
  for d1 in [false, true] {
    for f1 in [false, true] {
      for d2 in [false, true] {
        for f2 in [false, true] {
          let k1 = if d1 {
            SortRow::N1.desc()
          } else {
            SortRow::N1.asc()
          };
          let k1 = if f1 {
            k1.nulls_first()
          } else {
            k1.nulls_last()
          };
          let k2 = if d2 {
            SortRow::N2.desc()
          } else {
            SortRow::N2.asc()
          };
          let k2 = if f2 {
            k2.nulls_first()
          } else {
            k2.nulls_last()
          };
          let got = sort_ids([k1, k2], &rows);
          let mut expected: Vec<&SortRow> = rows.iter().collect();
          expected.sort_by(|a, b| {
            cmp_opt(&a.n1, &b.n1, d1, f1)
              .then_with(|| cmp_opt(&a.n2, &b.n2, d2, f2))
              .then_with(|| if d2 { b.id.cmp(&a.id) } else { a.id.cmp(&b.id) })
          });
          let expected_ids: Vec<String> = expected.into_iter().map(|r| r.id.clone()).collect();
          assert_eq!(got, expected_ids, "d1={d1} f1={f1} d2={d2} f2={f2}");
        }
      }
    }
  }
}

#[test]
fn order_automatic_key_tie_breaking_and_redundant_keys() {
  let rows = [
    SortRow {
      k2: "z".into(),
      ..SortRow::new("id-b", 1)
    },
    SortRow {
      k2: "a".into(),
      ..SortRow::new("id-a", 1)
    },
    SortRow {
      k2: "m".into(),
      ..SortRow::new("id-c", 1)
    },
  ];
  // Entity key follows the direction of the last kept sort key.
  assert_eq!(
    sort_ids([SortRow::K1.asc()], &rows),
    ["id-a", "id-b", "id-c"]
  );
  assert_eq!(
    sort_ids([SortRow::K1.desc()], &rows),
    ["id-c", "id-b", "id-a"]
  );
  // Duplicate sort key is ignored (keeps the first direction).
  assert_eq!(
    sort_ids([SortRow::K1.asc(), SortRow::K1.desc()], &rows),
    ["id-a", "id-b", "id-c"]
  );
  // Keys trailing a complete primary key are ignored.
  assert_eq!(
    sort_ids([SortRow::ID.asc(), SortRow::K2.desc()], &rows),
    ["id-a", "id-b", "id-c"]
  );
}

#[test]
fn order_by_composite_and_nested_composite_members() {
  let rows = [
    SortRow {
      addr: Some(Address {
        city: "Rome".into(),
        zip: None,
        detail: Some(Detail {
          code: "IT".into(),
          weight: Some(20),
        }),
      }),
      ..SortRow::new("r1", 0)
    },
    SortRow {
      addr: Some(Address {
        city: "Berlin".into(),
        zip: None,
        detail: Some(Detail {
          code: "DE".into(),
          weight: Some(10),
        }),
      }),
      ..SortRow::new("r2", 0)
    },
    SortRow {
      addr: Some(Address {
        city: "Athens".into(),
        zip: None,
        detail: None,
      }),
      ..SortRow::new("r3", 0)
    },
    SortRow {
      addr: None,
      ..SortRow::new("r4", 0)
    },
  ];
  assert_eq!(
    sort_ids(
      [SortRow::ADDR.then(Address::CITY).asc().nulls_last()],
      &rows
    ),
    ["r3", "r2", "r1", "r4"]
  );
  assert_eq!(
    sort_ids(
      [SortRow::ADDR
        .then(Address::DETAIL)
        .then(Detail::WEIGHT)
        .desc()
        .nulls_first()],
      &rows
    ),
    ["r4", "r3", "r1", "r2"]
  );
}

#[test]
fn order_empty_falls_back_to_entity_key_asc() {
  let rows = [
    SortRow::new("id-3", 9),
    SortRow::new("id-1", 2),
    SortRow::new("id-2", 5),
  ];
  assert_eq!(sort_ids([], &rows), ["id-1", "id-2", "id-3"]);
}

#[test]
fn order_combined_with_relation_filter_no_duplicates() {
  let (orgs, teams, groups, members) = relation_fixture();
  let loaded = Loaded::new()
    .with(&orgs)
    .with(&teams)
    .with(&groups)
    .with(&members);
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  // Member 1 belongs to BOTH groups 100 and 101; relation filter must return member 1 once.
  let req = Request::list()
    .filter(Member::GROUPS.any(Group::LABEL.is_in(["rust".into(), "sql".into()])))
    .order([Member::NAME.desc()])
    .take(Take::first(10));
  let q = gate
    .check(req)
    .unwrap()
    .guard(&Viewer { tenant: 1 })
    .unwrap();
  let matcher = q.matcher_with(&loaded).unwrap();
  let page = matcher.page(&gate, &members).unwrap();
  let names: Vec<&str> = page.items().iter().map(|m| m.name.as_str()).collect();
  assert_eq!(names, ["erin", "bob", "alice"]);
}

// ---- 9. Cursors and pagination

#[test]
fn page_first_and_last_without_cursor_and_more_flags() {
  let rows = [
    SortRow::new("e", 5),
    SortRow::new("b", 2),
    SortRow::new("d", 4),
    SortRow::new("a", 1),
    SortRow::new("c", 3),
  ];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let base = Request::<SortRow>::list().order([SortRow::K1.asc()]);

  let p1 = gate
    .check(base.clone().take(Take::first(2)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  assert_eq!(
    p1.items().iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
    ["a", "b"]
  );
  assert_eq!((p1.before(), p1.after()), (More::No, More::Yes));

  // Take::last(2) preserves the order's own direction (["d", "e"], NOT ["e", "d"]).
  let p_last = gate
    .check(base.clone().take(Take::last(2)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  assert_eq!(
    p_last
      .items()
      .iter()
      .map(|r| r.id.as_str())
      .collect::<Vec<_>>(),
    ["d", "e"]
  );
  assert_eq!((p_last.before(), p_last.after()), (More::Yes, More::No));

  let p_all = gate
    .check(base.take(Take::first(5)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  assert_eq!(p_all.items().len(), 5);
  assert_eq!((p_all.before(), p_all.after()), (More::No, More::No));
}

#[test]
fn page_forward_after_and_backward_before_strictly_exclusive() {
  let rows = [
    SortRow::new("a", 1),
    SortRow::new("b", 2),
    SortRow::new("c", 3),
    SortRow::new("d", 4),
    SortRow::new("e", 5),
  ];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let base = Request::<SortRow>::list().order([SortRow::K1.asc()]);

  let p1 = gate
    .check(base.clone().take(Take::first(2)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  let tok_b = p1.end().unwrap().as_str();
  let p2 = gate
    .check(base.clone().take(Take::first(2).after(tok_b)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  assert_eq!(
    p2.items().iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
    ["c", "d"]
  );
  assert_eq!((p2.before(), p2.after()), (More::Perhaps, More::Yes));

  let tok_d = p2.end().unwrap().as_str();
  let back = gate
    .check(base.clone().take(Take::last(2).before(tok_d)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  assert_eq!(
    back
      .items()
      .iter()
      .map(|r| r.id.as_str())
      .collect::<Vec<_>>(),
    ["b", "c"]
  );
  assert_eq!((back.before(), back.after()), (More::Yes, More::Perhaps));

  assert_eq!(
    walk_forward(&gate, &base, &rows, 2, |r| r.id.clone()),
    ["a", "b", "c", "d", "e"]
  );
  assert_eq!(
    walk_backward(&gate, &base, &rows, 2, |r| r.id.clone()),
    ["a", "b", "c", "d", "e"]
  );
}

#[test]
fn page_past_end_and_before_start_are_empty() {
  let rows = [SortRow::new("a", 1), SortRow::new("b", 2)];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let base = Request::<SortRow>::list().order([SortRow::K1.asc()]);

  let all = gate
    .check(base.clone().take(Take::first(10)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  let first_tok = all.start().unwrap().as_str();
  let last_tok = all.end().unwrap().as_str();

  let past = gate
    .check(base.clone().take(Take::first(5).after(last_tok)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  assert!(past.items().is_empty());
  assert!(past.start().is_none() && past.end().is_none());
  assert_eq!((past.before(), past.after()), (More::Perhaps, More::No));

  let before = gate
    .check(base.take(Take::last(5).before(first_tok)))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &rows)
    .unwrap();
  assert!(before.items().is_empty());
  assert!(before.start().is_none() && before.end().is_none());
  assert_eq!((before.before(), before.after()), (More::No, More::Perhaps));
}

#[test]
fn page_cursor_over_duplicate_sort_keys_string_and_wide_i64_ids() {
  let rows = [
    SortRow::new("u-09b", 1),
    SortRow::new("u-01a", 1),
    SortRow::new("u-04z", 1),
    SortRow::new("u-02c", 2),
    SortRow::new("u-08f", 2),
  ];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let base = Request::<SortRow>::list().order([SortRow::K1.asc()]);
  let expected = ["u-01a", "u-04z", "u-09b", "u-02c", "u-08f"];
  for size in [1, 2] {
    assert_eq!(
      walk_forward(&gate, &base, &rows, size, |r| r.id.clone()),
      expected
    );
    assert_eq!(
      walk_backward(&gate, &base, &rows, size, |r| r.id.clone()),
      expected
    );
  }

  let wide_rows = [
    WideKeyRow {
      id: i64::MAX,
      bucket: 7,
    },
    WideKeyRow {
      id: i64::MIN,
      bucket: 7,
    },
    WideKeyRow {
      id: i64::MAX - 1,
      bucket: 7,
    },
    WideKeyRow { id: 0, bucket: 7 },
  ];
  let wide_base = Request::<WideKeyRow>::list().order([WideKeyRow::BUCKET.asc()]);
  let wide_expected = [
    i64::MIN.to_string(),
    "0".to_owned(),
    (i64::MAX - 1).to_string(),
    i64::MAX.to_string(),
  ];
  assert_eq!(
    walk_forward(&gate, &wide_base, &wide_rows, 1, |r| r.id.to_string()),
    wide_expected
  );
  assert_eq!(
    walk_backward(&gate, &wide_base, &wide_rows, 2, |r| r.id.to_string()),
    wide_expected
  );
}

#[test]
fn page_cursor_on_and_off_null_rows_all_modes() {
  let rows = [
    SortRow {
      n1: None,
      ..SortRow::new("n-a", 0)
    },
    SortRow {
      n1: None,
      ..SortRow::new("n-b", 0)
    },
    SortRow {
      n1: Some(10),
      ..SortRow::new("v-1", 0)
    },
    SortRow {
      n1: Some(20),
      ..SortRow::new("v-2", 0)
    },
  ];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let modes = [
    (
      SortRow::N1.asc().nulls_first(),
      ["n-a", "n-b", "v-1", "v-2"],
    ),
    (SortRow::N1.asc().nulls_last(), ["v-1", "v-2", "n-a", "n-b"]),
    (
      SortRow::N1.desc().nulls_first(),
      ["n-b", "n-a", "v-2", "v-1"],
    ),
    (
      SortRow::N1.desc().nulls_last(),
      ["v-2", "v-1", "n-b", "n-a"],
    ),
  ];
  for (key, expected) in modes {
    let base = Request::<SortRow>::list().order([key]);
    // Page size 1 forces anchors to land on EVERY row (both null and non-null) in both directions.
    assert_eq!(
      walk_forward(&gate, &base, &rows, 1, |r| r.id.clone()),
      expected
    );
    assert_eq!(
      walk_backward(&gate, &base, &rows, 1, |r| r.id.clone()),
      expected
    );
  }
}

#[test]
fn page_cursor_with_deleted_or_hidden_anchor_still_seeks() {
  let rows = [
    SortRow::new("a", 1),
    SortRow::new("b", 2),
    SortRow::new("c", 3),
    SortRow::new("d", 4),
  ];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let base = Request::<SortRow>::list().order([SortRow::K1.asc()]);
  let base_q = gate.check(base.clone()).unwrap();
  let matcher = base_q.matcher().unwrap();
  let tok_b = matcher.token(&gate, &rows[1]).unwrap();

  // Delete anchor row `b` from the slice: seeking still skips `a` and yields `c`, `d`.
  let remaining = [&rows[0], &rows[2], &rows[3]];
  let after_b = gate
    .check(base.clone().take(Take::first(5).after(tok_b.as_str())))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, remaining.iter().copied())
    .unwrap();
  assert_eq!(
    after_b
      .items()
      .iter()
      .map(|r| r.id.as_str())
      .collect::<Vec<_>>(),
    ["c", "d"]
  );
  let before_b = gate
    .check(base.take(Take::last(5).before(tok_b.as_str())))
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, remaining.iter().copied())
    .unwrap();
  assert_eq!(
    before_b
      .items()
      .iter()
      .map(|r| r.id.as_str())
      .collect::<Vec<_>>(),
    ["a"]
  );

  // Anchor row hidden by a guard on a guarded entity still seeks strictly beyond its encoded keys.
  let members = [
    Member::new(1, 1, "a"),
    Member::new(2, 2, "b"), // hidden from tenant 1
    Member::new(3, 1, "c"),
  ];
  let m_base = Request::<Member>::list().order([Member::NAME.asc()]);
  let tok_hidden = gate
    .check(m_base.clone())
    .unwrap()
    .guard(&Viewer { tenant: 2 })
    .unwrap()
    .matcher()
    .unwrap()
    .token(&gate, &members[1])
    .unwrap();
  let after_hidden = gate
    .check(m_base.take(Take::first(5).after(tok_hidden.as_str())))
    .unwrap()
    .guard(&Viewer { tenant: 1 })
    .unwrap()
    .matcher()
    .unwrap()
    .page(&gate, &members)
    .unwrap();
  assert_eq!(
    after_hidden
      .items()
      .iter()
      .map(|m| m.id)
      .collect::<Vec<_>>(),
    [3]
  );
}

#[test]
fn page_cursor_four_column_mixed_directions_and_composite_member() {
  let make = |id: &str, k1: i64, k2: &str, k3: i64, k4: i64, city: Option<&str>| SortRow {
    id: id.into(),
    k1,
    k2: k2.into(),
    k3,
    k4,
    n1: None,
    n2: None,
    addr: city.map(|c| Address {
      city: c.into(),
      zip: None,
      detail: None,
    }),
  };
  let rows = [
    make("r1", 1, "b", 1, 2, Some("Zurich")),
    make("r2", 1, "b", 1, 5, Some("Bern")),
    make("r3", 1, "b", 2, 1, None),
    make("r4", 1, "a", 1, 1, Some("Basel")),
    make("r5", 2, "a", 1, 1, Some("Bern")),
    make("r6", 1, "b", 1, 5, Some("Geneva")),
  ];
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let base4 = Request::<SortRow>::list().order([
    SortRow::K1.asc(),
    SortRow::K2.desc(),
    SortRow::K3.asc(),
    SortRow::K4.desc(),
  ]);
  // Tied on all 4 keys: r6 and r2 break ties by ID desc (direction of last kept key k4.desc()).
  let expected4 = ["r6", "r2", "r1", "r3", "r4", "r5"];
  for size in [1, 2, 3] {
    assert_eq!(
      walk_forward(&gate, &base4, &rows, size, |r| r.id.clone()),
      expected4
    );
    assert_eq!(
      walk_backward(&gate, &base4, &rows, size, |r| r.id.clone()),
      expected4
    );
  }

  let base_comp =
    Request::<SortRow>::list().order([SortRow::ADDR.then(Address::CITY).asc().nulls_last()]);
  let expected_comp = ["r4", "r2", "r5", "r6", "r1", "r3"];
  assert_eq!(
    walk_forward(&gate, &base_comp, &rows, 2, |r| r.id.clone()),
    expected_comp
  );
  assert_eq!(
    walk_backward(&gate, &base_comp, &rows, 2, |r| r.id.clone()),
    expected_comp
  );
}
