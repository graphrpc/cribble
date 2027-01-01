//! What holds whatever a service says, looked at over many sets. Their types are written by hand where
//! no derive would write them so.
use super::*;
use crate::Fault;
use core::marker::PhantomData;
use cribble::{
  Cell, Entity, EnumMeta, Holds, Kind, Length, Link, List, Many, Members, NullPlace, One, Parts,
  Row, Scalar, Steps, Whole,
  enums::EnumValue,
  guard::Ready,
  input::{Direction, Nulls, Presence},
  kind, ops, pair,
  path::{Maybe, Stored},
};
use std::boxed::Box;

/// A codec by hand. The numbers say what it says of its numbers, of its length and of its names, and
/// that need not go together.
struct Odd<K, const HOLDS: usize, const LENGTH: usize, const NAMES: usize>(PhantomData<K>);

const HOLDS: [Holds; 5] = [
  Holds::UNSTATED,
  Holds::unsigned(32),
  Holds::signed(128),
  Holds::decimal(9, 2),
  Holds::flags(7),
];

const LENGTHS: [Length; 4] = [
  Length::UNSTATED,
  Length::at_most(4),
  Length::exactly(4),
  Length::at_most(9),
];

const RED: EnumValue = EnumValue::new("red").with_number(1);
const BLUE: EnumValue = EnumValue::new("dark_blue").with_number(2);
const PINK: EnumValue = EnumValue::new("pink").with_number(3);
const NAVY: EnumValue = EnumValue::new("navy")
  .with_was(&["dark_blue"])
  .with_number(2);

const BY_NAME: EnumMeta = EnumMeta::by_name("Colour", &[RED, BLUE]);
const BY_NUMBER: EnumMeta = EnumMeta::by_number("Colour", &[RED, BLUE]);
const ANY_NAME: EnumMeta = BY_NAME.with_unknown::<String>();
const ANY_NUMBER: EnumMeta = BY_NUMBER.with_unknown::<u32>();
const NUMBERED_ELSE: EnumMeta = BY_NAME.with_unknown::<u32>();
const TURNED: EnumMeta = EnumMeta::by_name("Paint", &[BLUE, RED]);
const RENAMED: EnumMeta = EnumMeta::by_number("Paint", &[NAVY, RED]);
const MORE_NAMES: EnumMeta = EnumMeta::by_name("Colour", &[RED, BLUE, PINK]);
const MORE_NUMBERS: EnumMeta = EnumMeta::by_number("Colour", &[RED, BLUE, PINK]);

const NAMES: [Option<&EnumMeta>; 10] = [
  None,
  Some(&BY_NAME),
  Some(&BY_NUMBER),
  Some(&ANY_NAME),
  Some(&ANY_NUMBER),
  Some(&NUMBERED_ELSE),
  Some(&TURNED),
  Some(&RENAMED),
  Some(&MORE_NAMES),
  Some(&MORE_NUMBERS),
];

impl<K: Kind, const H: usize, const L: usize, const N: usize> Scalar for Odd<K, H, L, N> {
  type Value = ();
  type Kind = K;
  type Ops = ops::Ordered;

  const HOLDS: Holds = HOLDS[H];
  const LENGTH: Length = LENGTHS[L];
  const ENUM: Option<&'static EnumMeta> = NAMES[N];

  fn lower(_: &()) -> K::Ref<'_> {
    unreachable!()
  }
}

/// An entity of a key and one more member. It never has a row.
macro_rules! of_a_codec {
  ($Type:ident, $MEMBER:ident $name:literal: $shape:ty) => {
    struct $Type<C>(PhantomData<C>);

    impl<C: Scalar<Value = ()> + 'static> $Type<C> {
      const ID: Path<Self, i64> = Path::new(0);
      const $MEMBER: Path<Self, $shape> = Path::new(1);
    }

    impl<C: Scalar<Value = ()> + 'static> Row for $Type<C> {
      type Of = Self;

      fn cell(&self, _: u16) -> Cell<'_> {
        unreachable!()
      }

      fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        unreachable!()
      }
    }

    impl<C: Scalar<Value = ()> + 'static> Members for $Type<C> {
      type Guarding = Ready;

      const PARTS: Parts = Parts::new(
        stringify!($Type),
        &[Self::ID.named("id"), Self::$MEMBER.named($name)],
        &[],
      );
    }

    impl<C: Scalar<Value = ()> + 'static> Entity for $Type<C> {
      type Key = i64;
      type KeyPaths = (Path<Self, i64>,);

      const KEY: Self::KeyPaths = (Self::ID,);
    }
  };
}

of_a_codec!(Slip, X "x": C);
of_a_codec!(Pad, SLIPS "slips": List<C>);

/// What a mapping says of a value: its form, and whether it is checked.
type Said = (Option<Storage>, bool);

