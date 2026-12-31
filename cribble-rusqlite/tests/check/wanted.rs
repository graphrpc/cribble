//! Schemas of these tests' own making, as data and as the text that cribble reads.
use cribble_sql::{Storage, form};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) struct Dice(pub(crate) u64);

impl Dice {
  /// One of so many numbers, from 0.
  pub(crate) fn roll(&mut self, of: usize) -> usize {
    let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
    self.0 = next.wrapping_add(1);
    (self.0 >> 33) as usize % of
  }

  pub(crate) fn pick<T: Copy>(&mut self, all: &[T]) -> T {
    all[self.roll(all.len())]
  }

  pub(crate) fn is_one_of(&mut self, of: usize) -> bool {
    self.roll(of) == 0
  }

  pub(crate) fn shuffle<T>(&mut self, all: &mut [T]) {
    for n in (1..all.len()).rev() {
      all.swap(n, self.roll(n + 1))
    }
  }

  /// Some of the numbers below `of`, in any order, each once: from `least` to `most`.
  pub(crate) fn some(&mut self, of: usize, least: usize, most: usize) -> Vec<usize> {
    let mut all: Vec<_> = (0..of).collect();
    self.shuffle(&mut all);
    all.truncate(least + self.roll(most.min(of) + 1 - least));
    all
  }
}

/// What a column can hold.
pub(crate) struct Kind {
  /// What a schema says behind `storage`, and in the lines beneath.
  pub(crate) words: &'static str,
  values: &'static str,
  /// The type that SQLite calls it.
  pub(crate) class: &'static str,
  /// What a check of the values says, with `c` for the column. Empty: it would say nothing.
  pub(crate) test: &'static str,
}

const fn kind(words: &'static str, class: &'static str, test: &'static str) -> Kind {
  Kind {
    words,
    values: "",
    class,
    test,
  }
}

pub(crate) const KINDS: [Kind; 32] = [
  kind("i64", "INTEGER", ""),
  kind(
    "i64 holds u32",
    "INTEGER",
    "typeof(c) IN ('integer', 'null') AND c BETWEEN 0 AND 4294967295",
  ),
  kind(
    "i64 holds i8",
    "INTEGER",
    "typeof(c) IN ('integer', 'null') AND c BETWEEN -128 AND 127",
  ),
  kind(
    "i64 holds i0",
    "INTEGER",
    "typeof(c) IN ('integer', 'null') AND c BETWEEN 0 AND 0",
  ),
  kind(
    "i64 holds u64",
    "INTEGER",
    "typeof(c) IN ('integer', 'null') AND c BETWEEN 0 AND 9223372036854775807",
  ),
  kind(
    "i64 holds flags(71)",
    "INTEGER",
    "typeof(c) IN ('integer', 'null') AND (c & ~71) = 0",
  ),
  Kind {
    values: "    value todo 1\n    value done 2 was (over)\n",
    ..kind(
      "i64 holds u32 enum",
      "INTEGER",
      "typeof(c) IN ('integer', 'null') AND c IN (1, 2)",
    )
  },
  Kind {
    values: "    value low 7\n",
    ..kind("i64 enum open", "INTEGER", "")
  },
  kind("f64", "REAL", ""),
  kind("text", "TEXT", ""),
  kind(
    "text max 4",
    "TEXT",
    "typeof(c) IN ('text', 'null') AND length(CAST(c AS BLOB)) <= 4",
  ),
  kind(
    "text length 2",
    "TEXT",
    "typeof(c) IN ('text', 'null') AND length(CAST(c AS BLOB)) = 2",
  ),
  Kind {
    values: "    value \"In review\"\n    value done\n    value \"it's\"\n",
    ..kind(
      "text enum",
      "TEXT",
      "typeof(c) IN ('text', 'null') AND c COLLATE BINARY IN ('In review', 'done', 'it''s')",
    )
  },
  kind("text-number", "TEXT", ""),
  kind("blob", "BLOB", ""),
  kind(
    "blob max 2",
    "BLOB",
    "typeof(c) IN ('blob', 'null') AND length(c) <= 2",
  ),
  kind("blob(16)", "BLOB", ""),
  kind("bool", "INTEGER", ""),
  kind("unix-s", "INTEGER", ""),
  kind("unix-ms", "INTEGER", ""),
  kind("coefficient(2)", "INTEGER", ""),
  kind(
    "coefficient(2) holds decimal(9,2)",
    "INTEGER",
    "typeof(c) IN ('integer', 'null') AND c BETWEEN -999999999 AND 999999999",
  ),
  kind("coefficient(3)", "INTEGER", ""),
  kind("u64", "BLOB", ""),
  kind(
    "u64 holds u33",
    "BLOB",
    "typeof(c) IN ('blob', 'null') AND c BETWEEN x'0000000000000000' AND x'00000001FFFFFFFF'",
  ),
  kind("u640", "BLOB", ""),
  kind("i65", "BLOB", ""),
  kind(
    "i65 holds i64",
    "BLOB",
    "typeof(c) IN ('blob', 'null') \
     AND c BETWEEN x'7F8000000000000000' AND x'807FFFFFFFFFFFFFFF'",
  ),
  kind(
    "i65 holds i0",
    "BLOB",
    "typeof(c) IN ('blob', 'null') \
     AND c BETWEEN x'800000000000000000' AND x'800000000000000000'",
  ),
  kind(
    "i65 holds u64",
    "BLOB",
    "typeof(c) IN ('blob', 'null') \
     AND c BETWEEN x'800000000000000000' AND x'80FFFFFFFFFFFFFFFF'",
  ),
  kind("decimal(20,8)", "BLOB", ""),
  kind(
    "decimal(20,8) holds decimal(9,8)",
    "BLOB",
    "typeof(c) IN ('blob', 'null') \
     AND c BETWEEN x'00087FFFFFFFFFC4653601' AND x'000880000000003B9AC9FF'",
  ),
];

