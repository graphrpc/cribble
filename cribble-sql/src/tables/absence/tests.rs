use super::*;
use crate::{Fault, Name, Sqlite, Table, Tables, tables::Role};
use std::vec::Vec;

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Desk {
  #[cribble(key)]
  id: i64,
  outer: Option<Outer>,
}

/// One of each that can tell its null, or cannot. The derived ones never do.
#[derive(cribble::Composite)]
struct Outer {
  #[cribble(derived(firm))]
  first: i64,
  loose: Option<i64>,
  firm: i64,
  inner: Option<Inner>,
  plain: Plain,
  some: Option<Vec<i64>>,
  all: Vec<i64>,
  #[cribble(derived(firm))]
  twin: Twin,
  #[cribble(derived(all))]
  copies: Vec<i64>,
}

#[derive(cribble::Composite)]
struct Inner {
  loose: Option<i64>,
  firm: i64,
  #[cribble(derived(firm))]
  last: i64,
}

#[derive(cribble::Composite)]
struct Plain {
  loose: Option<i64>,
  firm: i64,
}

#[derive(cribble::Composite)]
struct Twin {
  firm: i64,
}

/// The derived member that a way goes through, or ends at.
fn derived(at: Steps) -> Option<Steps> {
  let outer = Desk::OUTER;
  let all = [
    outer.then(Outer::FIRST).steps(),
    outer.then(Outer::TWIN).steps(),
    outer.then(Outer::COPIES).steps(),
    outer.then(Outer::INNER).then(Inner::LAST).steps(),
  ];
  all.into_iter().find(|way| at.starts_with(way))
}

type Say = fn(Table<Desk>) -> Table<Desk>;

const LACKS: [Say; 9] = [
  |desk| desk.lacks(Desk::OUTER.then(Outer::LOOSE)),
  |desk| desk.lacks(Desk::OUTER.then(Outer::FIRM)),
  |desk| desk.lacks(Desk::OUTER.then(Outer::INNER)),
  |desk| desk.lacks(Desk::OUTER.then(Outer::INNER).then(Inner::FIRM)),
  |desk| desk.lacks(Desk::OUTER.then(Outer::PLAIN)),
  |desk| desk.lacks(Desk::OUTER.then(Outer::PLAIN).then(Plain::FIRM)),
  |desk| desk.lacks(Desk::OUTER.then(Outer::SOME)),
  |desk| desk.lacks(Desk::OUTER.then(Outer::ALL)),
  |desk| {
    desk
      .lacks(Desk::OUTER.then(Outer::FIRST))
      .lacks(Desk::OUTER.then(Outer::TWIN))
      .lacks(Desk::OUTER.then(Outer::COPIES))
  },
];

/// What can be said of the null of each that has no cell of its own: nothing, and two words.
const WORDS: [[Say; 3]; 3] = [
  [
    |desk| desk,
    |desk| desk.presence(Desk::OUTER, "has_outer"),
    |desk| desk.null_when_empty(Desk::OUTER),
  ],
  [
    |desk| desk,
    |desk| desk.presence(Desk::OUTER.then(Outer::INNER), "has_inner"),
    |desk| desk.null_when_empty(Desk::OUTER.then(Outer::INNER)),
  ],
  [
    |desk| desk,
    |desk| desk.presence(Desk::OUTER.then(Outer::SOME), "has_some"),
    |desk| desk.null_when_empty(Desk::OUTER.then(Outer::SOME)),
  ],
];

/// A desk, by which of its members that can be null are there, and which of its collections have an
/// element.
struct Value {
  absent: Vec<Steps>,
  filled: Vec<Steps>,
}

impl Value {
  /// Six bits for the first, and two for the second. `None`: one is said to be there, and what is
  /// around it is not.
  fn of(bits: u32) -> Option<Self> {
    let outer = Desk::OUTER;
    let (some, all) = (
      outer.then(Outer::SOME).steps(),
      outer.then(Outer::ALL).steps(),
    );
    let ways = [
      outer.steps(),
      outer.then(Outer::LOOSE).steps(),
      outer.then(Outer::INNER).steps(),
      outer.then(Outer::INNER).then(Inner::LOOSE).steps(),
      outer.then(Outer::PLAIN).then(Plain::LOOSE).steps(),
      some,
      some,
      all,
    ];
    let said = ways.iter().enumerate();
    let said = Vec::from_iter(said.map(|(i, way)| (*way, bits >> i & 1 == 1)));
    let those = |said: &[(Steps, bool)], wanted: bool| {
      let those = said.iter().filter(|(_, is)| *is == wanted);
      Vec::from_iter(those.map(|(way, _)| *way))
    };
    let value = Self {
      absent: those(&said[..6], false),
      filled: those(&said[6..], true),
    };
    let mut there = those(&said, true).into_iter();
    there.all(|way| !value.is_null(way)).then_some(value)
  }

