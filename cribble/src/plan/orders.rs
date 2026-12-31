//! What the tests of an order, of a seek and of a page token share: orders that somebody might ask
//! for, over rows of every entity.
use super::*;
use crate::{
  Cell, Composite, Entity, FieldPath, Link, ListKind, Members, NullOrder, One, Parts, Path,
  RawSortKey, Row, SortKey, Whole,
  fixture::{entities::*, n},
  guard::{Anywhere, Ready},
  kind::KindName,
  ops, pair,
  path::{Hop, Maybe, Never},
  reach::member,
};
use core::cmp::Ordering;
use std::{boxed::Box, collections::BTreeSet, format, string::String, vec};

/// How often a law is tried: more often where `TIMES` says so.
pub(super) fn times() -> usize {
  let times = std::option_env!("TIMES").and_then(|n| n.parse().ok());
  times.unwrap_or(40)
}

/// A type with members that is only described: nobody has a row of it.
macro_rules! described {
  ($T:ident: $guarding:ty {
    $($n:literal $C:ident $f:ident: $k:ty, $null:ident $(, $with:ident($($arg:tt)*))*;)+
  } [$($r:expr),*] $($more:ident($($of:tt)*))*) => {
    pub(super) struct $T;

    impl $T {
      $(pub(super) const $C: Path<$T, $k, $null> = Path::new($n);)+
    }

    impl Row for $T {
      type Of = Self;

      fn cell(&self, _: u16) -> Cell<'_> {
        Cell::Null
      }

      fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        None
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

pub(super) use described;

// Beside its key it has a set that names one row and is never null, one that may be null, and two of
// a composite, of which one may be null as a whole.
members!(Ticket: Ready {
  0 ID id: i64 => i64, Never;
  1 TENANT tenant: i64 => i64, Never;
  2 SLUG slug: String => String, Never;
  3 SEAT seat: Option<i64> => i64, Maybe;
  4 ABOUT about: IssueKey => Whole<IssueKey>, Never;
  5 SLOT slot: Option<Slot> => Whole<Slot>, Maybe, with_nulls(NullPlace::Last);
} [Ticket::BEFORE]);

keyed!(Ticket, i64, (ID: i64), unique &[
  &[Ticket::SLUG.steps(), Ticket::TENANT.steps()],
  &[Ticket::SEAT.steps()],
  &[Ticket::ABOUT.steps()],
  &[Ticket::SLOT.steps()],
]);

impl Ticket {
  const BEFORE: Link<Ticket, Ticket, One> =
    Link::reference(0, "before", &[pair(Ticket::SEAT, Ticket::KEY.0)]);
}

members!(Slot: Anywhere {
  0 AT at: Option<i64> => i64, Maybe, with_nulls(NullPlace::First);
  1 N n: i64 => i64, Never;
} [Slot::LABEL]);

impl Slot {
  pub(super) const LABEL: Link<Slot, Label, One> =
    Link::reference(0, "label", &[pair(Slot::AT, Label::ID)]);
}

impl Composite for Slot {
  type Ops = ops::Equal;
}

/// Every setting of where nulls go.
pub(super) const SETTINGS: [NullOrder; 5] = [
  NullOrder::Smallest,
  NullOrder::Largest,
  NullOrder::First,
  NullOrder::Last,
  NullOrder::Explicit,
];

/// The order that these keys ask for, and the relations that it passes.
pub(super) fn resolve<E: Entity>(
  asked: impl IntoIterator<Item = SortKey<E>>,
  nulls: NullOrder,
) -> Result<(Order, Vec<Reach>), Rejection> {
  let (of, mut links) = (Meta::of::<E>(), vec![]);
  let asked = asked.into_iter().map(|key| key.raw());
  let order = Order::resolve(of, asked, nulls, &mut links)?;
  Ok((order, links))
}

/// Rows of several types, no two of one key or of a set that names one row.
#[derive(Default)]
pub(super) struct Rows(Vec<(&'static Meta, Box<dyn Row>)>);

/// What stands there in words, or nothing for a null.
fn words(of: Option<&'static Meta>, cell: Cell<'_>, out: &mut Vec<Option<String>>) {
  match (cell, of) {
    (Cell::Value(ValueRef::Number(v)), _) => out.push(Some(format!("{:?}", v.integer()))),
    (Cell::Value(ValueRef::Text(v)), _) => out.push(Some(format!("{v:?}"))),
    (Cell::Row(row), Some(of)) => {
      for (at, m) in (0..).zip(of.members()) {
        words(m.inside(), row.cell(at), out)
      }
    }
    _ => out.push(None),
  }
}

impl Rows {
  fn new(dice: &mut Dice, n: usize) -> Self {
    let mut rows = Self::default();
    rows.add::<Issue>(dice, 2 * n);
    rows.add::<Project>(dice, n);
    rows.add::<User>(dice, n);
    rows.add::<Desk>(dice, n);
    rows.add::<Note>(dice, n);
    rows.add::<Word>(dice, n);
    rows.add::<Ticket>(dice, n);
    rows.add::<Label>(dice, n);
    rows
  }

  fn add<E: Entity + Held>(&mut self, dice: &mut Dice, rows: usize) {
    let (of, mut seen) = (Meta::of::<E>(), BTreeSet::new());
    for row in dice.of::<E>(rows) {
      let sets = core::iter::once(of.key()).chain(of.unique().iter().copied());
      let names = sets.enumerate().filter_map(|(set, parts)| {
        let mut all = vec![];
        for at in parts {
          let inside = member(of, *at).unwrap().inside();
          words(inside, Cell::Row(&row).at(*at), &mut all)
        }
        let all: Option<Vec<_>> = all.into_iter().collect();
        all.map(|all| (set, all))
      });
      let names: Vec<_> = names.collect();
      if names.iter().all(|name| !seen.contains(name)) {
        seen.extend(names);
        self.0.push((of, Box::new(row)))
      }
    }
  }

  pub(super) fn of(&self, of: &'static Meta) -> impl Iterator<Item = &dyn Row> {
    let all = self.0.iter().filter(move |(one, _)| *one == of);
    all.map(|(_, row)| &**row)
  }

  /// The one row behind a relation.
  fn there(&self, of: &'static Meta, relation: u16, here: Cell<'_>) -> Option<&dyn Row> {
    let raw = &of.relations()[usize::from(relation)];
    let meets = |holder: Cell<'_>, target: Cell<'_>| {
      raw.pairs().iter().all(|p| {
        let mine = holder.at(raw.way().then(p.mine()));
        match (mine, target.at(p.its())) {
          (Cell::Value(a), Cell::Value(b)) => a == b,
          _ => false,
        }
      })
    };
    let mut met = self.of(raw.far()).filter(|row| match raw.is_back() {
      true => meets(Cell::Row(*row), here),
      false => meets(here, Cell::Row(*row)),
    });
    let first = met.next();
    assert!(met.next().is_none());
    first
  }

  /// What stands at the end of a way.
  pub(super) fn at<'a>(
    &'a self,
    of: &'static Meta,
    row: &'a dyn Row,
    way: Steps,
  ) -> Option<ValueRef<'a>> {
    let (mut of, mut here) = (Some(of), Cell::Row(row));
    for hop in way.iter() {
      let has = of.unwrap();
      (of, here) = match hop {
        Hop::Member(n) => {
          let inside = has.members()[usize::from(n)].inside();
          (inside, here.at(Steps::one(hop)))
        }
        Hop::Relation(n) => {
          let far = has.relations()[usize::from(n)].far();
          let row = self.there(has, n, here);
          (Some(far), row.map_or(Cell::Null, Cell::Row))
        }
      }
    }
    match here {
      Cell::Value(v) => Some(v),
      Cell::Null => None,
      _ => panic!("no key has this"),
    }
  }
}

/// A way to one value with an order, and the last word on it that says where nulls go.
type Way = (Steps, Option<NullPlace>);

/// Every one of up to so many steps.
fn ways(of: &'static Meta, (before, said): Way, more: usize, out: &mut Vec<Way>) {
  if more == 0 {
    return;
  }
  for (n, m) in (0..).zip(of.members()) {
    let way = (before.and(Hop::Member(n)).unwrap(), m.nulls().or(said));
    match (m.list(), m.inside()) {
      (ListKind::No, Some(inside)) => ways(inside, way, more - 1, out),
      (ListKind::No, None) if m.ops().ord() => out.push(way),
      _ => {}
    }
  }
  for (n, link) in (0..).zip(of.relations()) {
    if link.is_one() {
      let way = (before.and(Hop::Relation(n)).unwrap(), None);
      ways(link.far(), way, more - 1, out)
    }
  }
}

/// The values of a row, one for each key of an order.
pub(super) type Values<'a> = Vec<Option<ValueRef<'a>>>;

/// An order that somebody might ask for: its keys, each with whether its nulls come first, and what
/// became of them.
pub(super) struct Case {
  pub(super) of: &'static Meta,
  setting: NullOrder,
  pub(super) asked: Vec<(RawSortKey, bool)>,
  pub(super) order: Order,
  pub(super) links: Vec<Reach>,
}

impl fmt::Debug for Case {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let asked = self.asked.iter().map(|(key, first)| {
      let way = FieldPath::new(self.of, key.at());
      (way, key.is_descending(), key.nulls(), *first)
    });
    let asked: Vec<_> = asked.collect();
    write!(f, "{:?} {asked:?} -> {:?}", self.setting, self.order.keys())
  }
}

impl Case {
  fn new(of: &'static Meta, setting: NullOrder, dice: &mut Dice) -> Self {
    let mut all = vec![];
    ways(of, (Steps::NONE, None), 4, &mut all);
    // out of a few, so that one comes twice
    let few = [(); 4].map(|()| all[dice.roll(all.len() as u64) as usize]);
    let keys = (0..dice.roll(6)).map(|_| {
      let (at, said) = few[dice.roll(4) as usize];
      let (key, up) = (Path::<Issue, i64>::over(at), dice.roll(2) == 0);
      let key = if up { key.asc() } else { key.desc() };
      let lost = setting == NullOrder::Explicit && said.is_none();
      let key = match dice.roll(4) {
        0 => key.nulls_first(),
        1 => key.nulls_last(),
        _ if lost => key.nulls_last(),
        _ => key,
      };
      let first = match (key.raw().nulls().or(said), setting) {
        (Some(place), _) => place == NullPlace::First,
        (None, NullOrder::Smallest) => up,
        (None, NullOrder::Largest) => !up,
        (None, setting) => setting == NullOrder::First,
      };
      (key.raw(), first)
    });
    let (asked, mut links): (Vec<_>, _) = (keys.collect(), vec![]);
    let keys = asked.iter().map(|(key, _)| *key);
    let order = Order::resolve(of, keys, setting, &mut links).unwrap();
    Self {
      of,
      setting,
      asked,
      order,
      links,
    }
  }

  /// Each row by its value for every key of the order.
  pub(super) fn rows<'a>(&self, rows: &'a Rows) -> Vec<Values<'a>> {
    let keys = self.order.keys().iter();
    let ways: Vec<_> = keys.map(|key| key.member().way(&self.links)).collect();
    let values = |row| ways.iter().map(|way| rows.at(self.of, row, *way)).collect();
    rows.of(self.of).map(values).collect()
  }

  pub(super) fn compare(&self, a: &Values<'_>, b: &Values<'_>) -> Ordering {
    let [a, b] = [a, b].map(|row| row.iter().copied());
    self.order.compare(a, b)
  }
}