impl Kind {
  pub(crate) fn storage(&self) -> Storage {
    let word = self.words.split(' ').next().unwrap();
    word.parse().unwrap()
  }

  /// Whether a named check bears its word.
  pub(crate) fn is_checked(&self) -> bool {
    form::is_checked(self.storage())
  }
}

/// Names that are hard to read back, and one that is cut in the name of a check.
pub(crate) const NAMES: [&str; 20] = [
  "id",
  "seen",
  "Title",
  "project_id",
  "taken at",
  "it's",
  "a \"b\"",
  "x.y",
  "a,b",
  "é (ü)",
  "Größe",
  "select",
  "check",
  "constraint",
  "_",
  "1st",
  "seen_",
  "a_column_with_a_name_of_thirty1",
  "a_column_with_a_name_of_thirty1_and_more_than_that_and_more_still",
  "cribble-values",
];

pub(crate) fn quoted(name: &str) -> String {
  format!("\"{}\"", name.replace('"', "\"\""))
}

/// A name as a schema has it.
pub(crate) fn spelled(name: &str) -> String {
  let is_letter = |c: char| c == '_' || c.is_ascii_alphabetic();
  let is_plain =
    name.starts_with(is_letter) && name.chars().all(|c| is_letter(c) || c.is_ascii_digit());
  if is_plain { name.into() } else { quoted(name) }
}

fn listed(names: impl Iterator<Item = String>) -> String {
  format!("({})", names.collect::<Vec<_>>().join(", "))
}

#[derive(Clone)]
pub(crate) struct Column {
  pub(crate) name: &'static str,
  pub(crate) kind: &'static Kind,
  pub(crate) null: bool,
  pub(crate) unchecked: bool,
  pub(crate) values_checked: bool,
}

/// An index: the columns that a query holds to one value, and the order behind them. `true`: it falls.
pub(crate) type Index = (Vec<usize>, Vec<(usize, bool)>);

