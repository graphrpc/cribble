//! What SQLite makes of a cell. Its own check takes a row exactly if cribble reads the cell; and what
//! cribble writes comes back as it was, in cribble's order.
use cribble::{Holds, KindName, Length, Nanos, Number, Path, Scalar, ValueRef, kind, ops};
use cribble_sql::{
  Param, Storage,
  form::{CheckName, Form, Raw, Scratch, SetWide, condition},
};
use rusqlite::{
  Connection, Error,
  types::{Value, ValueRef as Cell},
};
use std::{alloc::Global, cmp::Ordering};

/// An integer, or a decimal where it has a scale. With no bits it says nothing of itself.
struct Num<const SIGNED: bool, const BITS: u32, const SCALE: u16>;

impl<const SIGNED: bool, const BITS: u32, const SCALE: u16> Scalar for Num<SIGNED, BITS, SCALE> {
  type Value = i128;
  type Kind = kind::Number;
  type Ops = ops::Ordered;
  const HOLDS: Holds = match (BITS, SIGNED, SCALE) {
    (0, ..) => Holds::UNSTATED,
    (128, true, 1..) => Holds::decimal_i128(SCALE),
    (digits, true, 1..) => Holds::decimal(digits, SCALE),
    (bits, true, 0) => Holds::signed(bits),
    (bits, ..) => Holds::unsigned(bits),
  };

  fn lower(v: &i128) -> Number<'_> {
    Number::int(*v).over(SCALE)
  }
}

struct Moment;

impl Scalar for Moment {
  type Value = i128;
  type Kind = kind::Time;
  type Ops = ops::Ordered;

  fn lower(v: &i128) -> Nanos {
    Nanos::new(*v)
  }
}

struct Digest;

impl Scalar for Digest {
  type Value = [u8; 16];
  type Kind = kind::Bytes;
  type Ops = ops::Ordered;
  const LENGTH: Length = Length::exactly(16);

  fn lower(v: &[u8; 16]) -> &[u8] {
    v
  }
}

fn form<K: Scalar>(word: &str) -> Form {
  let member = Path::<(), K>::new(0).named("x");
  Form::of(&member, Some(word.parse().unwrap()), SetWide::default()).unwrap()
}

/// Every form that has a check, of a type that has each value that the form can hold.
fn checked() -> Vec<(Form, u16)> {
  vec![
    (form::<bool>("bool"), 0),
    (form::<Digest>("blob(16)"), 0),
    (form::<u64>("u64"), 0),
    (form::<u128>("u128"), 0),
    (form::<i128>("i128"), 0),
    (form::<Num<true, 65, 0>>("i65"), 0),
    (form::<Num<false, 70, 0>>("u70"), 0),
    (form::<Num<true, 71, 0>>("i71"), 0),
    (form::<Num<false, 256, 0>>("u256"), 0),
    (form::<Num<true, 4, 2>>("decimal(4,2)"), 2),
    (form::<Num<true, 20, 8>>("decimal(20,8)"), 8),
    (form::<Num<true, 76, 18>>("decimal(76,18)"), 18),
    (form::<Num<true, 128, 8>>("decimal(*,8)"), 8),
    (form::<Num<true, 128, 8>>("coefficient(8)"), 8),
    (form::<Num<true, 0, 0>>("text-number"), 3),
    (form::<Moment>("unix-s"), 0),
    (form::<Moment>("unix-ms"), 0),
    (form::<Moment>("unix-us"), 0),
    (form::<Moment>("unix-ns"), 0),
  ]
}

struct Rng(u64);

impl Rng {
  fn next(&mut self) -> u64 {
    self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
  }

  fn below(&mut self, n: usize) -> usize {
    (self.next() % n as u64) as usize
  }

  /// Of any size, so that small ones and the ends of the widths are met.
  fn int(&mut self) -> i128 {
    let v = (u128::from(self.next()) << 64 | u128::from(self.next())) >> self.below(128);
    v as i128 * [1, -1][self.below(2)]
  }
}