/// A codec, as what it adds to a set: the table `slip`, whose rows have a value of it, and a table of
/// that name for elements that are one.
struct Codec {
  row: fn(Builder<Sqlite>, Said) -> Builder<Sqlite>,
  element: fn(Builder<Sqlite>, Said, &'static str) -> Builder<Sqlite>,
}

impl Codec {
  fn of<C: Scalar<Value = ()> + 'static>() -> Self {
    Self {
      row: |set, (form, is_checked)| {
        let mut slips = Table::new(Name::new("slip"));
        if let Some(form) = form {
          slips = slips.stored(Slip::<C>::X, form)
        }
        if is_checked {
          slips = slips.values_checked(Slip::<C>::X)
        }
        set.with(slips)
      },
      element: |set, (form, is_checked), name| {
        let slip = Pad::<C>::SLIPS.item();
        let slips = Elements::new().table(name).parent(["pad"]);
        let mut slips = slips.position("place").column(slip, "x");
        if let Some(form) = form {
          slips = slips.stored(slip, form)
        }
        if is_checked {
          slips = slips.values_checked(slip)
        }
        set.with(Table::new(Name::new("pad")).elements(Pad::<C>::SLIPS, slips))
      },
    }
  }
}

/// Each kind with some of what a codec of it can say.
macro_rules! codecs {
  ($all:ident; $($kind:ident $holds:tt $lengths:tt $names:tt;)*) => {
    $(codecs!(@holds $all $kind $holds $lengths $names);)*
  };
  (@holds $all:ident $kind:ident [$($holds:literal)*] $lengths:tt $names:tt) => {
    $(codecs!(@length $all $kind $holds $lengths $names);)*
  };
  (@length $all:ident $kind:ident $holds:literal [$($length:literal)*] $names:tt) => {
    $(codecs!(@names $all $kind $holds $length $names);)*
  };
  (@names $all:ident $kind:ident $holds:literal $length:literal [$($names:literal)*]) => {
    $($all.push(Codec::of::<Odd<kind::$kind, $holds, $length, $names>>());)*
  };
}

fn codecs() -> Vec<Codec> {
  let mut all = Vec::new();
  codecs! {
    all;
    Number [0 1 2 3 4] [0 1] [0 1 2 3 4 5 6 7 8 9];
    Text [0 1] [0 1 2 3] [0 1 2 3 4 5 6 7 8 9];
    Bytes [0 1] [0 1 2 3] [0 1 2];
    Bool [0 1 4] [0 1] [0 1 2];
    Float [0 1 4] [0 1] [0 1 2];
    Time [0 1 4] [0 1] [0 1 2];
  }
  all
}

const FORMS: [Option<Storage>; 17] = [
  None,
  Some(Storage::I64),
  Some(Storage::unsigned(64)),
  Some(Storage::signed(65)),
  Some(Storage::unsigned(256)),
  Some(Storage::decimal(9, 2)),
  Some(Storage::decimal(20, 2)),
  Some(Storage::decimal_i128(2)),
  Some(Storage::coefficient(2)),
  Some(Storage::TextNumber),
  Some(Storage::Text),
  Some(Storage::BLOB),
  Some(Storage::blob(4)),
  Some(Storage::Bool),
  Some(Storage::F64),
  Some(Storage::UnixMs),
  Some(Storage::UnixS),
];

fn empty() -> Builder<Sqlite> {
  Tables::builder(Sqlite).with_instants(Storage::UnixMs)
}

/// Whatever a codec says of its values, either a set refuses it or its schema is one.
#[test]
fn a_codec_by_hand() {
  let (codecs, mut built) = (codecs(), 0);
  for codec in &codecs[..if cfg!(miri) { 2 } else { codecs.len() }] {
    for said in FORMS.map(|form| [(form, false), (form, true)]).concat() {
      let text = text((codec.row)(empty(), said), NullOrder::Smallest);
      if text.starts_with(line::VERSION) {
        stands(&text);
        built += 1
      }
    }
  }
  assert!(cfg!(miri) || built > 300, "{built}");
}

/// What a text says of the values in column `x`: the words behind its storage, and each value of an
/// enum as it is stored there.
fn of_values(text: &str) -> (String, BTreeSet<String>) {
  let mut lines = text
    .lines()
    .skip_while(|line| !line.starts_with("  column x "));
  let form = lines.next().and_then(|line| line.split_once(" storage "));
  let (_, form) = form.unwrap_or_else(|| panic!("no x in {text}"));
  let form = form.split(" not-null").next().unwrap_or_default();
  let form = form.split(" null").next().unwrap_or_default();
  let values = lines.map_while(|line| line.strip_prefix("    value "));
  let stored = |value: &str| {
    let mut words = value.split(' ');
    let name = words.next().unwrap_or_default();
    let number = words.next().filter(|word| *word != "was");
    String::from(number.unwrap_or(name))
  };
  (form.into(), values.map(stored).collect())
}

/// Whether a row and an element can share a column, if both are such a thing by themselves. Where its
/// values are checked, that has to be all that each of them alone would have checked.
fn is_one_column(two: [&Codec; 2], form: Option<Storage>, checks: [bool; 2]) -> Option<bool> {
  let row = |set| (two[0].row)(set, (form, checks[0]));
  let element = |set, name| (two[1].element)(set, (form, checks[1]), name);
  let alone = [row(empty()), element(empty(), "loose")];
  let alone = alone.map(|set| text(set, NullOrder::Smallest));
  let both = text(element(row(empty()), "slip"), NullOrder::Smallest);
  let is_one = both.starts_with(line::VERSION);
  if !alone.iter().all(|text| text.starts_with(line::VERSION)) {
    assert!(!is_one, "{alone:?}: {both}");
    return None;
  }
  let [mine, its] = [&alone[0], &alone[1]].map(|text| of_values(text));
  let lies = |said: &(String, _)| said.0.split(' ').next().map(String::from);
  let is_right = lies(&mine) == lies(&its) && checks[0] == checks[1] && (!checks[0] || mine == its);
  assert_eq!(is_one, is_right, "{mine:?}, {its:?}, {checks:?}: {both}");
  if is_one {
    stands(&both)
  }
  Some(is_one)
}