/// All of its columns.
pub(crate) fn columns((pins, order): &Index) -> Vec<usize> {
  let order = order.iter().map(|(n, _)| *n);
  pins.iter().copied().chain(order).collect()
}

/// The part of the database in which a table is, if that is said, and its name.
pub(crate) type Place = (Option<&'static str>, &'static str);

/// What a schema says of these tables, and of those to which their references lead.
pub(crate) fn sections(tables: &[&Table]) -> BTreeMap<Place, String> {
  let mut far = BTreeMap::<Place, BTreeSet<_>>::new();
  for (table, to) in tables
    .iter()
    .flat_map(|table| table.references.iter().map(move |to| (table, to)))
  {
    far.entry((table.part, to.to)).or_default().extend(&to.its)
  }
  let far = far.into_iter().map(|((part, name), columns)| {
    let columns: Vec<_> = columns.into_iter().map(|name| (name, "i64")).collect();
    let table = Table {
      part,
      ..Table::of(name, &columns)
    };
    ((part, name), table.text())
  });
  let own = tables
    .iter()
    .map(|table| ((table.part, table.name), table.text()));
  far.chain(own).collect()
}

#[derive(Clone, PartialEq)]
pub(crate) struct Reference {
  pub(crate) names: Vec<usize>,
  pub(crate) to: &'static str,
  pub(crate) its: Vec<&'static str>,
  pub(crate) enforced: bool,
}

#[derive(Clone)]
pub(crate) struct Table {
  pub(crate) part: Option<&'static str>,
  pub(crate) name: &'static str,
  pub(crate) is_view: bool,
  pub(crate) columns: Vec<Column>,
  pub(crate) key: Vec<usize>,
  /// Those that have an order are read in it as well.
  pub(crate) uniques: Vec<Index>,
  pub(crate) indexes: Vec<Index>,
  pub(crate) references: Vec<Reference>,
}