  fn is_null(&self, at: Steps) -> bool {
    begins(at).any(|way| self.absent.contains(&way))
  }

  /// What lies in a column of its row. That a composite or a collection is there is a 1, and that it
  /// is not a 0, or a null where what is around it is not there either. What the database derives
  /// says the worst that it can: it has a value just where there is none.
  fn cell(&self, column: &Column) -> Option<i64> {
    let at = column.at();
    if let Some(way) = derived(at) {
      return self.is_null(way).then_some(9);
    }
    let is_around = |way: &Steps| at.starts_with(way) && *way != at;
    match column.role() {
      Role::Presence if self.absent.iter().any(is_around) => None,
      Role::Presence => Some(i64::from(!self.is_null(at))),
      _ => (!self.is_null(at)).then_some(7),
    }
  }

  fn has_rows(&self, list: Steps) -> bool {
    self.filled.contains(&list) || derived(list).is_some_and(|way| self.is_null(way))
  }
}

/// Every mapping of such a desk, each word said or not. Whichever can be built tells the null of each
/// member from a row, for every value that it can keep.
#[test]
fn whatever_is_built_tells_every_null() {
  let outer = Desk::OUTER;
  let (inner, plain) = (outer.then(Outer::INNER), outer.then(Outer::PLAIN));
  let some = outer.then(Outer::SOME).steps();
  let ways = [
    Desk::ID.steps(),
    outer.steps(),
    outer.then(Outer::FIRST).steps(),
    outer.then(Outer::LOOSE).steps(),
    outer.then(Outer::FIRM).steps(),
    inner.steps(),
    inner.then(Inner::LOOSE).steps(),
    inner.then(Inner::FIRM).steps(),
    inner.then(Inner::LAST).steps(),
    plain.steps(),
    plain.then(Plain::LOOSE).steps(),
    plain.then(Plain::FIRM).steps(),
    some,
    outer.then(Outer::ALL).steps(),
    outer.then(Outer::TWIN).steps(),
    outer.then(Outer::TWIN).then(Twin::FIRM).steps(),
    outer.then(Outer::COPIES).steps(),
  ];
  let values = Vec::from_iter((0..1 << 8).filter_map(Value::of));
  let (mut built, mut seen) = (0, [0; 7]);
  // under Miri, where each takes its time, it is a few of them
  let step = if cfg!(miri) { 997 } else { 1 };
  for code in (0..27_usize << LACKS.len()).step_by(step) {
    let words = code >> LACKS.len();
    let words = [words % 3, words / 3 % 3, words / 9];
    let mut desk = Table::new(Name::new("desk"));
    for (i, lack) in LACKS.iter().enumerate() {
      if code >> i & 1 == 1 {
        desk = lack(desk)
      }
    }
    for (said, word) in WORDS.iter().zip(words) {
      desk = said[word](desk)
    }
    let Ok(tables) = Tables::builder(Sqlite).with(desk).build() else {
      continue;
    };
    built += 1;
    let set = tables.set();
    let of = &set.tables()[0];
    let (columns, lists) = (set.columns(of.columns()), set.lists(of.lists()));
    // nothing of what is in it has a value, but for what is derived
    let is_in = |at: Steps, way: Steps| at.starts_with(&way) && derived(at).is_none();
    let is_empty = |value: &Value, way: Steps| {
      let mut inside = columns.iter().filter(|column| is_in(column.at(), way));
      let mut rows = lists.iter().filter(|list| is_in(list.at(), way));
      inside.all(|column| value.cell(column).is_none())
        && !rows.any(|list| value.has_rows(list.at()))
    };
    // one that is null when it is empty, and is there with nothing in it, comes back as a null
    let silent = [outer.steps(), inner.steps(), some].into_iter().zip(words);
    let silent = Vec::from_iter(silent.filter_map(|(way, word)| (word == 2).then_some(way)));
    let is_kept = |value: &&Value| {
      let mut silent = silent.iter();
      silent.all(|way| value.is_null(*way) || !is_empty(value, *way))
    };
    let values = Vec::from_iter(values.iter().filter(is_kept));
    for at in ways {
      let has = columns.iter().any(|column| column.at().starts_with(&at))
        || lists.iter().any(|list| list.at().starts_with(&at));
      let told = set.absence(of, at);
      assert_eq!(told.is_some(), has, "{code} {at:?}");
      let Some(told) = told else {
        seen[0] += 1;
        continue;
      };
      for value in &values {
        let is_null = match told {
          Absence::Never => false,
          Absence::Presence(column) => value.cell(column) != Some(1),
          Absence::Within(column) => value.cell(column).is_none(),
          Absence::All(columns) => columns.iter().all(|column| value.cell(column).is_none()),
          Absence::Rows => {
            let around = begins(at).filter(|way| silent.contains(way)).last();
            let around = around.unwrap();
            assert!(lists.iter().any(|list| is_in(list.at(), around)), "{code}");
            is_empty(value, around)
          }
        };
        assert_eq!(is_null, value.is_null(at), "{code} {at:?} {told:?}")
      }
      let kind = match told {
        Absence::Never => 1,
        Absence::Presence(_) => 2,
        Absence::Within(column) if column.role().is_presence() => 3,
        Absence::Within(_) => 4,
        Absence::All(_) => 5,
        Absence::Rows => 6,
      };
      seen[kind] += 1
    }
  }
  if step == 1 {
    // what is in the outer one tells its null in 60 ways, and in 12 it needs one of the two words;
    // each goes with `loose` and `all`, and without. In one of them nothing is in it, and only
    // `presence` tells. With the derived members it is the same
    assert_eq!(built, 2 * (4 * (60 + 2 * 12) - 1));
    assert!(seen.iter().all(|n| *n > 100), "{seen:?}")
  }
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Sale {
  #[cribble(key)]
  id: i64,
  parcel: Option<Parcel>,
  price: Option<Price>,
}

/// What it derives stands before what tells its null.
#[derive(cribble::Composite)]
struct Parcel {
  #[cribble(derived(size))]
  large: bool,
  size: i64,
}

/// What it derives is all that is never null.
#[derive(cribble::Composite)]
struct Price {
  amount: Option<i64>,
  quantity: Option<i64>,
  #[cribble(derived(amount, quantity))]
  total: i64,
}

/// The columns by which a null is told are never those of a derived member, and a set that has no
/// others is not built without a word.
#[test]
fn what_is_derived_tells_nothing() {
  let (parcel, price) = (Sale::PARCEL, Sale::PRICE);
  let sales = || Table::new(Name::<Sale>::new("sale"));
  let build = |sales| Tables::builder(Sqlite).with(sales).build();

  let tables = build(sales().null_when_empty(price)).unwrap();
  let set = tables.set();
  let told_by = |at| {
    let columns = match set.absence(&set.tables()[0], at) {
      Some(Absence::Within(column)) => Vec::from([column]),
      Some(Absence::All(columns)) => Vec::from_iter(columns.iter()),
      told => panic!("{told:?}"),
    };
    Vec::from_iter(columns.iter().map(|column| set.name(column.name())))
  };
  for at in [parcel.steps(), parcel.then(Parcel::LARGE).steps()] {
    assert_eq!(told_by(at), ["parcel_size"])
  }
  for at in [price.steps(), price.then(Price::TOTAL).steps()] {
    assert_eq!(told_by(at), ["price_amount", "price_quantity"])
  }

  let alone = || {
    let sales = sales().lacks(price.then(Price::AMOUNT));
    sales.lacks(price.then(Price::QUANTITY))
  };
  for silent in [sales(), alone(), alone().null_when_empty(price)] {
    let faults = Vec::from_iter(build(silent).unwrap_err().iter());
    let [Fault::NoPresence(place)] = faults[..] else {
      panic!("{faults:?}")
    };
    assert_eq!(place.member().unwrap().at(), price.steps())
  }
  assert!(build(alone().presence(price, "has_price")).is_ok())
}