/// A column that a row and an element share is one if both say the same of it.
#[test]
fn one_check_for_two() {
  let (codecs, mut found) = (codecs(), [0; 2]);
  let some = if cfg!(miri) { 2 } else { codecs.len() };
  for (n, one) in codecs.iter().enumerate().take(some) {
    // those of one kind stand near one another
    for other in codecs[n..].iter().take(some.min(21)) {
      for form in [0, 1, 9, 10, 11].map(|n| FORMS[n]) {
        for checks in [[false; 2], [true; 2], [true, false]] {
          if let Some(is_one) = is_one_column([one, other], form, checks) {
            found[usize::from(is_one)] += 1
          }
        }
      }
    }
  }
  assert!(cfg!(miri) || found.iter().all(|n| *n > 1_000), "{found:?}");
}

/// The members of a knot, and its key behind them.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Rope {
  n: i64,
  a: Option<i64>,
  #[cribble(nulls = last)]
  b: Option<i64>,
  #[cribble(nulls = first)]
  end: Option<End>,
  inner: Option<Box<Knot>>,
  #[cribble(key)]
  id: i64,
}

/// Does that with a member that lies in so many others.
macro_rules! member {
  ($Type:ident, $at:expr, $path:ident => $do:expr) => {
    match $at {
      (0, 0) => {
        let $path = $Type::N;
        $do
      }
      (0, 1) => {
        let $path = $Type::A;
        $do
      }
      (0, 2) => {
        let $path = $Type::B;
        $do
      }
      (0, _) => {
        let $path = $Type::END.then(End::Z);
        $do
      }
      (depth, which) => {
        let way = (1..depth).fold($Type::INNER, |way, _| way.then(Knot::INNER));
        let $path = match which {
          0 => way.then(Knot::N),
          1 => way.then(Knot::A),
          2 => way.then(Knot::B),
          _ => way.then(Knot::END).then(End::Z),
        };
        $do
      }
    }
  };
}

fn pin<R, N: Stored>(index: Option<Index<R>>, member: Path<R, i64, N>) -> Index<R> {
  match index {
    Some(index) => index.and(member),
    None => Index::on(member),
  }
}

fn key<R, N>(member: Path<R, i64, N>, is_descending: bool, nulls: Option<NullPlace>) -> SortKey<R> {
  let key = if is_descending {
    member.desc()
  } else {
    member.asc()
  };
  match nulls {
    None => key,
    Some(NullPlace::First) => key.nulls_first(),
    Some(_) => key.nulls_last(),
  }
}

const NULLS: [NullOrder; 5] = [
  NullOrder::Smallest,
  NullOrder::Largest,
  NullOrder::First,
  NullOrder::Last,
  NullOrder::Explicit,
];

/// One order is one index, whether the rows have it or the elements of a collection, however deep its
/// members lie, and whatever is said of their nulls.
#[test]
fn an_order_of_rows_and_of_elements() {
  // the first line of the text that says which index, or that one owes a word
  let index = |text: &str| {
    let all = indexes(text);
    assert!(all.len() <= 1, "{all:?}");
    all
      .first()
      .map_or(String::from(text), |line| line.to_string())
  };
  let owed = " has to say whether its nulls come first or last";
  let (mut dice, mut found) = (Dice(13), [0; 2]);
  for _ in 0..if cfg!(miri) { 5 } else { 4_000 } {
    let place = |dice: &mut Dice| {
      let (depth, which) = (dice.roll(3) * dice.roll(4), dice.roll(4));
      (depth.min(if which == 3 { 6 } else { 7 }), which)
    };
    let pins: Vec<_> = (0..1 + dice.roll(3)).map(|_| place(&mut dice)).collect();
    let mut keys = Vec::new();
    for _ in 0..dice.roll(9) {
      let nulls = [None, None, Some(NullPlace::First), Some(NullPlace::Last)][dice.roll(4)];
      keys.push((place(&mut dice), dice.roll(2) == 0, nulls))
    }
    let nulls = NULLS[dice.roll(5)];

    macro_rules! index_of {
      ($Type:ident) => {{
        let pins = pins.iter();
        let pins = pins.fold(None, |index, at| {
          Some(member!($Type, *at, path => pin(index, path)))
        });
        let keys = keys.iter().map(|(at, is_descending, nulls)| {
          member!($Type, *at, path => key(path, *is_descending, *nulls))
        });
        pins.map(|index| index.by(keys.collect::<Vec<_>>())).unwrap()
      }};
    }
    let last = (1..7).fold(Rope::INNER, |way, _| way.then(Knot::INNER));
    let ropes = Table::new(Name::new("rope")).lacks(last.then(Knot::INNER));
    let ropes = ropes.lacks(last.then(Knot::END)).index(index_of!(Rope));
    let ropes = Tables::builder(Sqlite).with(ropes);
    let nets = Table::new(NETS).elements(KNOTS, knots().index(index_of!(Knot)));
    let nets = Tables::builder(Sqlite).with(nets);

    let (rope, net) = (index(&text(ropes, nulls)), index(&text(nets, nulls)));
    let expected = if let Some((way, _)) = rope.split_once(&format!(", and{owed}")) {
      // a way of more than eight steps ends at the collection
      let way = match way.split('.').count() {
        8.. => String::from("an index goes by Net.core.knots"),
        _ => way.replace("Rope.", "Net.core.knots."),
      };
      found[0] += 1;
      format!("{way}, and{owed}")
    } else {
      assert!(rope.starts_with("index ("), "{rope}");
      found[1] += 1;
      let ends = |key: &str| rope.ends_with(key);
      let all = [", id)", ", id desc)", " (id)", " (id desc)"];
      let end = all.into_iter().find(|end| ends(end));
      let end = end.unwrap_or_else(|| panic!("{rope}"));
      let begin = &rope[..rope.len() - end.len()];
      format!("{begin}{}", end.replace("id", "net_id"))
    };
    assert_eq!(net, expected, "{pins:?} by {keys:?}, {nulls:?}")
  }
  assert!(cfg!(miri) || found.iter().all(|n| *n > 200), "{found:?}");
}