/// Orders of every entity under every setting, each over rows of its own.
pub(super) fn cases(seed: u64, mut f: impl FnMut(&Rows, &Case, &mut Dice)) {
  let of = [
    Meta::of::<Issue>(),
    Meta::of::<Project>(),
    Meta::of::<User>(),
    Meta::of::<Desk>(),
    Meta::of::<Note>(),
    Meta::of::<Word>(),
    Meta::of::<Ticket>(),
  ];
  let mut dice = Dice(seed);
  for round in 0..times() {
    let rows = Rows::new(&mut dice, 5 + round % 5);
    for (of, setting) in of
      .iter()
      .flat_map(|of| SETTINGS.map(|setting| (*of, setting)))
    {
      let case = Case::new(of, setting, &mut dice);
      f(&rows, &case, &mut dice)
    }
  }
}

/// That place, kept.
pub(super) fn place(values: &[Option<ValueRef<'_>>]) -> Position {
  let keep = |v: &Option<ValueRef<'_>>| v.map(|v| Operand::keep(v, &Global).unwrap());
  Position {
    values: values.iter().map(keep).collect(),
  }
}

/// A place that no row need have: any value of each key's kind, whatever its type can hold.
pub(super) fn anywhere(order: &Order, dice: &mut Dice) -> Position {
  let any = |key: &OrderKey| {
    if key.member().is_nullable() && dice.roll(4) == 0 {
      return None;
    }
    let text;
    let v = match key.meta().kind().unwrap() {
      KindName::Number => match dice.roll(4) {
        0 => n(i128::MIN, 0),
        1 => n(i128::from(dice.roll(4)) * 10, 1),
        _ => n(i128::from(dice.roll(60)) - 10, 1),
      },
      KindName::Float => ValueRef::Float([f64::NAN, -0.0, 0.25, 1.0][dice.roll(4) as usize]),
      KindName::Text => {
        text = String::some(dice) + if dice.roll(2) == 0 { "" } else { "a" };
        ValueRef::Text(&text)
      }
      kind => panic!("{kind:?}"),
    };
    Some(Operand::keep(v, &Global).unwrap())
  };
  Position {
    values: order.keys().iter().map(any).collect(),
  }
}

/// What a seek says of a row's values, by a slow reader.
pub(super) fn holds(tree: &Tree, at: usize, row: &[Option<ValueRef<'_>>]) -> bool {
  let node = &tree.nodes()[at];
  let (mut inside, mut next) = (vec![], at + 1);
  while next < at + 1 + node.len() as usize {
    inside.push(holds(tree, next, row));
    next += 1 + tree.nodes()[next].len() as usize
  }
  let test = match node {
    Node::Never => return false,
    Node::And(_) => return inside.iter().all(|one| *one),
    Node::Or(_) => return inside.iter().any(|one| *one),
    Node::Test(test) => test,
    _ => panic!(),
  };
  let Subject::Key(key) = test.subject() else {
    panic!()
  };
  let Some(v) = row[usize::from(key)] else {
    return test.op() == Op::Null && !test.is_negated();
  };
  match (test.op(), tree.ends(test)) {
    (Op::Null, _) => test.is_negated(),
    (Op::In, _) => tree.operands(test).any(|one| one == v),
    (Op::Range, (low, high)) => {
      let above = match low {
        Bound::Included(end) => v >= end,
        Bound::Excluded(end) => v > end,
        Bound::Unbounded => true,
      };
      let below = match high {
        Bound::Included(end) => v <= end,
        Bound::Excluded(end) => v < end,
        Bound::Unbounded => true,
      };
      above && below
    }
    _ => panic!(),
  }
}
