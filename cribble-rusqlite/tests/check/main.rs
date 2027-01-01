//! The statements that hold a database against a schema, on SQLite itself.
mod layout;
mod wanted;

use cribble::{
  BadValue, Borrows, Holds, LiftIn, Number, Scalar, Settings, Unstorable, ValueRef, kind, ops,
};
use cribble_sql::{Name, Param, Schema, Sqlite, Storage, Tables};
use layout::Layout;
use rusqlite::{Connection, params, types::Value};
use std::{
  collections::{BTreeMap, BTreeSet},
  env, fs,
  process::{Command, Stdio},
};
use wanted::{Dice, KINDS, Place, Reference, Table, quoted, sections};

fn schema(sections: &BTreeMap<Place, String>) -> Schema {
  let sections: String = sections.values().map(String::as_str).collect();
  let text = format!("cribble-schema 1\n{sections}");
  let read = text.parse();
  read.unwrap_or_else(|why| panic!("{why}\n{text}"))
}

/// Each table of a schema has a statement of its own, which says nothing of another.
#[test]
fn each_table_has_its_own() {
  let named = |name| Table {
    name,
    ..Table::of(name, &[("id", "i64"), ("body", "text")])
  };
  let mut view = named("shown");
  view.is_view = true;
  let checks = schema(&sections(&[&named("album"), &issue(), &view]));
  let checks = checks.check_text(Sqlite).unwrap();
  // the issue names a project
  assert_eq!(checks.iter().len(), 4);
  let db = database(ISSUE);
  let told: Vec<_> = checks
    .iter()
    .map(|sql| {
      let mut statement = db.prepare(sql).unwrap();
      let rows = statement.query_map([], |row| Ok([row.get(0)?, row.get(1)?]));
      let rows: Result<Vec<[String; 2]>, _> = rows.unwrap().collect();
      rows.unwrap()
    })
    .collect();
  let gone = |name: &str, what: &str| vec![[name.to_string(), what.to_string()]];
  assert_eq!(
    told,
    [
      gone("album", "table"),
      vec![],
      vec![],
      gone("shown", "view")
    ]
  );
  let none = "cribble-schema 1\n".parse::<Schema>().unwrap();
  assert_eq!(none.check_text(Sqlite).unwrap().iter().len(), 0)
}

/// The statement of this table.
fn statement(table: &Table) -> String {
  let sections = sections(&[table]);
  let checks = schema(&sections).check_text(Sqlite).unwrap();
  let is_it = |place: &Place| *place == (table.part, table.name);
  let place = sections.keys().position(is_it).unwrap();
  checks.iter().nth(place).unwrap().into()
}

/// The rows of a statement.
fn rows(db: &Connection, sql: &str) -> Vec<[String; 5]> {
  let mut statement = db.prepare(sql).unwrap_or_else(|why| panic!("{why}\n{sql}"));
  let columns: Vec<_> = statement.column_names().collect();
  assert_eq!(columns, ["table", "what", "name", "wanted", "found"]);
  let rows = statement.query_map([], |row| {
    let [table, what, name] = [row.get(0)?, row.get(1)?, row.get(2)?];
    Ok([table, what, name, row.get(3)?, row.get(4)?])
  });
  let rows: Result<_, _> = rows.unwrap().collect();
  rows.unwrap()
}

/// What the statement of this table tells: all of a row but the table.
fn told(db: &Connection, table: &Table) -> Vec<[String; 4]> {
  let rows = rows(db, &statement(table)).into_iter();
  let rows = rows.map(|[place, what, name, wanted, found]| {
    assert_eq!(place, table.shown());
    [what, name, wanted, found]
  });
  rows.collect()
}

fn run(db: &Connection, sql: &str) {
  let done = db.execute_batch(sql);
  done.unwrap_or_else(|why| panic!("{why}\n{sql}"))
}

fn database(sql: &str) -> Connection {
  let db = Connection::open_in_memory().unwrap();
  run(&db, "ATTACH ':memory:' AS talk");
  run(&db, sql);
  db
}

/// Tables of every kind, laid out in every way, and then changed at some places: a second reading
/// finds the same differences, and none where nothing was changed.
#[test]
fn a_second_reading_finds_the_same() {
  let (mut dice, mut seen) = (Dice(1), BTreeMap::new());
  for n in 0..3_000 {
    let table = Table::any(&mut dice);
    let mut layout = Layout::of(&table, &mut dice);
    assert_eq!(layout.differs(&table), BTreeSet::new());
    for _ in 0..n % 4 {
      layout.change(&mut dice)
    }
    let sql = layout.sql(&table, &mut dice);
    let rows = told(&database(&sql), &table);
    let rows = rows.iter().map(|[what, name, ..]| (&**what, name.clone()));
    let rows: BTreeSet<_> = rows.collect();
    assert_eq!(rows, layout.differs(&table), "{sql}\n{}", table.text());
    for (what, _) in layout.differs(&table) {
      *seen.entry(what).or_insert(0) += 1
    }
  }
  let all: Vec<_> = seen.keys().copied().collect();
  let words = [
    "check",
    "column",
    "index",
    "key",
    "null",
    "reference",
    "setting",
    "type",
    "unique",
    "values",
  ];
  assert_eq!(all, words);
  assert!(seen.values().all(|times| *times > 10), "{seen:?}")
}

/// A table with one thing of each kind that can be wanted.
fn issue() -> Table {
  let columns = [
    ("id", "i64"),
    ("project", "blob(16)"),
    ("seen", "unix-ms null"),
    ("title", "text null"),
    ("weight", "f64 null"),
    ("cents", "coefficient(2) null"),
    ("place", "i64 null"),
    ("state", "text enum"),
  ];
  let mut table = Table::of("issue", &columns);
  let [cents, place, project, seen, state, title] =
    ["cents", "place", "project", "seen", "state", "title"].map(|name| table.column(name));
  table.columns[cents].unchecked = true;
  table.columns[state].values_checked = true;
  table.uniques.push((vec![title], vec![]));
  table.uniques.push((vec![project], vec![(place, false)]));
  let id = table.key[0];
  table
    .indexes
    .push((vec![project], vec![(seen, true), (id, true)]));
  table.references.push(Reference {
    names: vec![project],
    to: "project",
    its: vec!["id"],
    enforced: true,
  });
  table
}