/// It leaves the nulls of one member to clients, and so do its bids.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Sale {
  #[cribble(key)]
  id: i64,
  n: i64,
  #[cribble(client_nulls)]
  a: Option<i64>,
  b: Option<i64>,
  bids: Vec<Bid>,
}

#[derive(cribble::Composite)]
struct Bid {
  n: i64,
  #[cribble(client_nulls)]
  a: Option<i64>,
  b: Option<i64>,
}

/// A key that no query may have is told as the set is built, of the rows and of the elements alike:
/// one with a client's null, or with a client's place for nulls that are not left to clients. Of what
/// is built nothing but such a place can be missing, whatever the settings.
#[test]
fn a_key_that_no_query_may_have() {
  let (mut dice, mut found) = (Dice(31), [0; 2]);
  for _ in 0..if cfg!(miri) { 5 } else { 4_000 } {
    let mut keys = Vec::new();
    for _ in 0..1 + dice.roll(4) {
      let way = [
        Presence::Absent,
        Presence::Null,
        Presence::Value(Direction::Asc),
        Presence::Value(Direction::Desc),
      ][dice.roll(4) * dice.roll(2)];
      let nulls = [
        Presence::Absent,
        Presence::Null,
        Presence::Value(Nulls::First),
        Presence::Value(Nulls::Last),
      ][dice.roll(4) * dice.roll(2)];
      keys.push((dice.roll(3), way, nulls))
    }
    macro_rules! index_of {
      ($Type:ident) => {{
        let keys = keys.iter().map(|(member, way, nulls)| {
          let key = match member {
            0 => $Type::N.asc(),
            1 => $Type::A.asc(),
            _ => $Type::B.asc(),
          };
          key.sorted(*way, *nulls)
        });
        Index::on($Type::N).by(keys.collect::<Vec<_>>())
      }};
    }
    let refused: Vec<_> = keys
      .iter()
      .filter(|(member, way, nulls)| {
        way.is_null() || nulls.is_null() || nulls.is_value() && *member != 1
      })
      .map(|(member, ..)| ["n", "a", "b"][*member])
      .collect();
    let sales = || Table::new(Name::<Sale>::new("sale"));
    let bids = Elements::new().index(index_of!(Bid));
    for (table, way) in [
      (sales().index(index_of!(Sale)), "Sale."),
      (sales().elements(Sale::BIDS, bids), "Sale.bids."),
    ] {
      let refused = refused.iter().map(|member| format!("sale: {way}{member}"));
      let refused: Vec<_> = refused.collect();
      match Tables::builder(Sqlite).with(table).build() {
        Err(faults) => {
          let told = faults.iter().map(|fault| match fault {
            Fault::Unsortable(place) => place.to_string(),
            fault => panic!("{fault}"),
          });
          assert_eq!(told.collect::<Vec<_>>(), refused, "{keys:?}");
          found[0] += 1
        }
        Ok(set) => {
          assert!(refused.is_empty(), "{keys:?}");
          for nulls in NULLS {
            let why = set.needs(&Settings::new().with_null_order(nulls)).err();
            assert!(why.is_none_or(|why| why.is_nulls()), "{why:?} of {keys:?}")
          }
          found[1] += 1
        }
      }
    }
  }
  assert!(cfg!(miri) || found.iter().all(|n| *n > 1_000), "{found:?}");
}

#[derive(Clone, cribble::Composite)]
#[cribble(ops = ordered)]
struct Spot {
  x: i64,
  y: i64,
}

/// Where the elements of a host's table come from.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Guest {
  #[cribble(key)]
  id: i64,
  #[cribble(unique)]
  no: Option<i64>,
  ties: Vec<Tie>,
  marks: BTreeSet<Mark>,
  nos: Vec<i64>,
  kinds: BTreeSet<i64>,
}

#[derive(cribble::Composite)]
struct Tie {
  d: u16,
  c: Option<i64>,
  #[cribble(ref(owner = Guest))]
  x: i64,
}

#[derive(Clone, PartialEq, PartialOrd, Eq, Ord, cribble::Composite)]
struct Mark {
  d: u16,
  y: i64,
}

/// Its books and codes lie in a table of their own, or are the rows of `Volume`.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Shelf {
  #[cribble(key)]
  id: i64,
  books: Vec<Book>,
  codes: Vec<i64>,
}

