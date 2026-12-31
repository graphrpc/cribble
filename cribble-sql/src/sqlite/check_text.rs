//! One statement for each table of a schema. It asks SQLite's own pragmas what is there, and gives a
//! row for each thing that is not as the schema wants it.
//!
//! What is wanted stands in it as rows of values. All else is one text for every table, and one for
//! every view.
use super::constraint::{CheckName, SHOWN, condition, hash, is_checked, values_condition};
use crate::{
  Storage,
  schema::line::{
    Column, Index, Key, Keys, Line, Lines, Names, Reference, Spelled, Table, sections,
  },
  text::{Doubled, Literal, Text, is_plain},
};
use core::fmt::{self, Write as _};
use cribble::{OutOfMemory, plan::Room};
use packvec::Utf8BytesMut;
use std::{alloc::Allocator, vec::Vec};

/// The statements behind one another, and where each of them ends.
pub(crate) type Statements<A> = (Utf8BytesMut<A>, Vec<usize, A>);

pub(crate) fn write<A: Allocator + Clone>(
  schema: &str,
  alloc: A,
) -> Result<Statements<A>, OutOfMemory> {
  let mut ends = Vec::new_in(alloc.clone());
  let mut out = Text::new_in(alloc.clone());
  for (table, lines) in sections(schema) {
    let mut statement = Statement {
      table,
      lines,
      name: Utf8BytesMut::new_in(alloc.clone()),
      out: &mut out,
      alloc: alloc.clone(),
    };
    statement.write().map_err(|_| OutOfMemory)?;
    ends.give(out.as_str()?.len())?
  }
  Ok((out.into_whole()?, ends))
}

/// The class in which SQLite keeps the cells of a form, which is the type of its column as well.
const fn class(form: Storage) -> &'static str {
  match form {
    Storage::Text | Storage::TextNumber => "TEXT",
    Storage::F64 => "REAL",
    Storage::Blob(_) | Storage::Ordered(_) | Storage::Decimal(_) => "BLOB",
    _ => "INTEGER",
  }
}

/// What a table has to have beside its columns.
#[derive(Clone, Copy)]
enum Want<'t> {
  /// Columns of which no two rows have the same.
  Only(&'static str, Index<'t>),
  /// The rows in an order, beneath the columns that a query holds to one value each.
  Order(Index<'t>),
  /// A reference that is enforced.
  Reference(Reference<'t>),
}

/// One of its columns.
struct Part<'t> {
  name: Spelled<'t>,
  /// Whether an order falls there. `None`: it has no order.
  falls: Option<bool>,
  /// The column that it names in another table.
  to: Option<Spelled<'t>>,
}

impl<'t> Want<'t> {
  /// Each with whether it is the order of the one before, which has that itself if it is made as it
  /// is wanted.
  fn all(lines: Lines<'t>) -> impl Iterator<Item = (Self, bool)> {
    let wants = lines.iter().map(|line| match line {
      // a page that has no other order goes by the key
      Line::Key(names) => {
        let index = Index::by(names);
        [Some(Self::Only("key", index)), Some(Self::Order(index))]
      }
      Line::Unique(index) => {
        let order = index.keys().map(|_| Self::Order(index));
        [Some(Self::Only("unique", index)), order]
      }
      Line::Index(index) => [Some(Self::Order(index)), None],
      Line::Reference(to) if to.is_enforced() => [Some(Self::Reference(to)), None],
      _ => [None, None],
    });
    let of_one = |[one, order]: [Option<Self>; 2]| [(one, false), (order, true)];
    let wants = wants.flat_map(of_one);
    wants.filter_map(|(want, is_its_order)| Some((want?, is_its_order)))
  }