/// One value of the form's type, or what is none.
fn value(form: Form, scale: u16, bytes: &[u8; 16], rng: &mut Rng) -> Option<Value> {
  let v = rng.int();
  let value = match form.storage() {
    Storage::Bool => ValueRef::Bool(v % 2 == 0),
    Storage::Blob(_) => ValueRef::Bytes(bytes),
    Storage::UnixS => ValueRef::Time(Nanos::new(v / 1_000_000_000 * 1_000_000_000)),
    Storage::UnixMs => ValueRef::Time(Nanos::new(v / 1_000_000 * 1_000_000)),
    Storage::UnixUs => ValueRef::Time(Nanos::new(v / 1_000 * 1_000)),
    Storage::UnixNs => ValueRef::Time(Nanos::new(v)),
    _ => ValueRef::Number(Number::int(v).over(scale)),
  };
  let made = form.write(Some(value), Global).ok()?;
  Some(match made.param() {
    Param::I64(v) => Value::Integer(v),
    Param::F64(v) => Value::Real(v),
    Param::Text(v) => Value::Text(v.into()),
    Param::Bytes(v) => Value::Blob(v.into()),
    _ => Value::Null,
  })
}

/// One step off a good cell, or a cell of any class.
fn bent(good: Value, rng: &mut Rng) -> Value {
  let letters = b"0123456789.-0.-+e \0a";
  match (rng.below(4), good) {
    (0, _) => match rng.below(5) {
      0 => Value::Null,
      1 => Value::Integer(rng.int() as i64),
      2 => Value::Real([0.0, 1.0, -1.5, 1e300, rng.int() as f64][rng.below(5)]),
      3 => Value::Text(
        (0..rng.below(5))
          .map(|_| letters[rng.below(20)] as char)
          .collect(),
      ),
      _ => Value::Blob((0..rng.below(20)).map(|_| rng.next() as u8).collect()),
    },
    (1, good) => good,
    (_, Value::Integer(v)) => match rng.below(3) {
      0 => Value::Integer(v.wrapping_add(1 + rng.below(3) as i64)),
      1 => Value::Real(v as f64),
      _ => Value::Text(v.to_string()),
    },
    (_, Value::Blob(mut v)) => {
      let at = rng.below(v.len());
      match rng.below(6) {
        0 => drop(v.pop()),
        1 => v.insert(at, 0),
        2 => v[0] = rng.next() as u8,
        3 => v[at] ^= 1 << rng.below(8),
        // to the ends, where a check that is one off is seen
        4 => v[1..].fill([0, 0xff][rng.below(2)]),
        _ => return Value::Text(String::from_utf8_lossy(&v).into()),
      }
      Value::Blob(v)
    }
    (_, Value::Text(v)) => {
      let mut v: Vec<char> = v.chars().collect();
      let (at, letter) = (rng.below(v.len() + 1), letters[rng.below(20)] as char);
      match rng.below(4) {
        0 => v.insert(at, letter),
        1 if at < v.len() => v[at] = letter,
        2 if at < v.len() => drop(v.remove(at)),
        _ => return Value::Blob(v.iter().collect::<String>().into()),
      }
      Value::Text(v.into_iter().collect())
    }
    (_, good) => good,
  }
}

