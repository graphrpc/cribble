//! Rows whose cells all come from `encode` go into the tables that a set of mappings wants, and each
//! cell is read back as the value that it was.
use cribble::{
  BadValue, Borrows, Entity, LiftIn, Meta, Nanos, Path, Scalar, ValueRef, kind, ops, path::Stored,
};
use cribble_sql::{
  Elements, EncodeError, Encoded, Name, Param, Sqlite, Storage, Table, Tables,
  form::{CheckName, Raw, Scratch, condition},
  tables::{Column, ListTable, Mapped, Set, Span},
};
use rusqlite::{
  Connection, params_from_iter,
  types::{Value, ValueRef as Cell},
};
use std::alloc::Global;

/// An instant, in milliseconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq)]
struct At(i64);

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

  fn storable_borrowed(v: &Self) -> Result<(), cribble::Unstorable> {
    Self::storable(v)
  }
}

impl<A> LiftIn<A> for At {
  fn lift_in(v: ValueRef<'_>, _: &A) -> Result<Self, BadValue> {
    let ValueRef::Time(v) = v else {
      return Err(BadValue::Form("an instant"));
    };
    Ok(Self((v.get() / 1_000_000) as i64))
  }
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
enum Size {
  Small,
  VeryLarge,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, key(shop, no))]
struct Parcel {
  shop: u64,
  no: i64,
  label: String,
  note: Option<String>,
  size: Size,
  fragile: bool,
  weight: f64,
  sent: Option<At>,
  hash: u128,
  tags: Vec<String>,
  stops: Vec<Stop>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
struct Stop {
  town: String,
  at: Option<At>,
}

const PARCELS: Name<Parcel> = Name::new("parcel");

fn quoted(name: &str) -> String {
  format!("\"{}\"", name.replace('"', "\"\""))
}

/// A table by its part of the database and its name there.
fn whole(part: Option<&str>, name: &str) -> String {
  format!("{}.{}", quoted(part.unwrap_or("main")), quoted(name))
}

fn table_of(set: &Set, list: &ListTable) -> String {
  whole(list.part(), set.name(list.name()))
}

/// The tables that the set wants, each once: each column in the class of its form, with its check.
fn create(db: &Connection, set: &Set) {
  let table = |name: String, columns: Span| {
    let columns = set.columns(columns).iter().map(|column| {
      let (name, form) = (set.name(column.name()), column.form().storage());
      let class = match form {
        Storage::Text | Storage::TextNumber => "TEXT",
        Storage::F64 => "REAL",
        Storage::Blob(_) | Storage::Ordered(_) | Storage::Decimal(_) => "BLOB",
        _ => "INTEGER",
      };
      let null = if column.is_nullable() {
        ""
      } else {
        " NOT NULL"
      };
      let mut check = String::new();
      if column.is_checked() {
        condition(name, form, Global, &mut check).unwrap();
        let name = quoted(&CheckName::new(name, form).to_string());
        check = format!(" CONSTRAINT {name} CHECK ({check})")
      }
      format!("{} {class}{null}{check}", quoted(name))
    });
    let columns = columns.collect::<Vec<_>>().join(", ");
    let text = format!("CREATE TABLE IF NOT EXISTS {name} ({columns}) STRICT");
    db.execute_batch(&text).unwrap()
  };
  for one in set.tables().iter().filter(|one| !one.is_view()) {
    let name = one.name();
    table(whole(name.part(), name.name()), one.columns());
    for list in set.lists(one.lists()) {
      table(table_of(set, list), list.columns())
    }
  }
}

/// The cells of one row, each with the name of its column.
#[derive(Default)]
struct Cells(Vec<(String, Value)>);

impl Cells {
  fn put(&mut self, column: &str, cell: Result<Encoded<'_>, EncodeError>) {
    let cell = cell.unwrap();
    let cell = match cell.param() {
      Param::I64(v) => Value::Integer(v),
      Param::F64(v) => Value::Real(v),
      Param::Text(v) => Value::Text(v.into()),
      Param::Bytes(v) => Value::Blob(v.into()),
      _ => Value::Null,
    };
    self.0.push((column.into(), cell))
  }