  const fn word(&self) -> &'static str {
    match self {
      Self::Only(word, _) => word,
      Self::Order(_) => "index",
      Self::Reference(_) => "reference",
    }
  }

  fn parts(self) -> impl Iterator<Item = Part<'t>> + Clone {
    let (names, keys, its) = match self {
      Self::Only(_, index) | Self::Order(index) => (index.pins(), index.keys(), None),
      Self::Reference(to) => (to.names(), None, Some(to.its())),
    };
    let mut its = its.into_iter().flat_map(Names::iter);
    let names = names.iter().map(move |name| Part {
      name,
      falls: None,
      to: its.next(),
    });
    let keys = keys.into_iter().flat_map(Keys::iter);
    names.chain(keys.map(|key: Key<'t>| Part {
      name: key.name(),
      falls: Some(key.is_descending()),
      to: None,
    }))
  }

  /// Its columns, as the schema names them.
  fn shown(self) -> impl fmt::Display {
    let one = |part: &Part<'t>, f: &mut fmt::Formatter<'_>| {
      let falls = if part.falls == Some(true) {
        " desc"
      } else {
        ""
      };
      write!(f, "{}{falls}", part.name)
    };
    fmt::from_fn(move |f| between(f, self.parts(), one))
  }

  /// The piece of SQL that makes it.
  fn wanted(self) -> impl fmt::Display {
    let one = |part: &Part<'t>, f: &mut fmt::Formatter<'_>| {
      let falls = if part.falls == Some(true) {
        " DESC"
      } else {
        ""
      };
      write!(f, "{}{falls}", part.name.quoted())
    };
    fmt::from_fn(move |f| {
      f.write_str(match self {
        Self::Only("key", _) => "PRIMARY KEY (",
        Self::Only(..) => "UNIQUE (",
        Self::Order(_) => "(",
        Self::Reference(_) => "FOREIGN KEY (",
      })?;
      between(f, self.parts(), one)?;
      if let Self::Reference(to) = self {
        write!(f, ") REFERENCES {} (", to.to().1.quoted())?;
        between(f, to.its().iter(), |name, f| write!(f, "{}", name.quoted()))?
      }
      f.write_char(')')
    })
  }
}