fn raw(cell: Cell<'_>) -> Raw<'_> {
  match cell {
    Cell::Null => Raw::Null,
    Cell::Integer(v) => Raw::I64(v),
    Cell::Real(v) => Raw::F64(v),
    Cell::Text(v) => Raw::Text(std::str::from_utf8(v).unwrap()),
    Cell::Blob(v) => Raw::Bytes(v),
  }
}

/// A table of one column, `c`, with its check. By the collation `same` all texts are equal.
fn table(form: Form, class: &str) -> (Connection, String) {
  let name = CheckName::new("c", form.storage()).to_string();
  let mut check = String::new();
  condition("c", form.storage(), Global, &mut check).unwrap();
  let db = Connection::open_in_memory().unwrap();
  db.create_collation("same", |_, _| Ordering::Equal).unwrap();
  let text = format!(r#"CREATE TABLE t ("c" {class}, CONSTRAINT "{name}" CHECK ({check})); BEGIN"#);
  db.execute_batch(&text).unwrap();
  (db, name)
}

/// In a column without a type SQLite converts nothing, so the check sees what was bound. And no
/// check goes by the column's collation.
#[test]
fn the_check_is_the_reader() {
  let mut rng = Rng(1);
  for (form, scale) in checked() {
    let (db, name) = table(form, "COLLATE same");
    let mut insert = db.prepare("INSERT INTO t VALUES (?)").unwrap();
    let mut seen = [0, 0];
    while seen[0] + seen[1] < 20_000 {
      let bytes = rng.int().to_be_bytes();
      let Some(good) = value(form, scale, &bytes, &mut rng) else {
        continue;
      };
      let cell = bent(good, &mut rng);
      let mut scratch = Scratch::new_in(Global);
      let reads = form.read(raw((&cell).into()), &mut scratch).is_ok();
      match insert.execute([&cell]) {
        Ok(_) => assert!(
          reads,
          "{} takes {cell:?}, and cribble does not",
          form.storage()
        ),
        Err(Error::SqliteFailure(_, Some(why))) if why.contains(&name) => {
          assert!(
            !reads,
            "{} refuses {cell:?}, and cribble does not",
            form.storage()
          )
        }
        Err(why) => panic!("{why}"),
      }
      seen[usize::from(reads)] += 1
    }
    assert!(
      seen[0] > 2_000 && seen[1] > 2_000,
      "{}: {seen:?}",
      form.storage()
    );
  }
}

/// In a column of the type that it is meant for, what cribble writes goes in, comes back, and sorts
/// as cribble does.
#[test]
fn a_column_gives_back_what_was_written() {
  let mut rng = Rng(2);
  for (form, scale) in checked() {
    let class = match form.storage() {
      Storage::TextNumber => "TEXT",
      Storage::Ordered(_) | Storage::Decimal(_) | Storage::Blob(_) => "BLOB",
      _ => "INTEGER",
    };
    let (db, _) = table(form, class);
    let mut cells = Vec::new();
    for _ in 0..5_000 {
      let bytes = rng.int().to_be_bytes();
      cells.extend(value(form, scale, &bytes, &mut rng));
    }
    let mut insert = db.prepare("INSERT INTO t VALUES (?)").unwrap();
    for cell in &cells {
      insert.execute([cell]).unwrap();
    }
    let mut read = db.prepare("SELECT c, rowid FROM t ORDER BY c").unwrap();
    let mut rows = read.query([]).unwrap();
    let mut last: Option<Value> = None;
    while let Some(row) = rows.next().unwrap() {
      let (cell, id): (Value, i64) = (row.get(0).unwrap(), row.get(1).unwrap());
      assert_eq!(cell, cells[id as usize - 1]);
      let (mut a, mut b) = (Scratch::new_in(Global), Scratch::new_in(Global));
      let now = form.read(raw((&cell).into()), &mut a).unwrap();
      if let Some(last) = &last {
        let before = form.read(raw(last.into()), &mut b).unwrap();
        let in_order = before.partial_cmp(&now).unwrap().is_le();
        assert!(
          in_order || form.storage() == Storage::TextNumber,
          "{}",
          form.storage()
        );
      }
      last = Some(cell)
    }
  }
}

/// The two that have no other place here.
#[test]
fn a_float_and_a_null() {
  let member = Path::<(), f64>::new(0).named("x");
  assert_eq!(member.kind(), Some(KindName::Float));
  let form = Form::of(&member, None, SetWide::default()).unwrap();
  let db = Connection::open_in_memory().unwrap();
  let back = |v: f64| -> Value {
    let made = form.write(Some(ValueRef::Float(v)), Global).unwrap();
    let Param::F64(v) = made.param() else {
      panic!("a float")
    };
    db.query_row("SELECT ?", [v], |row| row.get(0)).unwrap()
  };
  assert_eq!(back(f64::INFINITY), Value::Real(f64::INFINITY));
  assert!(matches!(back(-0.0), Value::Real(v) if v.is_sign_positive()));
  assert_eq!(
    db.query_row("SELECT ?", [f64::NAN], |row| row.get(0)),
    Ok(Value::Null)
  );
}

/// The text of a number has no NUL, whatever the encoding of the database, no more digits behind its
/// point than a scale can say, and no more bytes than these need.
#[test]
fn a_number_as_text() {
  let form = form::<Num<true, 0, 0>>("text-number");
  let mut check = String::new();
  condition("c", form.storage(), Global, &mut check).unwrap();
  let long = |digits: usize| format!("0.{}1", "0".repeat(digits - 1));
  let nines = |n: usize| "9".repeat(n);
  for encoding in ["UTF-8", "UTF-16le", "UTF-16be"] {
    let db = Connection::open_in_memory().unwrap();
    let text = format!("PRAGMA encoding = '{encoding}'; CREATE TABLE t (c, CHECK ({check}))");
    db.execute_batch(&text).unwrap();
    for (text, is_one) in [
      ("1".into(), true),
      ("1\0".into(), false),
      ("\0".into(), false),
      ("1\x002".into(), false),
      (long(65_535), true),
      (long(65_536), false),
      (format!("-{}", long(65_535)), true),
      (nines(65_538), true),
      (nines(65_539), false),
      (format!("12.{}", nines(65_535)), true),
      (format!("123.{}", nines(65_535)), false),
    ] {
      let mut scratch = Scratch::new_in(Global);
      let reads = form.read(Raw::Text(&text), &mut scratch).is_ok();
      let takes = db.execute("INSERT INTO t VALUES (?)", [&text]).is_ok();
      assert_eq!(
        (reads, takes),
        (is_one, is_one),
        "{encoding}: {}",
        text.len()
      );
    }
  }
}

/// The one line of the docs of `Storage` that begins so and has that word.
fn line(begins: &str, word: &str) -> &'static str {
  let docs = include_str!("../../cribble-sql/src/storage.rs").lines();
  let lines = docs.filter_map(|line| line.strip_prefix("/// "));
  let found = lines.filter(|line| line.starts_with(begins) && line.contains(word));
  let [line] = found.collect::<Vec<_>>()[..] else {
    panic!("one line that begins with {begins}")
  };
  line
}

/// What they give for a column in that form: its `cell`, and what `fits`.
fn conversion(word: &str) -> [String; 2] {
  let row: Vec<_> = line(&format!("| `{word}`"), "unhex").split('`').collect();
  [row[3], row[5]].map(|text| text.replace(r"\|", "|"))
}

/// What they say of the words that have no line there: of a number with a sign, by its bytes.
fn signed(bytes: usize, scale: Option<u16>, digits: u32) -> [String; 2] {
  let [mut cell, mut fits] = conversion(match bytes {
    ..=7 => "decimal(9,2)",
    8 => "decimal(18,2)",
    _ => "decimal(20,8)",
  });
  if bytes < 8 {
    let half = 1u64 << (8 * bytes - 1);
    cell = cell.replace("%08x", &format!("%0{}x", 2 * bytes));
    cell = cell.replace("2147483648", &half.to_string())
  }
  let more = bytes.saturating_sub(9);
  cell = cell.replace("'7f'", &format!("'7f{}'", "ff".repeat(more)));
  cell = cell.replace("'80'", &format!("'80{}'", "00".repeat(more)));
  let front = scale.map_or(String::new(), |scale| format!("'{scale:04x}' || "));
  for given in ["'0002' || ", "'0008' || "] {
    cell = cell.replace(given, &front)
  }
  if digits < 19 {
    let nines = "9".repeat(digits as usize);
    fits = format!(r#""x" BETWEEN -{nines} AND {nines}"#)
  }
  [cell, fits]
}

/// Converts a column that has a null, a cell of each class, both ends of what fits and one past each,
/// and holds every row against what cribble writes.
fn convert(word: &str, scale: u16, [cell, fits]: [String; 2], number: fn(i64) -> i128) {
  let form = form::<Num<true, 0, 0>>(word);
  let after = |cell: &Value| {
    let Value::Integer(v) = cell else {
      return None;
    };
    let n = ValueRef::Number(Number::int(number(*v)).over(scale));
    let made = form.write(Some(n), Global).ok()?;
    let Param::Bytes(made) = made.param() else {
      panic!("bytes")
    };
    Some(Value::Blob(made.into()))
  };
  let mut rng = Rng(3);
  let mut ends = vec![0, i64::MIN, i64::MAX];
  ends.extend((1..19).flat_map(|digits| [10i64.pow(digits), -10i64.pow(digits)]));
  let ends = ends
    .into_iter()
    .flat_map(|end| [end.checked_sub(1), Some(end), end.checked_add(1)]);
  let numbers = ends.flatten().chain((0..200).map(|_| rng.int() as i64));
  let mut rows = vec![
    Value::Null,
    Value::Text("5".into()),
    Value::Real(5.0),
    Value::Blob(b"5".into()),
  ];
  rows.extend(numbers.map(Value::Integer));

  // `TRUE` would be this other column
  let db = Connection::open_in_memory().unwrap();
  db.execute_batch(r#"CREATE TABLE "t" ("x", "true" DEFAULT 0)"#)
    .unwrap();
  let mut insert = db.prepare(r#"INSERT INTO "t" ("x") VALUES (?)"#).unwrap();
  for row in &rows {
    insert.execute([row]).unwrap();
  }
  let converted = rows.iter().filter(|row| after(row).is_some()).count();
  let left = rows.len() - 1 - converted;
  assert!(
    converted > 3 && left > 2,
    "{word}: {converted} of {}",
    rows.len()
  );

  let count = |text: &str| db.query_row(text, [], |row| row.get::<_, i64>(0));
  let before = line("SELECT count(*)", "fits").replace("fits", &fits);
  assert_eq!(count(&before), Ok(left as i64), "{word}");
  let update = line("UPDATE", "fits")
    .replace("cell", &cell)
    .replace("fits", &fits);
  assert_eq!(db.execute(&update, []), Ok(converted), "{word}");
  assert_eq!(db.execute(&update, []), Ok(0), "{word}, twice");

  let mut read = db.prepare(r#"SELECT "x" FROM "t" ORDER BY rowid"#).unwrap();
  let cells = read.query_map([], |row| row.get::<_, Value>(0)).unwrap();
  for (row, cell) in rows.iter().zip(cells) {
    let expected = after(row).unwrap_or_else(|| row.clone());
    assert_eq!(cell, Ok(expected), "{row:?} in {word}");
  }
  // and the check of the new form refuses those that are left
  let mut check = String::new();
  condition("x", form.storage(), Global, &mut check).unwrap();
  let refused = format!(r#"SELECT count(*) FROM "t" WHERE NOT ({check})"#);
  assert_eq!(count(&refused), Ok(left as i64), "{word}");
}

/// What the docs say of a column that is converted, line by line and in their words, gives the cells
/// that cribble would have written, and leaves alone what has none.
#[test]
fn an_integer_is_converted() {
  for (word, scale) in [
    ("u64", 0),
    ("u128", 0),
    ("i128", 0),
    ("decimal(20,8)", 8),
    ("decimal(18,2)", 2),
    ("decimal(9,2)", 2),
  ] {
    convert(word, scale, conversion(word), i128::from)
  }
  // a negative number was another program's large one
  let [cell, _] = conversion("u64");
  let all = line("first line gives", "fits").split('`').nth(1).unwrap();
  convert("u64", 0, [cell, all.into()], |v| (v as u64).into());

  for bytes in 9..=32 {
    let [cell, fits] = conversion("u64");
    let zeros = format!("'{}' || printf(", "00".repeat(bytes - 8));
    let cell = cell.replace("printf(", &zeros);
    convert(&format!("u{}", 8 * bytes), 0, [cell, fits], i128::from);
    let word = format!("i{}", 8 * bytes);
    convert(&word, 0, signed(bytes, None, 19), i128::from)
  }
  let most = line("Up to ", "digits have").split(|c: char| !c.is_ascii_digit());
  let most: Vec<u32> = most.filter_map(|n| n.parse().ok()).collect();
  for digits in 1..=38 {
    let bytes = 1 + most.iter().position(|most| digits <= *most).unwrap();
    let word = format!("decimal({digits},2)");
    convert(&word, 2, signed(bytes, Some(2), digits), i128::from)
  }
  convert("decimal(*,8)", 8, signed(16, Some(8), 38), i128::from);
}

/// Where a column takes integers alone, the cells go into a new one, or the table is built anew, by
/// the words of the docs. The row that the count tells of has a null then.
#[test]
fn a_column_of_integers_alone_is_converted() {
  let quoted = |line: &'static str| line.split('`').nth(1).unwrap();
  let coefficient = Storage::coefficient(2);
  let (name, mut own) = (CheckName::new("x", coefficient), String::new());
  condition("x", coefficient, Global, &mut own).unwrap();
  for (check, strict, refused) in [
    (
      String::new(),
      "STRICT",
      "cannot store BLOB value in INTEGER column t.x".into(),
    ),
    (
      format!(r#"CONSTRAINT "{name}" CHECK ({own})"#),
      "",
      format!("CHECK constraint failed: {name}"),
    ),
  ] {
    let [cell, fits] = conversion("decimal(9,2)");
    let fill = |text: &str| text.replace("cell", &cell).replace("fits", &fits);
    let db = Connection::open_in_memory().unwrap();
    let table = format!(
      r#"CREATE TABLE "t" ("x" INTEGER {check}, "y" BLOB) {strict};
      INSERT INTO "t" ("x") VALUES (700), (NULL), (1000000000);
      BEGIN IMMEDIATE"#
    );
    db.execute_batch(&table).unwrap();
    let count = fill(line("SELECT count(*)", "fits"));
    assert_eq!(db.query_row(&count, [], |row| row.get(0)), Ok(1));

    let update = line("UPDATE", "fits");
    let why = db.execute(&fill(update), []).unwrap_err().to_string();
    assert_eq!(why, refused);
    let (old, new) = (
      r#"SET "x" = cell"#,
      quoted(line("go into a new column, ", "SET")),
    );
    assert!(update.contains(old));
    assert_eq!(db.execute(&fill(&update.replace(old, new)), []), Ok(1));
    let anew = fill(quoted(line("`CASE", "cell")));
    let anew =
      format!(r#"CREATE TABLE "n" ("y" BLOB) {strict}; INSERT INTO "n" SELECT {anew} FROM "t""#);
    db.execute_batch(&anew).unwrap();

    for table in ["t", "n"] {
      let text = format!("SELECT \"y\" FROM {table} ORDER BY rowid");
      let mut read = db.prepare(&text).unwrap();
      let cells = read.query_map([], |row| row.get(0)).unwrap();
      let cells: Vec<Value> = cells.map(Result::unwrap).collect();
      let seven = Value::Blob(vec![0, 2, 0x80, 0, 2, 0xbc]);
      assert_eq!(cells, [seven, Value::Null, Value::Null], "{table}");
    }
  }
}

/// What the docs say of three words in a column whose type is another's.
#[test]
fn a_column_of_a_wrong_type() {
  let db = Connection::open_in_memory().unwrap();
  let kept = |class: &str, cell: Value| -> Value {
    let table = format!("DROP TABLE IF EXISTS t; CREATE TABLE t (c {class})");
    db.execute_batch(&table).unwrap();
    db.execute("INSERT INTO t VALUES (?)", [cell]).unwrap();
    db.query_row("SELECT c FROM t", [], |row| row.get(0))
      .unwrap()
  };
  for class in ["STRING", "DATETIME", "NUMERIC", "DECIMAL(10,2)"] {
    assert_eq!(kept(class, Value::Text("007".into())), Value::Integer(7));
  }
  for class in ["NUMERIC", "DECIMAL(10,2)"] {
    assert_eq!(kept(class, Value::Real(2.0)), Value::Integer(2));
  }
  let (large, rounded) = ((1 << 53) + 1, (1i64 << 53) as f64);
  assert_eq!(kept("REAL", Value::Integer(large)), Value::Real(rounded));
  let bytes = Value::Blob(b"007".into());
  for class in ["STRING", "NUMERIC", "REAL", "INTEGER", "TEXT"] {
    assert_eq!(kept(class, bytes.clone()), bytes);
  }
}