#[derive(Clone, cribble::Composite)]
struct Book {
  #[cribble(ref(next = Shelf))]
  next_id: i64,
  lent: bool,
  colour: Colour,
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Volume {
  #[cribble(key)]
  id: i64,
  shelf: Option<i64>,
  place: Option<i64>,
  next_id: i64,
  lent: bool,
  colour: Colour,
  code: i64,
}

/// What a mapping asks of the table of a collection's elements stands in the schema, or is refused,
/// whatever that table is. An index of a view is a promise, of which nothing stands there.
#[test]
fn no_word_is_dropped() {
  let of = |word: &str, name: &'static str, volumes: Table<Volume>| {
    let mut shelves = Table::new(Name::<Shelf>::new("shelf"));
    let mut books = Elements::new().parent(["shelf"]).position("place");
    let codes = Elements::new().parent(["shelf"]).position("place");
    let mut codes = codes.column(Shelf::CODES.item(), "code");
    let has_codes = word.ends_with("indexed");
    match word {
      "enforced" => shelves = shelves.enforced(Shelf::BOOKS.each(Book::NEXT)),
      "values_checked" => books = books.values_checked(Book::COLOUR),
      "unchecked" => books = books.unchecked(Book::LENT),
      "index" => books = books.index(Index::on(Book::COLOUR)),
      "unindexed" => codes = codes.unindexed(),
      "unindexed next" => shelves = shelves.unindexed(Shelf::BOOKS.each(Book::NEXT)),
      _ => {}
    }
    let shelves = if has_codes {
      let shelves = shelves.lacks(Shelf::BOOKS);
      shelves.elements(Shelf::CODES, codes.table(name))
    } else {
      let shelves = shelves.lacks(Shelf::CODES);
      shelves.elements(Shelf::BOOKS, books.table(name))
    };
    let set = empty().with(shelves).with(volumes);
    text(set, NullOrder::Smallest)
  };
  let volume = Name::<Volume>::new("volume");
  let places: [(_, fn(_) -> _); 3] = [
    ("book", Table::new),
    ("volume", Table::new),
    ("volume", Table::view),
  ];
  let in_a_view = |place: &str, word: &str| {
    format!(
      "shelf: Shelf.{place}: `{word}` is about a table, and this lies in a view: say it of the \
       table beneath"
    )
  };
  let of_view = [
    in_a_view("books.colour", "values_checked"),
    in_a_view("books.lent", "unchecked"),
    in_a_view("codes", "unindexed"),
    in_a_view("books.next", "unindexed"),
  ];
  let foreign = "shelf: Shelf.books.next: a FOREIGN KEY is a reference that this table or one of its \
                 collections holds, to the key or a `unique` of a table in the same part of the \
                 database, with each column once, and neither end is a view: if another table holds \
                 it, say it there";
  // two tables have to say the same of a column's checks
  let expected = [
    ("enforced", ["kept", "kept", foreign]),
    ("values_checked", ["kept", "refused", &of_view[0]]),
    ("unchecked", ["kept", "refused", &of_view[1]]),
    ("unindexed", ["kept", "kept", &of_view[2]]),
    ("unindexed next", ["kept", "kept", &of_view[3]]),
    ("index", ["kept", "kept", "promised"]),
  ];
  for (word, expected) in expected {
    let without = if word == "unindexed" { "indexed" } else { "" };
    let found = places.map(|(name, volumes)| {
      let (with, without) = (
        of(word, name, volumes(volume)),
        of(without, name, volumes(volume)),
      );
      assert!(without.starts_with(line::VERSION), "{without}");
      if with == without {
        return "promised".into();
      }
      if with.starts_with(line::VERSION) {
        return "kept".into();
      }
      with
    });
    for (found, expected) in found.iter().zip(expected) {
      let is_refused = expected == "refused" && found.contains("the two do not say the same");
      assert!(found == expected || is_refused, "{word}: {found}")
    }
  }
}

/// Names of columns.
type Columns = Vec<&'static str>;

/// The columns that two sides compare, each with its other. One pair may stand there twice.
type Pairs = Vec<(&'static str, &'static str)>;

/// A relation that a host has, by the names of columns.
struct Asked {
  pairs: Pairs,
  to: &'static str,
  enforced: bool,
  unindexed: bool,
}

/// Adds the table `host` to a set. It tells the key, in which a column may stand twice, and which
/// relations are there.
type AddHost = fn(Builder<Sqlite>, &mut Dice, &mut Vec<Asked>) -> (Builder<Sqlite>, Columns);