/// A database that has it, as somebody wrote it.
const ISSUE: &str = r#"
PRAGMA foreign_keys = on;
CREATE TABLE project (id INT NOT NULL PRIMARY KEY);
CREATE TABLE Issue (
  id INTEGER PRIMARY KEY,
  project BLOB NOT NULL REFERENCES project
    constraint "cribble project blob(16)"
    check ( typeof("project") in ('blob','null') and length("project") = 16 ),
  seen INTEGER CONSTRAINT "cribble seen unix-ms" CHECK (typeof("seen") IN ('integer', 'null')),
  Title TEXT UNIQUE, weight REAL, cents INTEGER, more ANY, place INTEGER,
  state TEXT NOT NULL CONSTRAINT "cribble-values state" CHECK (
    typeof("state") IN ('text', 'null') AND "state" COLLATE BINARY IN ('In review', 'done', 'it''s')
  ),
  UNIQUE (place, project)
);
CREATE INDEX b ON issue (project, place);
CREATE INDEX a ON issue (project, seen);
"#;

/// Each kind of difference, with all that is told of it.
#[test]
fn what_is_told() {
  let seen = r#"CONSTRAINT "cribble seen unix-ms" CHECK (typeof("seen") IN ('integer', 'null'))"#;
  let state = "CONSTRAINT \"cribble-values state\" CHECK (typeof(\"state\") IN ('text', 'null') \
               AND \"state\" COLLATE BINARY IN ('In review', 'done', 'it''s'))";
  let index = "(\"project\", \"seen\" DESC, \"id\" DESC)";
  let reference = "FOREIGN KEY (\"project\") REFERENCES \"project\" (\"id\")";
  let cases: &[(&str, &str, &[[&str; 4]])] = &[
    ("weight REAL, ", "", &[["column", "weight", "REAL", "none"]]),
    ("Title TEXT UNIQUE", "Title VARCHAR(80) UNIQUE", &[]),
    (
      "Title TEXT",
      "Title INT",
      &[["type", "title", "TEXT", "INT"]],
    ),
    (
      "weight REAL",
      "weight REAL NOT NULL",
      &[["null", "weight", "NULL", "NOT NULL"]],
    ),
    (
      "BLOB NOT NULL",
      "BLOB",
      &[["null", "project", "NOT NULL", "NULL"]],
    ),
    (seen, "", &[["check", "seen", seen, "none"]]),
    (
      "\"cribble seen unix-ms\"",
      "\"cribble seen unix-s\"",
      &[["check", "seen", seen, "CONSTRAINT \"cribble seen unix-s\""]],
    ),
    // the right one does not make up for it
    (
      seen,
      &format!("{seen} CONSTRAINT \"Cribble Seen unix-s\" CHECK (1)"),
      &[["check", "seen", seen, "CONSTRAINT \"cribble seen unix-s\""]],
    ),
    (
      "IN ('integer', 'null')",
      "= 'integer'",
      &[["check", "seen", seen, "the name, over another condition"]],
    ),
    (
      "\"cribble seen unix-ms\"",
      "\"cribble saw unix-ms\"",
      &[["check", "seen", seen, "the condition, under another name"]],
    ),
    (
      "weight REAL",
      "weight REAL CONSTRAINT \"cribble weight u64\" CHECK (1)",
      &[[
        "check",
        "weight",
        "none",
        "CONSTRAINT \"cribble weight u64\"",
      ]],
    ),
    (
      "cents INTEGER",
      "cents INTEGER CONSTRAINT \"cribble cents unix-s\" CHECK (1)",
      &[],
    ),
    (
      "'In review'",
      "'in review'",
      &[["values", "state", state, "the name, over another condition"]],
    ),
    (
      "'In review'",
      "'Inreview'",
      &[["values", "state", state, "the name, over another condition"]],
    ),
    (
      ", 'it''s'",
      "",
      &[["values", "state", state, "the name, over another condition"]],
    ),
    // that the right name stands beside the check does not help it
    (
      "'done', 'it''s')\n  )",
      "'Done', 'it''s')\n  ) DEFAULT 'done'",
      &[["values", "state", state, "the name, over another condition"]],
    ),
    (
      "id INTEGER PRIMARY KEY",
      "id INTEGER NOT NULL",
      &[
        ["key", "id", "PRIMARY KEY (\"id\")", "none"],
        // nothing that ends with the rowid ends with the key now
        ["index", "project, seen desc, id desc", index, "none"],
      ],
    ),
    (
      "Title TEXT UNIQUE",
      "Title TEXT",
      &[["unique", "title", "UNIQUE (\"title\")", "none"]],
    ),
    (
      "Title TEXT UNIQUE",
      "Title TEXT COLLATE nocase UNIQUE",
      &[["unique", "title", "UNIQUE (\"title\")", "none"]],
    ),
    (
      "(place, project)",
      "(place, project, id)",
      &[[
        "unique",
        "project, place",
        "UNIQUE (\"project\", \"place\")",
        "none",
      ]],
    ),
    // two that do it together, and one that does it alone
    (
      "CREATE INDEX b ON issue (project, place)",
      "",
      &[[
        "index",
        "project, place",
        "(\"project\", \"place\")",
        "none",
      ]],
    ),
    (
      "(place, project)\n);\nCREATE INDEX b ON issue (project, place)",
      "(project, place)\n)",
      &[],
    ),
    // what makes the one makes the other
    (
      "(place, project)\n);\nCREATE INDEX b ON issue (project, place)",
      "(place)\n)",
      &[[
        "unique",
        "project, place",
        "UNIQUE (\"project\", \"place\")",
        "none",
      ]],
    ),
    (
      "(project, seen)",
      "(project, seen DESC)",
      &[["index", "project, seen desc, id desc", index, "none"]],
    ),
    (
      "(project, seen)",
      "(project, seen DESC, id DESC, title)",
      &[],
    ),
    (
      "(project, seen)",
      "(project, seen) WHERE seen > 0",
      &[["index", "project, seen desc, id desc", index, "none"]],
    ),
    (
      "REFERENCES project",
      "",
      &[["reference", "project", reference, "none"]],
    ),
    (
      "foreign_keys = on",
      "foreign_keys = off",
      &[["setting", "foreign_keys", "on", "off"]],
    ),
    (
      "PRAGMA foreign_keys",
      "PRAGMA encoding = 'UTF-16le'; PRAGMA foreign_keys",
      &[["setting", "encoding", "UTF-8", "UTF-16le"]],
    ),
  ];
  let table = issue();
  assert_eq!(told(&database(ISSUE), &table), [[""; 4]; 0]);
  for (from, to, rows) in cases {
    assert_eq!(ISSUE.matches(from).count(), 1, "{from}");
    // the text has to be set before anything is attached
    let db = Connection::open_in_memory().unwrap();
    run(&db, &ISSUE.replace(from, to));
    assert_eq!(told(&db, &table), *rows, "{from} -> {to}");
  }
}