impl Table {
  /// One with these columns, whose key is the first of them.
  pub(crate) fn of(name: &'static str, columns: &[(&'static str, &str)]) -> Self {
    let kind_of = |words: &str| {
      let found = KINDS.iter().find(|kind| kind.words == words);
      found.unwrap_or_else(|| panic!("{words}"))
    };
    let mut all: Vec<_> = columns
      .iter()
      .map(|(name, words)| Column {
        name,
        kind: kind_of(words.trim_end_matches(" null")),
        null: words.ends_with(" null"),
        unchecked: false,
        values_checked: false,
      })
      .collect();
    all.sort_by_key(|column| column.name);
    let key = all.iter().position(|one| one.name == columns[0].0);
    Self {
      part: None,
      name,
      is_view: false,
      columns: all,
      key: Vec::from_iter(key),
      uniques: Vec::new(),
      indexes: Vec::new(),
      references: Vec::new(),
    }
  }

  pub(crate) fn column(&self, name: &str) -> usize {
    let found = self.columns.iter().position(|column| column.name == name);
    found.unwrap_or_else(|| panic!("{name}"))
  }

  /// Any table, or view.
  pub(crate) fn any(dice: &mut Dice) -> Self {
    let is_view = dice.is_one_of(12);
    let mut names = dice.some(NAMES.len(), 1, 7);
    names.sort_by_key(|n| NAMES[*n]);
    // SQLite takes these for one
    names.dedup_by_key(|n| NAMES[*n].to_ascii_lowercase());
    let columns = names.iter().map(|n| {
      let kind = &KINDS[dice.roll(KINDS.len())];
      Column {
        name: NAMES[*n],
        kind,
        null: dice.is_one_of(2),
        unchecked: !is_view && kind.is_checked() && dice.is_one_of(5),
        values_checked: !is_view && !kind.test.is_empty() && dice.is_one_of(2),
      }
    });
    let mut columns: Vec<_> = columns.collect();
    let of = columns.len();
    let key = dice.some(of, 1, 2);
    // a key is never null
    key.iter().for_each(|n| columns[*n].null = false);
    let index = |dice: &mut Dice, most| {
      let mut all = dice.some(of, 1, most);
      let order = all.split_off(1 + dice.roll(all.len()));
      let order = order.into_iter().map(|n| (n, dice.is_one_of(2)));
      let order = order.collect();
      (all, order)
    };
    let indexes = (0..dice.roll(4)).map(|_| index(dice, 4)).collect();
    let uniques = (0..dice.roll(3)).map(|_| match dice.is_one_of(2) {
      true => index(dice, 3),
      false => (dice.some(of, 1, 3), vec![]),
    });
    let uniques = uniques.collect();
    let references = (0..dice.roll(3)).map(|_| {
      let names = dice.some(of, 1, 2);
      let mut its = vec!["a", "b c"];
      dice.shuffle(&mut its);
      its.truncate(names.len());
      Reference {
        names,
        to: dice.pick(&["far", "Far two"]),
        its,
        enforced: !dice.is_one_of(4),
      }
    });
    let mut references: Vec<Reference> = references.collect();
    references.dedup_by(|a, b| (&a.names, a.to, &a.its) == (&b.names, b.to, &b.its));
    Self {
      part: dice.pick(&[None, None, Some("main"), Some("talk")]),
      name: dice.pick(&["issue", "Work item", "it's", "order", "\"\""]),
      is_view,
      columns,
      key,
      uniques,
      indexes,
      references,
    }
  }

  pub(crate) fn spelled(&self, column: usize) -> String {
    spelled(self.columns[column].name)
  }

  /// Its name, as a schema has it.
  pub(crate) fn shown(&self) -> String {
    let part = self.part.map(|part| spelled(part) + ".");
    part.unwrap_or_default() + &spelled(self.name)
  }

  /// Its lines in a schema.
  pub(crate) fn text(&self) -> String {
    let word = if self.is_view { "view" } else { "table" };
    let mut text = format!("{word} {}\n  entity Row\n", self.shown());
    for column in &self.columns {
      let (name, kind) = (spelled(column.name), column.kind);
      text += &format!("  column {name} member {name} storage {}", kind.words);
      text += if column.null { " null" } else { " not-null" };
      text += if column.unchecked { " unchecked" } else { "" };
      text += if column.values_checked {
        " values-checked"
      } else {
        ""
      };
      text += &format!("\n{}", kind.values)
    }
    if self.is_view {
      return text;
    }
    let names = |all: &[usize]| listed(all.iter().map(|n| self.spelled(*n)));
    text += &format!("  key {}\n", names(&self.key));
    let index = |(pins, order): &Index| {
      let key = |(n, falls): &(usize, bool)| {
        let nulls = if self.columns[*n].null {
          " nulls last"
        } else {
          ""
        };
        format!(
          "{}{}{nulls}",
          self.spelled(*n),
          if *falls { " desc" } else { "" }
        )
      };
      let by = if order.is_empty() {
        String::new()
      } else {
        format!(" by {}", listed(order.iter().map(key)))
      };
      format!("{}{by}\n", names(pins))
    };
    let uniques = self
      .uniques
      .iter()
      .map(|one| "  unique ".to_owned() + &index(one));
    let indexes = self
      .indexes
      .iter()
      .map(|one| "  index ".to_owned() + &index(one));
    let references = self.references.iter().map(|to| {
      let its = listed(to.its.iter().map(|name| spelled(name)));
      let part = self.part.map(|part| spelled(part) + ".");
      let to_table = part.unwrap_or_default() + &spelled(to.to);
      let end = if to.enforced { " enforced" } else { "" };
      format!(
        "  reference {} to {to_table} {its}{end}\n",
        names(&to.names)
      )
    });
    // several of one kind stand by their letters, and none of them twice
    text += &uniques
      .collect::<BTreeSet<_>>()
      .into_iter()
      .collect::<String>();
    text += &indexes
      .collect::<BTreeSet<_>>()
      .into_iter()
      .collect::<String>();
    text += &references
      .collect::<BTreeSet<_>>()
      .into_iter()
      .collect::<String>();
    text
  }
}