/// Rows of six members. The one number says which of these keys they have, the other which uniques.
macro_rules! host {
  (
    $Host:ident: $value:ty, $first:ty; $mine:ident $names:expr;
    $($a:ident $b:ident $key:expr;)+
  ) => {
    struct $Host<const K: usize, const U: usize>;

    impl<const K: usize, const U: usize> $Host<K, U> {
      const A: Path<Self, i64> = Path::new(0);
      const B: Path<Self, i64> = Path::new(1);
      const C: Path<Self, i64, Maybe> = Path::new(2);
      const D: Path<Self, u32> = Path::new(3);
      const SPOT: Path<Self, Whole<Spot>> = Path::new(4);
      const TAGS: Path<Self, List<i64>> = Path::new(5);
      const X: Path<Self, i64> = Self::SPOT.then(Spot::X);
      const Y: Path<Self, i64> = Self::SPOT.then(Spot::Y);

      const UP: Link<Self, Self, One> = Link::reference(
        0,
        "up",
        &[pair(Self::$mine, Self::KEY.0), pair(Self::B, Self::KEY.1)],
      );
      const GUEST: Link<Self, Guest, One> =
        Link::reference(1, "guest", &[pair(Self::A, Guest::ID)]);
      const JOINS: [Link<Self, Self, Many>; 7] = [
        Link::join(2, "j2", &[pair(Self::C, Self::A)]),
        Link::join(3, "j3", &[pair(Self::A, Self::B), pair(Self::A, Self::B)]),
        Link::join(4, "j4", &[pair(Self::A, Self::X), pair(Self::B, Self::X)]),
        Link::join(5, "j5", &[pair(Self::A, Self::X), pair(Self::A, Self::Y)]),
        Link::join(6, "j6", &[pair(Self::SPOT, Self::SPOT), pair(Self::X, Self::X)]),
        Link::join(7, "j7", &[pair(Self::B, Self::X), pair(Self::A, Self::Y)]),
        Link::join(8, "j8", &[pair(Self::C, Self::C)]),
      ];

      const KEYS: &'static [<Self as Entity>::KeyPaths] = &[$((Self::$a, Self::$b)),+];
      const UNIQUES: [&'static [&'static [Steps]]; 6] = [
        &[],
        &[&[Self::B.steps()]],
        &[&[Self::C.steps()]],
        &[
          &[Self::A.steps(), Self::C.steps()],
          &[Self::C.steps(), Self::A.steps()],
        ],
        &[&[Self::SPOT.steps(), Self::X.steps()]],
        &[&[Self::B.steps(), Self::D.steps()], &[Self::Y.steps()]],
      ];

      fn add(
        set: Builder<Sqlite>,
        dice: &mut Dice,
        all: &mut Vec<Asked>,
      ) -> (Builder<Sqlite>, Columns) {
        let key = [$($key),+][K];
        let mut table = Table::<Self>::new(Name::new("host"));
        table = table.column(Self::X, "x").column(Self::Y, "y");
        let up = $names.into_iter().zip(key).collect();
        table = asked(table, Self::UP, "host", up, dice, all);
        table = asked(table, Self::GUEST, "guest", vec![("a", "id")], dice, all);
        let joins = [
          vec![("c", "a")],
          vec![("a", "b"), ("a", "b")],
          vec![("a", "x"), ("b", "x")],
          vec![("a", "x"), ("a", "y")],
          vec![("x", "x"), ("y", "y"), ("x", "x")],
          vec![("b", "x"), ("a", "y")],
          vec![("c", "c")],
        ];
        for (link, pairs) in Self::JOINS.into_iter().zip(joins) {
          table = asked(table, link, "host", pairs, dice, all)
        }
        (set.with(table), key.into())
      }
    }

    impl<const K: usize, const U: usize> Row for $Host<K, U> {
      type Of = Self;

      fn cell(&self, _: u16) -> Cell<'_> {
        unreachable!()
      }

      fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        unreachable!()
      }
    }

    impl<const K: usize, const U: usize> Members for $Host<K, U> {
      type Guarding = Ready;

      const PARTS: Parts = Parts::new(
        "Host",
        &[
          Self::A.named("a"),
          Self::B.named("b"),
          Self::C.named("c"),
          Self::D.named("d"),
          Self::SPOT.named("spot"),
          Self::TAGS.named("tags"),
        ],
        &[
          Self::UP.raw(),
          Self::GUEST.raw(),
          Self::JOINS[0].raw(),
          Self::JOINS[1].raw(),
          Self::JOINS[2].raw(),
          Self::JOINS[3].raw(),
          Self::JOINS[4].raw(),
          Self::JOINS[5].raw(),
          Self::JOINS[6].raw(),
        ],
      );
    }

    impl<const K: usize, const U: usize> Entity for $Host<K, U> {
      type Key = ($value, i64);
      type KeyPaths = (Path<Self, $first>, Path<Self, i64>);

      const KEY: Self::KeyPaths = Self::KEYS[K];
      const UNIQUE: &'static [&'static [Steps]] = Self::UNIQUES[U];
    }
  };
}

host! {
  Host: i64, i64; A ["a", "b"];
  A B ["a", "b"];
  B A ["b", "a"];
  A A ["a", "a"];
  X A ["x", "a"];
}

host! {
  Site: Spot, Whole<Spot>; SPOT ["x", "y", "b"];
  SPOT A ["x", "y", "a"];
  SPOT Y ["x", "y", "y"];
}

/// Each of them, with the columns of its uniques.
fn hosts() -> Vec<(AddHost, Vec<Columns>)> {
  let uniques = || {
    [
      vec![],
      vec![vec!["b"]],
      vec![vec!["c"]],
      vec![vec!["a", "c"], vec!["c", "a"]],
      vec![vec!["x", "y"]],
      vec![vec!["b", "d"], vec!["y"]],
    ]
  };
  macro_rules! all {
    ($($Host:ident $k:literal)*) => {
      [$(
        [
          $Host::<$k, 0>::add as AddHost,
          $Host::<$k, 1>::add,
          $Host::<$k, 2>::add,
          $Host::<$k, 3>::add,
          $Host::<$k, 4>::add,
          $Host::<$k, 5>::add,
        ],
      )*]
    };
  }
  let all = all!(Host 0 Host 1 Host 2 Host 3 Site 0 Site 1);
  let all = all
    .into_iter()
    .map(|hosts| hosts.into_iter().zip(uniques()));
  all.flatten().collect()
}