  fn insert(self, db: &Connection, table: &str) {
    let names: Vec<_> = self.0.iter().map(|(name, _)| quoted(name)).collect();
    let marks = vec!["?"; names.len()].join(", ");
    let names = names.join(", ");
    let text = format!("INSERT INTO {table} ({names}) VALUES ({marks})");
    let cells = params_from_iter(self.0.into_iter().map(|(_, cell)| cell));
    assert_eq!(db.execute(&text, cells), Ok(1));
  }
}

/// The values of a column, by the order of `by`.
fn back<K: LiftIn<Global>>(
  db: &Connection,
  (table, column, name): (&str, &Column, &str),
  by: &str,
) -> Vec<Option<K::Value>> {
  let text = format!(
    "SELECT {} FROM {} ORDER BY {by}",
    quoted(name),
    quoted(table)
  );
  let mut read = db.prepare(&text).unwrap();
  let mut rows = read.query([]).unwrap();
  let mut all = Vec::new();
  while let Some(row) = rows.next().unwrap() {
    let raw = match row.get_ref(0).unwrap() {
      Cell::Null => Raw::Null,
      Cell::Integer(v) => Raw::I64(v),
      Cell::Real(v) => Raw::F64(v),
      Cell::Text(v) => Raw::Text(std::str::from_utf8(v).unwrap()),
      Cell::Blob(v) => Raw::Bytes(v),
    };
    let mut scratch = Scratch::new_in(Global);
    let value = column.form().read(raw, &mut scratch).unwrap();
    all.push(value.map(|v| K::lift_in(v, &Global).unwrap()))
  }
  all
}

#[test]
fn a_row_comes_back() {
  let stops = Elements::new().column(Stop::TOWN, "in").position("place");
  let parcel = Table::new(PARCELS)
    .stored(Parcel::SHOP, Storage::unsigned(64))
    .column(Parcel::NOTE, "a \"note\"")
    .elements(Parcel::STOPS, stops);
  let tables = Tables::builder(Sqlite).with_instants(Storage::UnixMs);
  let tables = tables.with(parcel).build();
  let tables = tables.unwrap_or_else(|faults| panic!("{faults}"));
  let set = tables.set();
  let db = Connection::open_in_memory().unwrap();
  create(&db, set);

  let parcels: Vec<Parcel> = (0..40u64)
    .map(|n| Parcel {
      shop: n.wrapping_mul(0x9e37_79b9_7f4a_7c15),
      no: n as i64 - 20,
      label: format!("parcel {n}"),
      note: (n % 3 > 0).then(|| "é".repeat(n as usize)),
      size: [Size::Small, Size::VeryLarge][n as usize % 2],
      fragile: n % 5 == 0,
      weight: n as f64 / 7.0,
      sent: (n % 4 > 0).then_some(At(n as i64 * -86_400_000)),
      hash: u128::MAX / 41 * u128::from(n),
      tags: (0..n % 4).map(|i| format!("tag {i}")).collect(),
      stops: (0..n % 3)
        .map(|i| Stop {
          town: format!("town {i}"),
          at: (i > 0).then_some(At(i as i64)),
        })
        .collect(),
    })
    .collect();

  let mapped: &Mapped = &set.tables()[0];
  let [tags, stops] = set.lists(mapped.lists()) else {
    panic!("two collections")
  };
  let (tag, stop) = (table_of(set, tags), table_of(set, stops));
  fn name<E: Entity, K, N: Stored>(set: &Set, among: Span, member: Path<E, K, N>) -> &str {
    set.name(set.column(among, member.steps()).unwrap().name())
  }
  for p in &parcels {
    let mut row = Cells::default();
    macro_rules! put {
      ($($MEMBER:ident: $value:expr),* $(,)?) => {$(
        let column = name(set, mapped.columns(), Parcel::$MEMBER);
        row.put(column, tables.encode(PARCELS, Parcel::$MEMBER, $value));
      )*};
    }
    put! {
      SHOP: &p.shop,
      NO: &p.no,
      LABEL: p.label.as_str(),
      NOTE: p.note.as_deref(),
      SIZE: &p.size,
      FRAGILE: &p.fragile,
      WEIGHT: &p.weight,
      SENT: p.sent.as_ref(),
      HASH: &p.hash,
    }
    row.insert(&db, "parcel");

    let parent = || {
      let mut row = Cells::default();
      row.put("parcel_shop", tables.encode(PARCELS, Parcel::SHOP, &p.shop));
      row.put("parcel_no", tables.encode(PARCELS, Parcel::NO, &p.no));
      row
    };
    for (i, v) in p.tags.iter().enumerate() {
      let mut row = parent();
      row.0.push(("position".into(), Value::Integer(i as i64)));
      let item = Parcel::TAGS.item();
      row.put(
        "value",
        tables.encode_element(PARCELS, Parcel::TAGS, item, v),
      );
      row.insert(&db, &tag)
    }
    for (i, v) in p.stops.iter().enumerate() {
      let mut row = parent();
      row.0.push(("place".into(), Value::Integer(i as i64)));
      let of = Parcel::STOPS;
      row.put(
        "in",
        tables.encode_element(PARCELS, of, Stop::TOWN, v.town.as_str()),
      );
      row.put(
        "at",
        tables.encode_element(PARCELS, of, Stop::AT, v.at.as_ref()),
      );
      row.insert(&db, &stop)
    }
  }

  macro_rules! same {
    ($($MEMBER:ident $K:ty: $value:expr),* $(,)?) => {$(
      let column = set.column(mapped.columns(), Parcel::$MEMBER.steps()).unwrap();
      let column = ("parcel", column, set.name(column.name()));
      let made: Vec<_> = parcels.iter().map($value).collect();
      assert_eq!(back::<$K>(&db, column, "\"no\""), made);
    )*};
  }
  same! {
    SHOP u64: |p| Some(p.shop),
    NO i64: |p| Some(p.no),
    LABEL String: |p| Some(p.label.clone()),
    NOTE String: |p| p.note.clone(),
    SIZE Size: |p| Some(p.size),
    FRAGILE bool: |p| Some(p.fragile),
    WEIGHT f64: |p| Some(p.weight),
    SENT At: |p| p.sent,
    HASH u128: |p| Some(p.hash),
  }
  // each element beside the key of its row, which is stored as it is there
  let every = |list: &ListTable| {
    let (name, columns) = (set.name(list.name()), set.columns(list.columns()));
    columns
      .iter()
      .map(move |column| (name, column, set.name(column.name())))
  };
  let (tags, stops): (Vec<_>, Vec<_>) = (every(tags).collect(), every(stops).collect());
  let by_tag = r#""parcel_no", "position""#;
  let made = parcels
    .iter()
    .flat_map(|p| p.tags.iter().map(move |v| (p, v)));
  let shops = made.clone().map(|(p, _)| Some(p.shop));
  assert_eq!(back::<u64>(&db, tags[0], by_tag), shops.collect::<Vec<_>>());
  let texts = made.map(|(_, v)| Some(v.clone()));
  assert_eq!(
    back::<String>(&db, tags[3], by_tag),
    texts.collect::<Vec<_>>()
  );
  let by_stop = r#""parcel_no", "place""#;
  let made = parcels.iter().flat_map(|p| &p.stops);
  let towns = made.clone().map(|v| Some(v.town.clone()));
  assert_eq!(
    back::<String>(&db, stops[3], by_stop),
    towns.collect::<Vec<_>>()
  );
  let times = made.map(|v| v.at);
  assert_eq!(
    back::<At>(&db, stops[4], by_stop),
    times.collect::<Vec<_>>()
  );
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Note {
  #[cribble(key)]
  id: i64,
  text: String,
  tags: Vec<String>,
}

/// An archive lies in another file, under the names that the table has here, and is `like` that one.
/// A note there has the key of one that is here, and tags of its own.
#[test]
fn an_archive_in_another_file() {
  const NOTES: Name<Note> = Name::new("note");
  const OLD: Name<Note> = Name::qualified("old", "note");
  const SEEN: Name<Note> = Name::qualified("temp", "seen");
  let tag = Note::TAGS.item();
  let tags = Elements::new().table("tag").column(tag, "word");
  let tables = Tables::builder(Sqlite)
    .with(
      Table::new(NOTES)
        .column(Note::TEXT, "body")
        .elements(Note::TAGS, tags),
    )
    .with(Table::new(OLD).like(NOTES))
    .with(Table::view(SEEN).like(NOTES))
    .build();
  let tables = tables.unwrap_or_else(|faults| panic!("{faults}"));
  let set = tables.set();
  // an empty name is that of a new file
  let db = Connection::open("").unwrap();
  db.execute_batch("ATTACH '' AS old").unwrap();
  create(&db, set);
  db.execute_batch("CREATE TEMP VIEW seen AS SELECT * FROM main.note")
    .unwrap();

  let list = |name: Name<Note>| {
    let mapped = set.table(name.raw(), Meta::of::<Note>()).unwrap();
    set.list(mapped, Note::TAGS.steps()).unwrap()
  };
  for (name, words) in [(NOTES, ["new", "red"]), (OLD, ["old", "blue"])] {
    let mut row = Cells::default();
    row.put("id", tables.encode(name, Note::ID, &7));
    row.put("body", tables.encode(name, Note::TEXT, words[0]));
    let part = name.raw();
    row.insert(&db, &whole(part.part(), part.name()));
    for (i, word) in words.into_iter().enumerate() {
      let mut row = Cells::default();
      row.put("note_id", tables.encode(name, Note::ID, &7));
      row.0.push(("position".into(), Value::Integer(i as i64)));
      row.put("word", tables.encode_element(name, Note::TAGS, tag, word));
      row.insert(&db, &table_of(set, list(name)))
    }
  }

  // each note, and beside it its own tags: those of its table, and the view's are the table's
  for (name, body, words) in [
    (NOTES, "new", ["new", "red"]),
    (OLD, "old", ["old", "blue"]),
    (SEEN, "new", ["new", "red"]),
  ] {
    let (of, tags) = (name.raw(), table_of(set, list(name)));
    let text = format!(
      "SELECT body, word FROM {} JOIN {tags} ON note_id = id ORDER BY position",
      whole(of.part(), of.name())
    );
    let mut read = db.prepare(&text).unwrap();
    let rows = read.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    let rows: Vec<(String, String)> = rows.unwrap().map(Result::unwrap).collect();
    let expected = words.map(|word| (String::from(body), String::from(word)));
    assert_eq!(rows, expected, "{name}")
  }
}