/// The values of an enum count in the check that has them, and not in that of another column.
#[test]
fn two_columns_of_one_enum() {
  let mut table = Table::of(
    "t",
    &[("id", "i64"), ("a", "text enum"), ("b", "text enum")],
  );
  for name in ["a", "b"] {
    let place = table.column(name);
    table.columns[place].values_checked = true
  }
  let column = |name: &str, values: &str| {
    format!(
      "{name} TEXT NOT NULL CONSTRAINT \"cribble-values {name}\" CHECK (
         typeof(\"{name}\") IN ('text', 'null') AND \"{name}\" COLLATE BINARY IN ({values}))"
    )
  };
  let right = "'In review', 'done', 'it''s'";
  let cases: [(_, _, &[&str]); 7] = [
    (right, right, &[]),
    (right, "'In review','done',\n'it''s' ", &[]),
    (right, "'In review', 'Done', 'it''s'", &["b"]),
    ("'In review', 'DONE', 'it''s'", right, &["a"]),
    (right, "'Inreview', 'done', 'it''s'", &["b"]),
    ("'In review', 'do ne', 'it''s'", right, &["a"]),
    (
      "'In review', 'done'",
      "'done', 'In review', 'it''s'",
      &["a", "b"],
    ),
  ];
  for (a, b, names) in cases {
    let columns = [column("a", a), column("b", b)].join(", ");
    let db = database(&format!(
      "CREATE TABLE t (id INTEGER PRIMARY KEY, {columns})"
    ));
    let rows = told(&db, &table);
    let rows: Vec<_> = rows
      .iter()
      .map(|[what, name, ..]| [&**what, name])
      .collect();
    let expected: Vec<_> = names.iter().map(|name| ["values", name]).collect();
    assert_eq!(rows, expected, "{columns}")
  }
}

/// In quotes a comma can stand between two values as well as be one.
#[test]
fn a_value_that_is_a_comma() {
  let text = "\
cribble-schema 1
table t
  entity T
  column c member c storage text enum not-null values-checked
    value \"#\"
    value \",\"
  key (c)
";
  let checks = text.parse::<Schema>().unwrap().check_text(Sqlite).unwrap();
  let cases = [
    ("'#', ','", 0),
    ("'#',','", 0),
    ("'#' , ','", 0),
    ("'#', ';'", 1),
    ("'#'", 1),
  ];
  for (values, len) in cases {
    let db = database(&format!(
      "CREATE TABLE t (c TEXT NOT NULL PRIMARY KEY CONSTRAINT \"cribble-values c\" CHECK (
         typeof(\"c\") IN ('text', 'null') AND \"c\" COLLATE BINARY IN ({values})))"
    ));
    let rows = rows(&db, checks.iter().next().unwrap());
    assert_eq!(rows.len(), len, "{values}: {rows:?}")
  }
}

/// A reference has a key at its other end, with as many columns as it names itself. Where SQLite
/// finds none, there is none.
#[test]
fn what_is_no_key_for_a_reference() {
  let mut table = Table::of("t", &[("id", "i64"), ("x", "i64")]);
  let x = table.column("x");
  table.uniques.push((vec![x], vec![]));
  table.references.push(Reference {
    names: vec![x],
    to: "p",
    its: vec!["a"],
    enforced: true,
  });
  let right = "
    CREATE TABLE p (a INTEGER UNIQUE, b INTEGER, PRIMARY KEY (a));
    CREATE TABLE t (id INTEGER PRIMARY KEY, x INTEGER NOT NULL, UNIQUE (x),
      FOREIGN KEY (x) REFERENCES p);
    CREATE TABLE beside (x REFERENCES t (x));
    PRAGMA foreign_keys = on";
  let cases = [
    ("PRIMARY KEY (a)", "PRIMARY KEY (a)", None),
    ("PRIMARY KEY (a)", "PRIMARY KEY (a, b)", Some("reference")),
    (
      "(x) REFERENCES p",
      "(x, x) REFERENCES p (a, a)",
      Some("reference"),
    ),
    ("UNIQUE (x)", "UNIQUE (x, x)", Some("unique")),
  ];
  for (from, to, lacks) in cases {
    assert_eq!(right.matches(from).count(), 1, "{from}");
    let db = database(&right.replace(from, to));
    let rows = told(&db, &table);
    let rows: Vec<_> = rows.iter().map(|[what, ..]| &**what).collect();
    assert_eq!(rows, Vec::from_iter(lacks), "{to}");
    let written = db.execute_batch(
      "INSERT INTO p VALUES (1, 1); INSERT INTO t VALUES (1, 1); INSERT INTO beside VALUES (1)",
    );
    let why = written.map_or_else(|why| why.to_string(), |()| String::new());
    let is_found = !why.contains("foreign key mismatch");
    assert_eq!(is_found, lacks.is_none(), "{to}: {why}")
  }
}

/// What is told where a table is another kind of thing, lies elsewhere, or has names that are hard
/// to read.
#[test]
fn odd_places() {
  let view = |columns: &[(&'static str, &str)]| {
    let mut view = Table::of("v", columns);
    view.is_view = true;
    view
  };
  let none: &[[&str; 4]] = &[];
  let shown = view(&[("a", "u64"), ("b", "unix-ms"), ("z", "text")]);
  let gone = [["view", "v", "something to read", "none"]];
  assert_eq!(told(&database(""), &shown), gone);
  let db = database(
    "CREATE TABLE c (a BLOB, b INTEGER, z TEXT);
     CREATE VIEW v AS SELECT a, b, z FROM c UNION ALL SELECT a, max(b), lower(z) FROM c",
  );
  assert_eq!(told(&db, &shown), none);
  run(
    &db,
    "DROP VIEW v; CREATE VIEW v AS SELECT b AS a, z AS b FROM c",
  );
  let rows = [
    ["column", "z", "TEXT", "none"],
    ["type", "a", "BLOB", "INTEGER"],
    ["type", "b", "INTEGER", "TEXT"],
  ];
  assert_eq!(told(&db, &shown), rows);
  // what is read can as well be a table
  run(&db, "DROP VIEW v; CREATE TABLE v (a BLOB, b, z CHAR(9))");
  assert_eq!(told(&db, &shown), none);
  // over something that is gone it has no columns to tell of
  run(
    &db,
    "DROP TABLE v; CREATE VIEW v AS SELECT a FROM c; DROP TABLE c",
  );
  let mut asked = db.prepare(&statement(&shown)).unwrap();
  let why = asked.query([]).unwrap().next().err().unwrap();
  assert!(why.to_string().contains("no such table: main.c"), "{why}");

  let two = Table {
    key: vec![0, 1],
    ..Table::of("c", &[("a", "i64"), ("b", "unix-s")])
  };
  let b = r#"NOT NULL CONSTRAINT "cribble b unix-s" CHECK (typeof("b") IN ('integer', 'null'))"#;
  let whole = format!(r#"("a" INTEGER NOT NULL, "b" INTEGER {b}, PRIMARY KEY ("a", "b"))"#);
  let gone = [["table", "c", &whole, "none"]];
  assert_eq!(told(&database(""), &two), gone);
  // of a view in its place no more is told, whatever that is over
  let gone = [["table", "c", &whole, "a view"]];
  let view = "CREATE TABLE beneath (a); CREATE VIEW c AS SELECT a FROM beneath";
  assert_eq!(told(&database(view), &two), gone);
  let view = format!("{view}; DROP TABLE beneath");
  assert_eq!(told(&database(&view), &two), gone);
  // nor is a setting, where there is nothing that needs it
  let empty = Connection::open_in_memory().unwrap();
  run(
    &empty,
    "PRAGMA encoding = 'UTF-16le'; PRAGMA foreign_keys = off",
  );
  let rows = told(&empty, &issue());
  assert_eq!((rows.len(), &*rows[0][0]), (1, "table"));
  // the key in another order keeps the rows apart, and does not give a page its order
  let turned = format!("CREATE TABLE c (a INTEGER NOT NULL, b INTEGER {b}, PRIMARY KEY (b, a))");
  let db = database(&turned);
  assert_eq!(
    told(&db, &two),
    [["index", "a, b", r#"("a", "b")"#, "none"]]
  );
  run(&db, "CREATE INDEX i ON c (a, b)");
  assert_eq!(told(&db, &two), none);

  // the same name in another part of the database is another table
  let there = Table {
    part: Some("talk"),
    ..two.clone()
  };
  assert_eq!(told(&db, &there)[0][0], "table");
  run(&db, &turned.replace("c (", "talk.c ("));
  assert_eq!(told(&db, &there)[0][0], "index");
  // where that part is not attached no statement can look into it
  let alone = Connection::open_in_memory().unwrap();
  let why = alone.prepare(&statement(&there)).unwrap_err();
  assert!(
    why
      .to_string()
      .contains("no such table: talk.sqlite_schema"),
    "{why}"
  );
  // only a table that is STRICT has a type for all
  let text = Table::of("s", &[("a", "text")]);
  let any = "CREATE TABLE s (a ANY NOT NULL PRIMARY KEY)";
  assert_eq!(told(&database(&format!("{any} STRICT")), &text), none);
  let rows = [["type", "a", "TEXT", "ANY"]];
  assert_eq!(told(&database(any), &text), rows);
  let elsewhere = format!("{any}; {} STRICT", any.replace(" s ", " talk.s "));
  assert_eq!(told(&database(&elsewhere), &text), rows);

  // a new name for a column does not reach the names of its checks
  let seen =
    "CREATE TABLE t (id INTEGER PRIMARY KEY, saw INTEGER CONSTRAINT \"cribble saw unix-ms\"
     CHECK (typeof(\"saw\") IN ('integer', 'null')))";
  let db = database(&format!("{seen}; ALTER TABLE t RENAME COLUMN saw TO seen"));
  let renamed = Table::of("t", &[("id", "i64"), ("seen", "unix-ms null")]);
  let rows = told(&db, &renamed);
  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0][..2], ["check", "seen"]);
  assert_eq!(rows[0][3], "the condition, under another name");

  // of a name that a check cannot bear its hash says which one is meant
  let hashed = Table::of("t", &[("id", "i64"), ("taken at", "unix-ms null")]);
  let wrong = "CREATE TABLE t (id INTEGER PRIMARY KEY, \"taken at\" INTEGER
     CONSTRAINT \"cribble taken_at~0ae054bd unix-s\" CHECK (1))";
  let rows = told(&database(wrong), &hashed);
  assert_eq!(rows.len(), 1);
  assert_eq!(rows[0][3], "CONSTRAINT \"cribble …~0ae054bd unix-s\"");
}

/// Of two forms that are not the same, a column of the one is never taken for one of the other.
#[test]
fn no_form_is_taken_for_another() {
  let mut dice = Dice(5);
  for there in &KINDS {
    let of = |kind: &wanted::Kind| Table::of("t", &[("id", "i64"), ("seen", kind.words)]);
    let layout = Layout::of(&of(there), &mut dice).plain(&of(there));
    let db = database(&layout.sql(&of(there), &mut dice));
    for wanted in &KINDS {
      let told = told(&db, &of(wanted));
      let is_one = there.storage() == wanted.storage();
      let both = (there.words, wanted.words);
      assert_eq!(told.is_empty(), is_one, "{both:?}: {told:?}")
    }
  }
}

/// What is wanted can be run as it stands: the tables, and when they are there their indexes.
#[test]
fn what_is_wanted_makes_it_so() {
  let mut dice = Dice(3);
  let far: String = layout::FAR
    .iter()
    .map(|(name, _)| format!("CREATE TABLE talk.{} (a, \"b c\");", quoted(name)))
    .collect();
  for _ in 0..1_000 {
    let table = Table {
      is_view: false,
      ..Table::any(&mut dice)
    };
    let part = table.part.map(|part| quoted(part) + ".");
    let (part, name) = (part.unwrap_or_default(), quoted(table.name));
    let db = database(&far);
    run(&db, "PRAGMA foreign_keys = on");
    let rows = told(&db, &table);
    let [[what, _, wanted, _]] = &rows[..] else {
      panic!("{rows:?}")
    };
    assert_eq!(what, "table");
    run(&db, &format!("CREATE TABLE {part}{name} {wanted}"));
    for (n, [what, _, wanted, found]) in told(&db, &table).iter().enumerate() {
      assert_eq!([what, found], ["index", "none"]);
      run(&db, &format!("CREATE INDEX {part}i{n} ON {name} {wanted}"))
    }
    assert_eq!(told(&db, &table), [[""; 4]; 0]);

    // and so can what is wanted of one column
    let column = &table.columns[dice.roll(table.columns.len())];
    let mut alone = Table::of("alone", &[("x", "i64"), (column.name, column.kind.words)]);
    let place = alone.column(column.name);
    alone.columns[place] = column.clone();
    run(&db, "CREATE TABLE alone (x INTEGER PRIMARY KEY)");
    let rows = told(&db, &alone);
    let [[what, _, wanted, _]] = &rows[..] else {
      panic!("{rows:?}")
    };
    assert_eq!(what, "column");
    let column = quoted(column.name);
    run(
      &db,
      &format!("ALTER TABLE alone ADD COLUMN {column} {wanted}"),
    );
    assert_eq!(told(&db, &alone), [[""; 4]; 0])
  }
}

/// Makes what a schema wants, and tells what is wanted still: the table, and the kind.
fn made(text: &str) -> Vec<String> {
  let schema = format!("cribble-schema 1\n{text}").parse::<Schema>();
  let schema = schema.unwrap_or_else(|why| panic!("{why}\n{text}"));
  let checks = schema.check_text(Sqlite).unwrap();
  let db = database("PRAGMA foreign_keys = on");
  let all = || checks.iter().flat_map(|sql| rows(&db, sql));
  // one table can want an index that two of its uniques would have shared
  for _ in 0..2 {
    for (n, [table, what, _, wanted, _]) in all().enumerate() {
      match &*what {
        "table" => run(&db, &format!("CREATE TABLE {table} {wanted}")),
        "index" => run(&db, &format!("CREATE INDEX i{n} ON {table} {wanted}")),
        _ => {}
      }
    }
  }
  all()
    .map(|[table, what, ..]| format!("{table}: {what}"))
    .collect()
}

/// What no set of mappings asks for can be read all the same, for somebody may have written it by
/// hand. It has its statements, and what they want can be made, if a database can have it.
#[test]
fn what_no_mapping_asks_for() {
  let cases: &[(&str, &[&str])] = &[
    // references to what is no key, is stored in another way, or is a view
    (
      "\
table a
  entity A
  column x member x storage i64 not-null
  key (x)
  reference (x) to b (y) enforced
  reference (x) to b (z) enforced
  reference (x) to seen (x) enforced
table b
  entity B
  column id member id storage i64 not-null
  column y member y storage i64 null
  column z member z storage blob(16) not-null
  key (id)
view seen
  entity S
  column x member x storage i64 not-null
",
      &["seen: view"],
    ),
    // one that leads into another part of the database, where none can
    (
      "\
table a
  entity A
  column x member x storage i64 not-null
  key (x)
  reference (x) to talk.far (id) enforced
table talk.far
  entity F
  column id member id storage i64 not-null
  key (id)
",
      &["a: reference"],
    ),
    // a list among the rows of an entity, of which nothing keeps two elements from one place, and an
    // order of rows that no element is read in
    (
      "\
table a
  entity A
  elements of T member xs list
  column id member id storage i64 not-null
  column place position storage i64 null
  column t_id parent id storage i64 null
  column x element x storage i64 null
  column y member y storage i64 not-null
  key (id)
  unique (y) by (id desc)
",
      &[],
    ),
    // lists whose places are in no key, or nowhere
    (
      "\
table xs
  elements of T member xs list
  column place position storage i64 not-null
  column t_id parent id storage i64 not-null
  column value value storage i64 not-null
  key (t_id)
table ys
  elements of T member ys list
  column t_id parent id storage i64 not-null
  column value value storage i64 not-null
  key (t_id)
",
      &[],
    ),
    // uniques over the same columns, two of which SQLite takes for one, and an index without the key
    (
      "\
table a
  entity A
  column x member x storage i64 not-null
  column y member y storage i64 null
  column z member z storage i64 not-null
  key (z)
  unique (x) by (y nulls last, z desc)
  unique (x) by (y nulls last, z)
  unique (x, y)
  unique (y, x)
  index (z) by (x)
",
      &[],
    ),
    // two columns for one member, which lies deeper than any, and an enum without a value
    (
      "\
table a
  entity A
  column x member a.b.c.d.e.f.g.h.i storage i64 not-null
  column y member a.b.c.d.e.f.g.h.i storage i64 not-null
  column z member z storage text enum null values-checked
  key (x)
",
      &[],
    ),
  ];
  for (text, left) in cases {
    assert_eq!(made(text), *left, "{text}")
  }
}

/// Whatever is said of a column, if it can be read, the column can be made, and is right then.
#[test]
fn each_column_that_is_read() {
  let holds = [
    "",
    " holds u32",
    " holds u63",
    " holds u64",
    " holds i0",
    " holds i64",
    " holds flags(7)",
    " holds decimal(2)",
    " holds decimal(9,2)",
    " holds decimal(18,2)",
    " holds decimal(19,2)",
    " holds decimal(20,8)",
    " holds decimal(40,8)",
  ];
  let forms = KINDS.iter().map(|kind| kind.storage().to_string());
  let mut read = 0;
  for storage in forms.collect::<BTreeSet<_>>() {
    for n in 0..holds.len() * 3 * 5 * 4 {
      let length = ["", " max 4", " length 4"][n % 3];
      let (values, all) = [
        ("", ""),
        (" enum", ""),
        (" enum", "    value a\n    value b\n"),
        (" enum", "    value a 1\n    value b 2\n"),
        (" enum open", ""),
      ][n / 3 % 5];
      let checks = [
        "",
        " unchecked",
        " values-checked",
        " unchecked values-checked",
      ];
      let (holds, checks) = (holds[n / 60], checks[n / 15 % 4]);
      let words = format!("{storage}{holds}{length}{values} null{checks}\n{all}");
      let text = format!(
        "table t\n  entity T\n  column c member c storage {words}  column id member id storage i64 \
         not-null\n  key (id)\n"
      );
      if format!("cribble-schema 1\n{text}")
        .parse::<Schema>()
        .is_ok()
      {
        assert_eq!(made(&text), [""; 0], "{text}");
        read += 1
      }
    }
  }
  assert!(read > 100, "{read}")
}

/// A text with a word or two in another place, twice, or gone. The lines of one kind stand by their
/// letters again.
fn changed(text: &str, dice: &mut Dice) -> String {
  // each word, and behind it what stands before the next
  let mut pieces: Vec<String> = Vec::new();
  let (mut is_word, mut is_quoted) = (false, false);
  for c in text.chars() {
    let was_word = is_word;
    is_word = is_quoted || c == '"' || c == '_' || c.is_alphanumeric();
    is_quoted ^= c == '"';
    match pieces.last_mut() {
      Some(last) if is_word == was_word => last.push(c),
      _ => pieces.push(c.into()),
    }
  }
  for _ in 0..1 + dice.roll(2) {
    let words = pieces.len() / 2;
    let one = 2 * dice.roll(words);
    let near = (one + 2 + 2 * dice.roll(12)) % (2 * words);
    match dice.roll(4) {
      0 => pieces.swap(one, near),
      1 => pieces[one] = pieces[near].clone(),
      2 => drop(pieces.drain(one..one + 2)),
      _ => {
        let both = pieces[near..near + 2].to_vec();
        drop(pieces.splice(one..one, both))
      }
    }
  }
  let text = pieces.concat();
  let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
  let kind = |line: &str| line.split(' ').nth(2).map(String::from);
  for lines in lines.chunk_by_mut(|a, b| kind(a) == kind(b)) {
    if let Some("unique" | "index" | "reference") = kind(lines[0]).as_deref() {
      lines.sort()
    }
  }
  lines.concat()
}

/// A schema that was changed anywhere beneath its tables: if it can be read, its statements run.
#[test]
fn what_is_read_has_statements() {
  let (mut dice, mut read) = (Dice(17), 0);
  for _ in 0..30_000 {
    let table = Table::any(&mut dice);
    let whole: String = sections(&[&table]).into_values().collect();
    let text = changed(&whole, &mut dice);
    // another part of the database would have to be attached
    let tables = |text| str::lines(text).filter(|line| !line.starts_with(' '));
    if text == whole || !tables(&whole).eq(tables(&text)) {
      continue;
    }
    let text = format!("cribble-schema 1\n{text}");
    let Ok(schema) = text.parse::<Schema>() else {
      continue;
    };
    let checks = schema.check_text(Sqlite);
    let checks = checks.unwrap_or_else(|why| panic!("{why}\n{text}"));
    let layout = Layout::of(&table, &mut dice);
    let db = database(&layout.sql(&table, &mut dice));
    checks.iter().for_each(|sql| drop(rows(&db, sql)));
    read += 1
  }
  assert!(read > 300, "{read}")
}

/// An index is told as missing exactly where SQLite would look at more rows than it has to, or sort
/// them.
#[test]
fn the_planner_agrees() {
  let of = ["a", "b", "c", "id"];
  let mut table = Table::of("t", &["id", "a", "b", "c"].map(|name| (name, "i64")));
  let (mut dice, mut served) = (Dice(11), 0);
  for _ in 0..3_000 {
    let end = dice.pick(&["", " WITHOUT ROWID"]);
    let numbers = "a INTEGER NOT NULL, b INTEGER NOT NULL, c INTEGER NOT NULL";
    let db = database(&format!(
      "CREATE TABLE t (id INTEGER NOT NULL PRIMARY KEY, {numbers}, body TEXT){end}"
    ));
    for n in 0..=dice.roll(2) {
      let parts = dice.some(5, 1, 4);
      let parts = parts.iter().map(|n| {
        let part = ["a", "b", "c", "id", "abs(a)"][*n];
        format!("{part}{}", dice.pick(&["", " DESC"]))
      });
      let parts = parts.collect::<Vec<_>>().join(", ");
      run(&db, &format!("CREATE INDEX i{n} ON t ({parts})"))
    }
    let mut pins = dice.some(3, 1, 3);
    let order = pins.split_off(1 + dice.roll(pins.len()));
    let mut order: Vec<_> = order.iter().map(|n| (*n, dice.is_one_of(2))).collect();
    let falls = order.last().map_or(dice.is_one_of(2), |(_, falls)| *falls);
    order.push((3, falls));
    let wheres: Vec<_> = pins.iter().map(|n| format!("{} = 1", of[*n])).collect();
    let keys = order.iter().map(|(n, falls)| {
      let falls = if *falls { " DESC" } else { "" };
      format!("{}{falls}", of[*n])
    });
    let sql = format!(
      "EXPLAIN QUERY PLAN SELECT * FROM t WHERE {} ORDER BY {} LIMIT 5",
      wheres.join(" AND "),
      keys.collect::<Vec<_>>().join(", ")
    );
    let mut plan = db.prepare(&sql).unwrap();
    let plan = plan.query_map([], |row| row.get::<_, String>(3)).unwrap();
    let plan: String = plan.map(Result::unwrap).collect();
    let is_pinned = |n: &usize| plan.contains(&format!("{}=?", of[*n]));
    let serves = pins.iter().all(is_pinned) && !plan.contains("TEMP B-TREE");
    table.indexes = vec![(pins, order)];
    let told = told(&db, &table);
    assert_eq!(told.is_empty(), serves, "{sql}: {plan}; {told:?}");
    served += u32::from(serves)
  }
  assert!(served > 100, "{served}")
}

/// Nothing is bound, nothing is written, and a table may be wide.
#[test]
fn it_only_reads() {
  let names: Vec<&str> = (0..200).map(|n| &*format!("c{n:03}").leak()).collect();
  let columns: Vec<_> = names.iter().map(|name| (*name, "unix-ms")).collect();
  let mut wide = Table::of("wide", &columns);
  wide.indexes = (1..100)
    .map(|n| (vec![n], vec![(n + 1, true), (0, true)]))
    .collect();
  let db = database("PRAGMA foreign_keys = on");
  let make = told(&db, &wide);
  run(&db, &format!("CREATE TABLE wide {}", make[0][2]));
  let rows = told(&db, &wide);
  assert_eq!(rows.len(), 99);
  for (n, [_, _, wanted, _]) in rows.iter().enumerate() {
    run(&db, &format!("CREATE INDEX w{n} ON wide {wanted}"))
  }
  run(&db, "PRAGMA query_only = on");
  assert_eq!(told(&db, &wide), [[""; 4]; 0]);
  let sql = statement(&wide);
  let statement = db.prepare(&sql).unwrap();
  assert!(statement.readonly());
  assert_eq!(statement.parameter_count(), 0)
}

/// An amount of nine digits, two of them behind the point.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cents(i32);

impl Scalar for Cents {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;

  const HOLDS: Holds = Holds::decimal(9, 2);

  fn lower(v: &Self) -> Number<'_> {
    Number::int(v.0.into()).over(2)
  }
}

impl Borrows<Self> for Cents {
  fn lower_borrowed(v: &Self) -> Number<'_> {
    Self::lower(v)
  }

  fn storable_borrowed(v: &Self) -> Result<(), Unstorable> {
    Self::storable(v)
  }
}

impl<A> LiftIn<A> for Cents {
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<Self, BadValue> {
    i32::lift_in(v, alloc).map(Self)
  }
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(flags(READ = 1, WRITE = 2, ADMIN = 0x40))]
struct Rights(u8);

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(store = number)]
enum State {
  #[cribble(number = 1)]
  Todo,
  #[cribble(number = 2)]
  Done,
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
enum Colour {
  DarkBlue,
  Red,
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Thing {
  #[cribble(key)]
  id: i64,
  byte: Option<u8>,
  short: Option<i16>,
  long: Option<u64>,
  even: Option<u32>,
  wide: Option<i32>,
  wider: Option<u64>,
  rights: Option<Rights>,
  state: Option<State>,
  colour: Option<Colour>,
  #[cribble(max = 4)]
  label: Option<String>,
  price: Option<Cents>,
  amount: Option<Cents>,
}

/// A table that is made as it is wanted takes what cribble writes of each type, to both of its ends,
/// and nothing beyond them.
#[test]
fn a_type_is_held_to_its_ends() {
  const THINGS: Name<Thing> = Name::new("thing");
  let things = cribble_sql::Table::new(THINGS)
    .stored(Thing::EVEN, Storage::unsigned(64))
    .stored(Thing::WIDE, Storage::signed(65))
    .stored(Thing::WIDER, Storage::signed(65))
    .stored(Thing::PRICE, Storage::coefficient(2))
    .stored(Thing::AMOUNT, Storage::decimal(20, 2))
    .values_checked(Thing::BYTE)
    .values_checked(Thing::SHORT)
    .values_checked(Thing::LONG)
    .values_checked(Thing::EVEN)
    .values_checked(Thing::WIDE)
    .values_checked(Thing::WIDER)
    .values_checked(Thing::RIGHTS)
    .values_checked(Thing::STATE)
    .values_checked(Thing::COLOUR)
    .values_checked(Thing::LABEL)
    .values_checked(Thing::PRICE)
    .values_checked(Thing::AMOUNT);
  let tables = Tables::builder(Sqlite).with(things).build();
  let tables = tables.unwrap_or_else(|faults| panic!("{faults}"));
  let checks = tables.needs(&Settings::new()).unwrap();
  let checks = checks.check_text(Sqlite).unwrap();
  let db = Connection::open_in_memory().unwrap();
  let sql = checks.iter().next().unwrap();
  let wanted: String = db.query_row(sql, [], |row| row.get(3)).unwrap();
  run(
    &db,
    &format!("CREATE TABLE thing {wanted}; INSERT INTO thing (id) VALUES (1)"),
  );
  assert!(!db.prepare(sql).unwrap().exists([]).unwrap());

  let put = |column: &str, cell: &Value| {
    let sql = format!("UPDATE thing SET {column} = ?");
    db.execute(&sql, params![cell])
      .map_err(|why| why.to_string())
  };
  let refused = |column: &str, cell: &Value| {
    let why = put(column, cell).unwrap_err();
    let by = match (column, cell) {
      // 2^64 is no number of the form either, and its check stands before that of the values
      ("wider", Value::Blob(cell)) if cell[0] == 0x81 => "cribble wider i65",
      _ => &format!("cribble-values {column}"),
    };
    assert_eq!(why, format!("CHECK constraint failed: {by}"), "{cell:?}")
  };
  macro_rules! ends {
    ($($MEMBER:ident $column:literal: $($end:expr),*;)*) => {
      [$(($column, vec![$({
        let cell = tables.encode(THINGS, Thing::$MEMBER, Some($end)).unwrap();
        match cell.param() {
          Param::I64(v) => Value::Integer(v),
          Param::Text(v) => Value::Text(v.into()),
          Param::Bytes(v) => Value::Blob(v.into()),
          _ => panic!("no such cell"),
        }
      }),*])),*]
    };
  }
  let ends = ends! {
    BYTE "byte": &0, &u8::MAX;
    SHORT "short": &i16::MIN, &i16::MAX;
    LONG "long": &0, &(i64::MAX as u64);
    EVEN "even": &0, &u32::MAX;
    WIDE "wide": &i32::MIN, &i32::MAX;
    WIDER "wider": &0, &u64::MAX;
    RIGHTS "rights": &Rights(0), &Rights(0x43);
    STATE "state": &State::Todo, &State::Done;
    PRICE "price": &Cents(-999_999_999), &Cents(999_999_999);
    AMOUNT "amount": &Cents(-999_999_999), &Cents(999_999_999);
  };
  for (column, ends) in &ends {
    for (cell, by) in ends.iter().zip([-1i128, 1]) {
      assert_eq!(put(column, cell), Ok(1), "{column} {cell:?}");
      let beyond = match cell {
        Value::Integer(i64::MAX) => continue,
        Value::Integer(v) => Value::Integer(v + by as i64),
        // the cells of one form are as long as each other, and go up as numbers do
        Value::Blob(cell) => {
          let number = cell.iter().fold(0, |n, b| n << 8 | i128::from(*b)) + by;
          Value::Blob(number.to_be_bytes()[16 - cell.len()..].into())
        }
        _ => panic!("no number"),
      };
      match beyond {
        // the least one of all has nothing beneath it
        Value::Blob(cell) if cell.iter().all(|b| *b == 0xff) => {}
        beyond => refused(column, &beyond),
      }
    }
  }
  let texts = ends! {
    COLOUR "colour": &Colour::Red, &Colour::DarkBlue;
    LABEL "label": "abcd", "éé", "";
  };
  for (column, cells) in &texts {
    for cell in cells {
      assert_eq!(put(column, cell), Ok(1), "{column} {cell:?}")
    }
  }
  for (column, cell) in [
    ("colour", "Red"),
    ("colour", "red "),
    ("colour", "green"),
    ("label", "abcde"),
    ("label", "ééa"),
  ] {
    refused(column, &Value::Text(cell.into()))
  }
}

/// `setting/encoding` is reported on a non-UTF-8 database only when the table or view has a `TEXT`
/// column.
#[test]
fn encoding_only_for_text_columns() {
  let db = Connection::open_in_memory().unwrap();
  run(
    &db,
    "PRAGMA encoding = 'UTF-16le';
     CREATE TABLE nums (id INTEGER PRIMARY KEY, n REAL NOT NULL);
     CREATE VIEW v_nums AS SELECT id, n FROM nums;
     CREATE TABLE notes (id INTEGER PRIMARY KEY, body TEXT NOT NULL);
     CREATE VIEW v_notes AS SELECT id, body FROM notes;",
  );
  let nums = Table::of("nums", &[("id", "i64"), ("n", "f64")]);
  assert_eq!(told(&db, &nums), [[""; 4]; 0]);

  let mut v_nums = Table::of("v_nums", &[("id", "i64"), ("n", "f64")]);
  v_nums.is_view = true;
  assert_eq!(told(&db, &v_nums), [[""; 4]; 0]);

  let mut v_notes = Table::of("v_notes", &[("id", "i64"), ("body", "text")]);
  v_notes.is_view = true;
  assert_eq!(
    told(&db, &v_notes),
    [["setting", "encoding", "UTF-8", "UTF-16le"]]
  );
}

/// The same on another SQLite, whose shell `CRIBBLE_SQLITE3` names: what cribble writes runs there
/// too, and tells the same.
#[test]
#[ignore = "it needs the shell of another SQLite"]
fn another_engine_finds_the_same() {
  let shell = env::var_os("CRIBBLE_SQLITE3").expect("CRIBBLE_SQLITE3 names the shell");
  let (mut dice, mut script) = (Dice(2), String::new());
  let mut expected = String::new();
  let ask = |table: &Table| {
    let sql = statement(table);
    format!("SELECT \"what\" || ' ' || \"name\" FROM ({sql});\n")
  };
  for n in 0..2_000 {
    let table = Table::any(&mut dice);
    let mut layout = Layout::of(&table, &mut dice);
    for _ in 0..n % 4 {
      layout.change(&mut dice)
    }
    let sql = layout.sql(&table, &mut dice);
    script += &format!(".open :memory:\nATTACH ':memory:' AS talk;\n{sql}");
    script += &format!("SELECT 'case {n}';\n{}", ask(&table));
    expected += &format!("case {n}\n");
    let rows: BTreeSet<_> = told(&database(&sql), &table)
      .into_iter()
      .map(|[what, name, ..]| format!("{what} {name}\n"))
      .collect();
    expected.extend(rows)
  }
  let path = env::temp_dir().join(format!("cribble-check-{}.sql", std::process::id()));
  fs::write(&path, script).unwrap();
  let run = Command::new(shell)
    .args(["-batch", "-bail", ":memory:"])
    .stdin(Stdio::from(fs::File::open(&path).unwrap()))
    .output()
    .unwrap();
  fs::remove_file(path).unwrap();
  let said = String::from_utf8(run.stdout).unwrap();
  assert_eq!(String::from_utf8_lossy(&run.stderr), "");
  // the rows of one case, by their letters
  let sorted = |all: &str| {
    let mut cases: Vec<BTreeSet<String>> = vec![];
    for line in all.lines() {
      if line.starts_with("case ") {
        cases.push(BTreeSet::new())
      }
      cases.last_mut().unwrap().insert(line.into());
    }
    cases
  };
  let (said, expected) = (sorted(&said), sorted(&expected));
  assert_eq!(said.len(), 2_000);
  for (said, expected) in said.iter().zip(&expected) {
    assert_eq!(said, expected)
  }
}