/// With that relation, or without it.
fn asked<E: Entity, T: Entity, M>(
  mut table: Table<E>,
  link: Link<E, T, M>,
  to: &'static str,
  pairs: Pairs,
  dice: &mut Dice,
  all: &mut Vec<Asked>,
) -> Table<E> {
  if dice.roll(3) > 0 {
    return table.lacks(link);
  }
  let (enforced, unindexed) = (dice.roll(2) == 0, dice.roll(4) == 0);
  if enforced {
    table = table.enforced(link)
  }
  if unindexed {
    table = table.unindexed(link)
  }
  all.push(Asked {
    pairs,
    to,
    enforced,
    unindexed,
  });
  table
}

/// The elements of a guest that lie in the table of a host.
struct Lodged {
  parent: &'static str,
  /// What tells the elements of one guest apart: the place in a list, or all of a set's element.
  place: Columns,
  is_list: bool,
  /// The value that is the whole element, if there is one and an index by it is wanted.
  value: Option<&'static str>,
}

/// Adds the table `guest` to a set. One of its collections lies among the hosts, or none does.
fn guest(
  set: Builder<Sqlite>,
  dice: &mut Dice,
  all: &mut Vec<Asked>,
) -> (Builder<Sqlite>, Option<Lodged>) {
  let names = ["a", "b", "c", "d", "x", "y", "of", "at"];
  let [parent, at, value] = [(); 3].map(|()| names[dice.roll(names.len())]);
  let (which, is_indexed) = (dice.roll(5), dice.roll(4) > 0);
  let mut table = Table::new(Name::<Guest>::new("guest"));
  let mut lodged = Lodged {
    parent,
    place: vec![at],
    is_list: true,
    value: is_indexed.then_some(value),
  };
  if which == 0 {
    let ties = Elements::new().table("host").parent([parent]);
    let ties = ties.position(at).column(Tie::X, value);
    table = table.elements(Guest::TIES, ties);
    let owner = Guest::TIES.each(Tie::OWNER);
    table = asked(table, owner, "guest", vec![(value, "id")], dice, all);
    lodged.value = None
  } else {
    table = table.lacks(Guest::TIES)
  }
  if which == 1 {
    let marks = Elements::new().table("host").parent([parent]);
    table = table.elements(Guest::MARKS, marks.column(Mark::Y, value));
    (lodged.place, lodged.is_list, lodged.value) = (vec!["d", value], false, None)
  } else {
    table = table.lacks(Guest::MARKS)
  }
  if which == 2 {
    let nos = Elements::new().table("host").parent([parent]);
    let nos = nos.position(at).column(Guest::NOS.item(), value);
    let nos = if is_indexed { nos } else { nos.unindexed() };
    table = table.elements(Guest::NOS, nos)
  } else {
    table = table.lacks(Guest::NOS)
  }
  if which == 3 {
    let kinds = Elements::new().table("host").parent([parent]);
    let kinds = kinds.column(Guest::KINDS.item(), value);
    let kinds = if is_indexed { kinds } else { kinds.unindexed() };
    table = table.elements(Guest::KINDS, kinds);
    (lodged.place, lodged.is_list) = (vec![value], false)
  } else {
    table = table.lacks(Guest::KINDS)
  }
  (set.with(table), (which < 4).then_some(lodged))
}

/// Each once, in their order.
fn once<T: PartialEq + Copy>(all: &[T]) -> Vec<T> {
  let mut once = Vec::new();
  for one in all {
    if !once.contains(one) {
      once.push(*one)
    }
  }
  once
}

fn alike(some: &[&str], others: &[&str]) -> bool {
  some.iter().all(|one| others.contains(one)) && others.iter().all(|one| some.contains(one))
}