/// All of these, with commas between them.
fn between<T>(
  f: &mut fmt::Formatter<'_>,
  all: impl Iterator<Item = T>,
  one: impl Fn(&T, &mut fmt::Formatter<'_>) -> fmt::Result,
) -> fmt::Result {
  for (n, item) in all.enumerate() {
    f.write_str(if n > 0 { ", " } else { "" })?;
    one(&item, f)?
  }
  Ok(())
}

/// A part of the database, as text. One that is not said is that which SQLite opens first.
fn part(said: Option<Spelled<'_>>) -> impl fmt::Display {
  Literal(fmt::from_fn(move |f| match said {
    Some(part) => write!(f, "{}", part.bare()),
    None => f.write_str("main"),
  }))
}

/// What may be unsaid, as SQL has it.
fn or_null(value: Option<impl fmt::Display>) -> impl fmt::Display {
  fmt::from_fn(move |f| match &value {
    Some(value) => value.fmt(f),
    None => f.write_str("NULL"),
  })
}

struct Statement<'t, 'o, A: Allocator + Clone> {
  table: Table<'t>,
  lines: Lines<'t>,
  /// The name of the column that is written now.
  name: Utf8BytesMut<A>,
  out: &'o mut Text<A>,
  alloc: A,
}

impl<A: Allocator + Clone> Statement<'_, '_, A> {
  fn write(&mut self) -> fmt::Result {
    let (of, name) = self.table.name();
    let shown = Literal(fmt::from_fn(move |f| {
      of.map_or(Ok(()), |part| write!(f, "{part}."))?;
      write!(f, "{name}")
    }));
    let schema = fmt::from_fn(move |f| match of {
      Some(part) => write!(f, "{}", part.quoted()),
      None => f.write_str("\"main\""),
    });
    let (part, name) = (part(of), Literal(name.bare()));
    // a view in the place of a table is as good as nothing, and none of its columns is told
    let kinds = if self.table.is_view() {
      "'table', 'view'"
    } else {
      "'table'"
    };

    self.columns()?;
    if !self.table.is_view() {
      self.rules()?;
      self.wants()?
    }
    write!(
      self.out,
      r#"),
"said"("kind", "sql", "low", "bare") AS MATERIALIZED (
  SELECT "type", "sql", lower("sql"), replace(replace(replace(replace(
    lower("sql"), ' ', ''), char(9), ''), char(10), ''), char(13), '')
  FROM {schema}."sqlite_schema"
  WHERE "type" IN ('table', 'view') AND "name" = {name} COLLATE NOCASE
),
"col"("name", "type", "class", "never_null", "pk") AS MATERIALIZED (
  SELECT "name", "type", CASE
    WHEN "upper" = '' OR "upper" = 'BLOB' AND EXISTS (SELECT 1 FROM "said" WHERE "kind" = 'view')
      OR "upper" = 'ANY' AND EXISTS (
        SELECT 1 FROM pragma_table_list({name}) AS "t"
        WHERE "t"."schema" = {part} COLLATE NOCASE AND "t"."strict"
      ) THEN 'any'
    WHEN instr("upper", 'INT') THEN 'INTEGER'
    WHEN instr("upper", 'CHAR') OR instr("upper", 'CLOB') OR instr("upper", 'TEXT') THEN 'TEXT'
    WHEN instr("upper", 'BLOB') THEN 'BLOB'
    WHEN instr("upper", 'REAL') OR instr("upper", 'FLOA') OR instr("upper", 'DOUB') THEN 'REAL'
    ELSE 'NUMERIC' END, "notnull", "pk"
  FROM (
    SELECT "x"."name", "x"."type", upper("x"."type") AS "upper", "x"."notnull", "x"."pk"
    FROM "said" AS "s" CROSS JOIN pragma_table_xinfo({name}, {part}) AS "x"
    WHERE "s"."kind" IN ({kinds})
  )
)"#
    )?;
    if self.table.is_view() {
      write!(
        self.out,
        r#",
"made"("n", "text") AS (SELECT "n", "class" FROM "want")
SELECT {shown} AS "table", "what", "name", "wanted", "found" FROM (
  SELECT 1 AS "kind", 0 AS "n", 'view' AS "what", {shown} AS "name",
    'something to read' AS "wanted", 'none' AS "found"
  WHERE NOT EXISTS (SELECT 1 FROM "col")"#
      )?
    } else {
      write!(
        self.out,
        r#",
"made"("n", "text") AS (
  SELECT "n", "class" || iif("never_null", ' NOT NULL', '') || coalesce((
    SELECT group_concat(' CONSTRAINT ' || "r"."label" || ' CHECK (' || "r"."test" || ')', '')
    FROM "rule" AS "r" WHERE "r"."n" = "w"."n"
  ), '') FROM "want" AS "w"
),
"judged"("n", "what", "label", "test", "is_there", "is_named", "is_tested", "other") AS MATERIALIZED (
  SELECT "r"."n", "r"."what", "r"."label", "r"."test",
    instr("s"."bare", lower(replace("r"."whole", ' ', ''))) > 0 AND NOT EXISTS (
      SELECT 1 FROM "word" AS "o" WHERE "o"."n" = "r"."n" AND "o"."what" = "r"."what" AND NOT instr(
        lower(replace(replace(replace(replace(replace(
          "s"."sql", "o"."text", ''), ' ', ''), char(9), ''), char(10), ''), char(13), '')),
        lower(replace(replace("r"."whole", "o"."text", ''), ' ', ''))
      )
    ),
    instr("s"."bare", lower(replace('constraint' || "r"."label" || 'check(', ' ', ''))) > 0,
    instr("s"."bare", lower(replace('check(' || "r"."test" || ')', ' ', ''))) > 0,
    (
      SELECT 'CONSTRAINT ' || "shown" || substr("behind", 1, instr("behind", '"')) FROM (
        SELECT "m"."shown", substr("rest", instr("rest", "m"."text") + length("m"."text")) AS "behind"
        FROM (
          SELECT replace("s"."low", lower(coalesce("r"."label", '')), '') AS "rest"
        ) JOIN "stem" AS "m" ON "m"."n" = "r"."n" AND "m"."what" = "r"."what"
        WHERE instr("rest", "m"."text")
      ) LIMIT 1
    )
  FROM (
    SELECT *, 'constraint' || "label" || 'check(' || "test" || ')' AS "whole" FROM "rule"
  ) AS "r" JOIN "said" AS "s" ON "s"."kind" = 'table'
),
"rowid"("name") AS MATERIALIZED (
  SELECT "name" FROM "col" WHERE "pk" = 1 AND NOT EXISTS (
    SELECT 1 FROM pragma_index_list({name}, {part}) AS "l" WHERE "l"."origin" = 'pk'
  )
),
"part"("ix", "is_unique", "is_own", "at", "name", "falls") AS MATERIALIZED (
  SELECT "l"."name", "l"."unique", "x"."key", "x"."seqno", CASE
    WHEN "x"."cid" = -1 THEN (SELECT "name" FROM "rowid")
    WHEN "x"."coll" = 'BINARY' COLLATE NOCASE THEN "x"."name" END, "x"."desc"
  FROM pragma_index_list({name}, {part}) AS "l"
  JOIN pragma_index_xinfo("l"."name", {part}) AS "x" WHERE NOT "l"."partial"
  UNION ALL SELECT NULL, 1, 1, 0, "name", 0 FROM "rowid"
),
"link"("id", "table", "name", "to", "key") AS MATERIALIZED (
  SELECT "f"."id", "f"."table", "f"."from", coalesce("f"."to", (
    SELECT "p"."name" FROM pragma_table_xinfo("f"."table", {part}) AS "p"
    WHERE "p"."pk" = "f"."seq" + 1
  )), iif("f"."to" IS NULL, (
    SELECT max("p"."pk") FROM pragma_table_xinfo("f"."table", {part}) AS "p"
  ), NULL) FROM pragma_foreign_key_list({name}, {part}) AS "f"
),
"lacks"("n") AS MATERIALIZED (
  SELECT "i"."n" FROM "line" AS "i" WHERE CASE
    WHEN "i"."what" IN ('key', 'unique') THEN NOT EXISTS (
      SELECT 1 FROM "part" AS "p" LEFT JOIN "over" AS "o"
        ON "o"."n" = "i"."n" AND "o"."name" = "p"."name" COLLATE NOCASE
      WHERE "p"."is_unique" AND "p"."is_own"
      GROUP BY "p"."ix" HAVING count(*) = "i"."size" AND count(DISTINCT "o"."at") = "i"."size"
    )
    WHEN "i"."what" = 'index' THEN NOT EXISTS (
      SELECT 1 FROM "over" AS "o" JOIN "part" AS "p" ON "p"."name" = "o"."name" COLLATE NOCASE
        AND iif("o"."falls" IS NULL, "p"."at" < "i"."pins", "p"."at" = "o"."at")
      WHERE "o"."n" = "i"."n"
      GROUP BY "p"."ix" HAVING count(DISTINCT "o"."at") = "i"."size"
        AND count(DISTINCT iif("o"."falls" IS NULL, NULL, "o"."falls" <> "p"."falls")) < 2
    )
    WHEN "i"."what" = 'reference' THEN NOT EXISTS (
      SELECT 1 FROM "link" AS "k" LEFT JOIN "over" AS "o"
        ON "o"."n" = "i"."n" AND "o"."name" = "k"."name" COLLATE NOCASE
        AND "o"."to" = "k"."to" COLLATE NOCASE
      WHERE "k"."table" = "i"."table" COLLATE NOCASE
        AND coalesce("k"."key", "i"."size") = "i"."size"
      GROUP BY "k"."id" HAVING count(*) = "i"."size" AND count(DISTINCT "o"."at") = "i"."size"
    ) END
)
SELECT {shown} AS "table", "what", "name", "wanted", "found" FROM (
  SELECT 1 AS "kind", 0 AS "n", 'table' AS "what", {shown} AS "name",
    '(' || (
      SELECT group_concat('"' || replace("w"."name", '"', '""') || '" ' || "m"."text", ', ')
      FROM "want" AS "w" JOIN "made" AS "m" ON "m"."n" = "w"."n"
    ) || (
      SELECT group_concat(', ' || "wanted", '') FROM "line" WHERE "what" <> 'index'
    ) || ')' AS "wanted",
    coalesce((SELECT 'a ' || "kind" FROM "said"), 'none') AS "found"
  WHERE NOT EXISTS (SELECT 1 FROM "said" WHERE "kind" = 'table')
  UNION ALL
  SELECT 4, "w"."n", 'null', "w"."shown", iif("w"."never_null", 'NOT NULL', 'NULL'),
    iif("w"."never_null", 'NULL', 'NOT NULL')
  FROM "want" AS "w" JOIN "col" AS "c" ON "c"."name" = "w"."name" COLLATE NOCASE
  WHERE "w"."never_null" <> ("c"."never_null" OR "c"."name" IN (SELECT "name" FROM "rowid"))
  UNION ALL
  SELECT iif("j"."what" = 'check', 5, 6), "w"."n", "j"."what", "w"."shown",
    coalesce('CONSTRAINT ' || "j"."label" || ' CHECK (' || "j"."test" || ')', 'none'), CASE
    WHEN "j"."other" IS NOT NULL THEN "j"."other"
    WHEN "j"."is_named" THEN 'the name, over another condition'
    WHEN "j"."is_tested" THEN 'the condition, under another name'
    ELSE 'none' END
  FROM "want" AS "w" JOIN "judged" AS "j" ON "j"."n" = "w"."n"
  WHERE "w"."name" COLLATE NOCASE IN (SELECT "name" FROM "col")
    AND (NOT "j"."is_there" OR "j"."other" IS NOT NULL)
  UNION ALL
  SELECT 7, "n", "what", "shown", "wanted", 'none' FROM "line"
  WHERE EXISTS (SELECT 1 FROM "col") AND "n" IN (SELECT "n" FROM "lacks")
    AND coalesce("of" NOT IN (SELECT "n" FROM "lacks"), 1)
  UNION ALL
  SELECT 8, 0, 'setting', 'foreign_keys', 'on', 'off' FROM pragma_foreign_keys
  WHERE NOT "foreign_keys" AND EXISTS (SELECT 1 FROM "col")
    AND EXISTS (SELECT 1 FROM "line" WHERE "what" = 'reference')"#
      )?
    }
    self.out.write_str(
      r#"
  UNION ALL
  SELECT 2, "w"."n", 'column', "w"."shown", "m"."text", 'none'
  FROM "want" AS "w" JOIN "made" AS "m" ON "m"."n" = "w"."n"
  WHERE EXISTS (SELECT 1 FROM "col") AND "w"."name" COLLATE NOCASE NOT IN (SELECT "name" FROM "col")
  UNION ALL
  SELECT 3, "w"."n", 'type', "w"."shown", "w"."class", "c"."type"
  FROM "want" AS "w" JOIN "col" AS "c" ON "c"."name" = "w"."name" COLLATE NOCASE
  WHERE NOT ("c"."class" IN ('any', "w"."class")
    OR "c"."class" = 'NUMERIC' AND "w"."class" IN ('INTEGER', 'BLOB'))
  UNION ALL
  SELECT 8, 1, 'setting', 'encoding', 'UTF-8', "encoding" FROM pragma_encoding
  WHERE "encoding" <> 'UTF-8' AND EXISTS (SELECT 1 FROM "col")
    AND EXISTS (SELECT 1 FROM "want" WHERE "class" = 'TEXT')
) GROUP BY "kind", "what", "name", "wanted" ORDER BY "kind", min("n")"#,
    )
  }

  /// What each column is to be.
  fn columns(&mut self) -> fmt::Result {
    self.out.write_str(
      r#"WITH "want"("n", "name", "shown", "class", "never_null") AS (
  VALUES (NULL, NULL, NULL, NULL, NULL)"#,
    )?;
    for (n, (column, _)) in self.lines.columns().enumerate() {
      let name = column.name();
      write!(
        self.out,
        ", ({n}, {}, {}, '{}', {})",
        Literal(name.bare()),
        Literal(name),
        class(column.storage()),
        u8::from(!column.is_nullable()),
      )?
    }
    Ok(())
  }

  /// Keeps the name of a column as text.
  fn hold(&mut self, column: &Column<'_>) -> fmt::Result {
    self.name.clear();
    let mut letters = column.name().chars();
    letters.try_for_each(|c| self.name.try_push(c).map_err(|_| fmt::Error))
  }

  /// The checks. Then what stands before the word in each name that such a check can have. Then the
  /// names of the values, of which each letter counts, and each blank: a name is taken as it is
  /// written out of the table's text and out of the constraint, and one that is not quite the same
  /// is left over there.
  fn rules(&mut self) -> fmt::Result {
    self.out.write_str(
      r#"),
"rule"("n", "what", "label", "test") AS (
  VALUES (NULL, NULL, NULL, NULL)"#,
    )?;
    for (n, (column, values)) in self.lines.columns().enumerate() {
      self.hold(&column)?;
      let (name, form) = (self.name.as_str(), column.storage());
      if !column.is_unchecked() {
        write!(self.out, ", ({n}, 'check', ")?;
        if is_checked(form) {
          write!(self.out, "'\"{}\"', '", CheckName::new(name, form))?;
          condition(name, form, self.alloc.clone(), &mut Doubled(self.out))?;
          self.out.write_str("')")?
        } else {
          self.out.write_str("NULL, NULL)")?
        }
      }
      if column.has_checked_values() {
        write!(
          self.out,
          ", ({n}, 'values', '\"{}\"', '",
          CheckName::of_values(name)
        )?;
        let alloc = self.alloc.clone();
        values_condition(name, &column, values, alloc, &mut Doubled(self.out))?;
        self.out.write_str("')")?
      }
    }
    self.out.write_str(
      r#"),
"stem"("n", "what", "text", "shown") AS (
  VALUES (NULL, NULL, NULL, NULL)"#,
    )?;
    let checked = |(_, (column, _)): &(usize, (Column<'_>, _))| !column.is_unchecked();
    for (n, (column, _)) in self.lines.columns().enumerate().filter(checked) {
      self.hold(&column)?;
      let name = self.name.as_str();
      if is_plain(name) {
        let low = fmt::from_fn(|f| {
          let mut letters = name.chars().map(|c| c.to_ascii_lowercase());
          letters.try_for_each(|c| f.write_char(c))
        });
        write!(
          self.out,
          r#", ({n}, 'check', '"cribble {low} ', '"cribble {name} ')"#
        )?
      }
      if !is_plain(name) || name.len() > SHOWN {
        let hash = hash(name);
        write!(
          self.out,
          r#", ({n}, 'check', '~{hash:08x} ', '"cribble …~{hash:08x} ')"#
        )?
      }
    }
    self.out.write_str(
      r#"),
"word"("n", "what", "text") AS (
  VALUES (NULL, NULL, NULL)"#,
    )?;
    for (n, (column, values)) in self.lines.columns().enumerate() {
      let is_by_name = column.has_checked_values() && column.storage() == Storage::Text;
      let names = values.filter(|_| is_by_name).map(|value| value.name());
      // in quotes a comma can stand between two values as well
      for name in names.filter(|name| !name.chars().filter(|c| *c != ' ').eq([','])) {
        write!(
          self.out,
          ", ({n}, 'values', {})",
          Literal(Literal(name.bare()))
        )?
      }
    }
    Ok(())
  }

  /// What the table has to have beside its columns, and then the columns of each.
  fn wants(&mut self) -> fmt::Result {
    self.out.write_str(
      r#"),
"line"("n", "what", "shown", "wanted", "size", "pins", "table", "of") AS (
  VALUES (NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL)"#,
    )?;
    let own = part(self.table.name().0);
    for (n, (want, is_its_order)) in Want::all(self.lines).enumerate() {
      let pins = want.parts().filter(|part| part.falls.is_none()).count();
      let to = match want {
        Want::Reference(to) => Some(to.to()),
        _ => None,
      };
      // none leads into another part of the database
      let to = to.map(|(of, name)| {
        let (its, name, own) = (part(of), Literal(name.bare()), &own);
        fmt::from_fn(move |f| write!(f, "iif({own} = {its} COLLATE NOCASE, {name}, NULL)"))
      });
      write!(
        self.out,
        ", ({n}, '{}', {}, {}, {}, {pins}, {}, {})",
        want.word(),
        Literal(want.shown()),
        Literal(want.wanted()),
        want.parts().count(),
        or_null(to),
        or_null(n.checked_sub(1).filter(|_| is_its_order)),
      )?
    }
    self.out.write_str(
      r#"),
"over"("n", "at", "name", "falls", "to") AS (
  VALUES (NULL, NULL, NULL, NULL, NULL)"#,
    )?;
    for (n, (want, _)) in Want::all(self.lines).enumerate() {
      for (at, part) in want.parts().enumerate() {
        write!(
          self.out,
          ", ({n}, {at}, {}, {}, {})",
          Literal(part.name.bare()),
          or_null(part.falls.map(u8::from)),
          or_null(part.to.map(|name| Literal(name.bare()))),
        )?
      }
    }
    Ok(())
  }
}