/// What a set asks of the table of an entity, told once more by the names of columns: each of them
/// once in a line, though a type names it twice; a reference where the key or a `unique` of the other
/// table is named whole, and an index on the side that is looked up; and where elements lie among the
/// rows, a `unique` over what tells those of one parent apart.
#[test]
fn what_one_table_is_asked() {
  let (hosts, mut dice, mut found) = (hosts(), Dice(17), [0; 4]);
  let orders = [
    NullOrder::Smallest,
    NullOrder::Largest,
    NullOrder::First,
    NullOrder::Last,
  ];
  for _ in 0..if cfg!(miri) { 5 } else { 12_000 } {
    let (add_host, uniques) = &hosts[dice.roll(hosts.len())];
    let nulls = orders[dice.roll(orders.len())];
    let host_seed = dice.0;
    let mut relations = Vec::new();
    let (set, key) = add_host(empty(), &mut dice, &mut relations);
    let guest_seed = dice.0;
    let (set, lodged) = guest(set, &mut dice, &mut relations);
    let other = guest(empty(), &mut Dice(guest_seed), &mut Vec::new()).0;
    let other = add_host(other, &mut Dice(host_seed), &mut Vec::new()).0;
    let other = text(other, nulls);
    let text = text(set, nulls);

    let key = once(&key);
    let mut asks = Vec::<(&str, Columns, Columns)>::new();
    let mut references = BTreeSet::new();
    let mut is_refused = false;
    for relation in &relations {
      let (mine, its): (Vec<_>, Vec<_>) = once(&relation.pairs).into_iter().unzip();
      let (its_key, its_uniques) = match relation.to {
        "guest" => (vec!["id"], vec![vec!["no"]]),
        _ => (key.clone(), uniques.clone()),
      };
      let is_whole = once(&mine).len() == mine.len() && once(&its).len() == its.len();
      let names_one = alike(&its, &its_key)
        || (relation.enforced && its_uniques.iter().any(|unique| alike(&its, unique)));
      let is_reference = is_whole && names_one;
      is_refused |= relation.enforced && !is_reference;
      if is_reference {
        let to = relation.to;
        let line = format!(
          "  reference ({}) to {to} ({})",
          mine.join(", "),
          its.join(", ")
        );
        references.insert((line, relation.enforced));
      }
      if !relation.unindexed {
        asks.push(match is_reference {
          true => ("host", mine, vec![]),
          false => (relation.to, once(&its), vec![]),
        })
      }
    }
    let is_built = text.starts_with(line::VERSION);
    assert_eq!(
      text.contains("a FOREIGN KEY is a reference"),
      is_refused,
      "{text}"
    );
    if !is_built {
      assert!(!other.starts_with(line::VERSION), "{text}\n---\n{other}");
      found[0] += 1;
      continue;
    }
    assert_eq!(text, other);
    stands(&text);
    let section = section(&text, "host");
    let lines = |word: &str| -> BTreeSet<&str> {
      let is_it = |line: &&str| line.trim_start().split(' ').next() == Some(word);
      section.lines().filter(is_it).collect()
    };
    let tags = self::section(&text, "host_tags");
    let of_host = key.iter().map(|column| match *column {
      "x" | "y" => format!("host_spot_{column}"),
      _ => format!("host_{column}"),
    });
    let of_host = of_host.collect::<Vec<_>>().join(", ");
    assert!(
      tags.contains(&format!("  key ({of_host}, position)\n")),
      "{tags}"
    );
    assert_eq!(
      lines("key"),
      [&*format!("  key ({})", key.join(", "))].into(),
      "{text}"
    );
    let is_nullable = |name: &str| {
      let column = format!("  column {name} ");
      let column = section.lines().find(|line| line.starts_with(&column));
      !column.is_some_and(|line| line.ends_with(" not-null"))
    };
    let asc_nulls = match nulls {
      NullOrder::Smallest | NullOrder::First => " nulls first",
      _ => " nulls last",
    };
    let by = |pins: &[&str], keys: &[&str]| {
      let nulls = |key: &&str| if is_nullable(key) { asc_nulls } else { "" };
      let keys: Vec<_> = keys
        .iter()
        .map(|key| format!("{key}{}", nulls(key)))
        .collect();
      let order = format!(" by ({})", keys.join(", "));
      format!(
        "({}){}",
        pins.join(", "),
        if keys.is_empty() { "" } else { &order }
      )
    };

    // several of the same columns are one, and so are a reference and the same enforced
    let mut expected = Vec::<(&[&str], String)>::new();
    let place;
    if let Some(lodged) = &lodged {
      let parent = lodged.parent;
      place = [&[parent], &lodged.place[..]].concat();
      let tells = |set: &[&str]| set.iter().all(|one| place.contains(one));
      let is_told = tells(&key) || uniques.iter().any(|set| tells(set) && !alike(set, &place));
      let order: &[&str] = if lodged.is_list { &lodged.place } else { &[] };
      asks.push(("host", vec![parent], order.to_vec()));
      if !is_told {
        expected.push((&place, format!("  unique {}", by(&[parent], &lodged.place))));
        found[1] += 1
      }
      if let Some(value) = lodged.value {
        asks.push(("host", vec![value], vec![parent]))
      }
    }
    for unique in uniques {
      if !expected.iter().any(|(set, _)| alike(set, unique)) {
        expected.push((unique, format!("  unique {}", by(unique, &[]))))
      }
    }
    let expected: BTreeSet<_> = expected.iter().map(|(_, line)| line.as_str()).collect();
    assert_eq!(lines("unique"), expected, "{text}");
    let is_twice = |line: &String| references.contains(&(line.clone(), true));
    let expected: BTreeSet<_> = (references.iter())
      .filter(|(line, enforced)| *enforced || !is_twice(line))
      .map(|(line, enforced)| format!("{line}{}", if *enforced { " enforced" } else { "" }))
      .collect();
    let expected: BTreeSet<_> = expected.iter().map(String::as_str).collect();
    assert_eq!(lines("reference"), expected, "{text}");

    // whatever is asked for is served, and nothing is there that nobody asks for
    let asks: Vec<_> = asks
      .iter()
      .filter(|(table, ..)| *table == "host")
      .map(|(_, pins, keys)| format!("  index {}", by(pins, keys)))
      .collect();
    for asked in &asks {
      let is_null = |name: line::Spelled<'_>| is_nullable(&name.chars().collect::<String>());
      let is_served = section.lines().any(|line| serves(line, asked, is_null));
      assert!(is_served, "{asked}: {text}")
    }
    for line in lines("index") {
      assert!(asks.iter().any(|asked| asked == line), "{line}: {text}")
    }
    found[2] += usize::from(!references.is_empty());
    found[3] += 1
  }
  assert!(cfg!(miri) || found.iter().all(|n| *n > 1_000), "{found:?}");
}
