//! What a database has for a table, as data; the SQL that makes it, in many spellings; and a second
//! reading of what is wanted against it, in other words than cribble's.
use crate::wanted::{self, Column, Dice, KINDS, Table, quoted, spelled};
use cribble_sql::{
  Storage,
  form::{self, CheckName},
};
use std::{alloc::Global, collections::BTreeSet};

/// The types under which a cell of each class is kept as it was written, in a table that is not
/// `STRICT`, and in one that is.
const TYPES: [(&str, [&[&str]; 2]); 4] = [
  (
    "INTEGER",
    [
      &[
        "INTEGER",
        "int",
        "BIGINT",
        "BOOLEAN",
        "NUMERIC",
        "any",
        "FLOATING POINT",
        "",
      ],
      &["INTEGER", "INT", "ANY"],
    ],
  ),
  (
    "REAL",
    [&["REAL", "double precision", "FLOAT", ""], &["REAL", "ANY"]],
  ),
  (
    "TEXT",
    [&["TEXT", "VARCHAR(20)", "clob", ""], &["TEXT", "ANY"]],
  ),
  (
    "BLOB",
    [&["BLOB", "BOOLEAN", "NUMERIC", "any", ""], &["BLOB", "ANY"]],
  ),
];

fn types(class: &str, is_strict: bool) -> &'static [&'static str] {
  let found = TYPES.iter().find(|(of, _)| *of == class);
  found.unwrap().1[usize::from(is_strict)]
}

/// In a view a type of `BLOB` may be that of something reckoned, which can be all.
fn fits(ty: &str, class: &str, is_strict: bool, is_view: bool) -> bool {
  types(class, is_strict).contains(&ty) || (is_view && ty == "BLOB")
}

/// The tables to which references lead, each with its key.
pub(crate) const FAR: [(&str, &[&str]); 2] = [("far", &["b c", "a"]), ("Far two", &["a"])];

#[derive(Clone, PartialEq)]
pub(crate) struct Check {
  /// The column whose name it bears.
  of: &'static str,
  /// The word behind that. `None`: it is the check of the values.
  word: Option<Storage>,
  test: String,
}

#[derive(Clone)]
pub(crate) struct Real {
  name: &'static str,
  ty: &'static str,
  null: bool,
  checks: Vec<Check>,
}

/// A part of an index, and whether it falls.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Part {
  Column(&'static str),
  /// By `NOCASE`.
  Folded(&'static str),
  /// Something reckoned from the column.
  Reckoned(&'static str),
}

impl Part {
  fn name(self) -> &'static str {
    let (Self::Column(name) | Self::Folded(name) | Self::Reckoned(name)) = self;
    name
  }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Way {
  Primary,
  /// `UNIQUE` in the table's own lines.
  Constraint,
  Unique,
  Plain,
}

#[derive(Clone)]
pub(crate) struct Made {
  way: Way,
  parts: Vec<(Part, bool)>,
  is_partial: bool,
}

#[derive(Clone)]
pub(crate) struct Link {
  to: &'static str,
  /// The columns, each with that which it names there.
  pairs: Vec<(&'static str, &'static str)>,
  /// Whether it says only which table it is, and so means the key of that.
  is_bare: bool,
}

/// A key to which references lead.
fn key_of(table: &str) -> &'static [&'static str] {
  FAR.iter().find(|(name, _)| *name == table).unwrap().1
}

impl Link {
  /// Its pairs, as SQLite reads them. A key with more columns or fewer is none for it.
  fn read(&self) -> Vec<(&'static str, &'static str)> {
    let mut pairs = self.pairs.clone();
    if self.is_bare {
      let key = key_of(self.to);
      let names = pairs.iter().map(|(name, _)| *name);
      let is_one = key.len() == names.len();
      pairs = names.zip(key.iter().copied()).filter(|_| is_one).collect()
    }
    pairs.sort_unstable();
    pairs
  }
}

/// An index as SQLite has it.
struct Index {
  is_unique: bool,
  is_partial: bool,
  /// Whether a line of the table itself made it.
  is_inside: bool,
  /// How many of the parts are its own. What stands behind them finds the row.
  own: usize,
  parts: Vec<(Part, bool)>,
}

/// A row that tells of a difference: what it is, and of what.
pub(crate) type Row = (&'static str, String);

#[derive(Clone)]
pub(crate) struct Layout {
  is_strict: bool,
  has_rowid: bool,
  columns: Vec<Real>,
  indexes: Vec<Made>,
  links: Vec<Link>,
  pub(crate) foreign_keys: bool,
}

impl Layout {
  /// One of the many ways to have what is wanted.
  pub(crate) fn of(table: &Table, dice: &mut Dice) -> Self {
    let is_strict = !table.is_view && dice.is_one_of(4);
    let mut columns: Vec<_> = table
      .columns
      .iter()
      .map(|column| {
        let mut checks = Vec::new();
        let (storage, has_values) = (column.kind.storage(), column.values_checked);
        // what stands on a column of which cribble asks nothing makes no difference
        if column.kind.is_checked() && (!column.unchecked || dice.is_one_of(2)) {
          checks.push(Check::of(column.name, storage))
        }
        if has_values || !column.kind.test.is_empty() && dice.is_one_of(4) {
          checks.push(Check::of_values(column))
        }
        dice.shuffle(&mut checks);
        Real {
          name: column.name,
          ty: dice.pick(types(column.kind.class, is_strict)),
          null: column.null,
          checks,
        }
      })
      .collect();
    columns.push(Real {
      name: "more",
      ty: if is_strict { "ANY" } else { "whatever" },
      null: true,
      checks: vec![],
    });
    dice.shuffle(&mut columns);
    let mut layout = Self {
      is_strict,
      has_rowid: true,
      columns,
      indexes: vec![],
      links: vec![],
      foreign_keys: true,
    };
    if !table.is_view {
      layout.indexes(table, dice);
      layout.links(table, dice)
    }
    layout
  }

  /// Each column that is wanted has the type that SQLite calls its class.
  pub(crate) fn plain(mut self, table: &Table) -> Self {
    for real in &mut self.columns {
      let wanted = table.columns.iter().find(|column| column.name == real.name);
      real.ty = wanted.map_or(real.ty, |column| column.kind.class)
    }
    self
  }

  fn indexes(&mut self, table: &Table, dice: &mut Dice) {
    let name = |n: &usize| table.columns[*n].name;
    let made = |way, parts: Vec<_>| Made {
      way,
      parts,
      is_partial: false,
    };
    let falls = dice.is_one_of(3);
    let mut key: Vec<_> = table
      .key
      .iter()
      .map(|n| (Part::Column(name(n)), falls))
      .collect();
    if dice.is_one_of(4) {
      // its order by another index, and the rows held apart by one that has them in any order
      self.indexes.push(made(Way::Plain, key.clone()));
      dice.shuffle(&mut key)
    }
    let is_primary = !dice.is_one_of(4);
    let way = if is_primary {
      Way::Primary
    } else {
      dice.pick(&[Way::Constraint, Way::Unique])
    };
    self.indexes.push(made(way, key));
    self.has_rowid = !is_primary || dice.is_one_of(2);
    let serving = |(pins, order): &wanted::Index, dice: &mut Dice| {
      let is_turned = dice.is_one_of(2);
      let mut parts: Vec<_> = pins
        .iter()
        .map(|n| (Part::Column(name(n)), dice.is_one_of(2)))
        .collect();
      dice.shuffle(&mut parts);
      parts.extend(
        order
          .iter()
          .map(|(n, falls)| (Part::Column(name(n)), falls != &is_turned)),
      );
      parts
    };
    let any_way = [Way::Constraint, Way::Unique];
    for (n, unique) in table.uniques.iter().enumerate() {
      let columns = wanted::columns(unique);
      let is_same =
        |all: &[usize]| all.len() == columns.len() && all.iter().all(|n| columns.contains(n));
      // of two constraints over the same columns the first one says which way the rows go
      let is_key = is_same(&table.key);
      let mut others = table.uniques.iter().enumerate();
      let is_alone =
        !is_key && others.all(|(m, other)| m == n || !is_same(&wanted::columns(other)));
      if !unique.1.is_empty() && !dice.is_one_of(3) {
        let way = if is_alone {
          dice.pick(&any_way)
        } else {
          Way::Unique
        };
        self.indexes.push(made(way, serving(unique, dice)));
        continue;
      }
      if !unique.1.is_empty() {
        // its order by another index
        self.indexes.push(made(Way::Plain, serving(unique, dice)))
      }
      // over the columns of the key it may be one index with that, and then it has to go one way too
      let falls = is_key.then(|| dice.is_one_of(2));
      let falls = |dice: &mut Dice| falls.unwrap_or_else(|| dice.is_one_of(2));
      let mut parts: Vec<_> = columns
        .iter()
        .map(|n| (Part::Column(name(n)), falls(dice)))
        .collect();
      dice.shuffle(&mut parts);
      self.indexes.push(made(dice.pick(&any_way), parts))
    }
    for index in &table.indexes {
      let mut parts = serving(index, dice);
      if dice.is_one_of(3) {
        parts.push((Part::Column("more"), false))
      }
      self.indexes.push(made(Way::Plain, parts))
    }
    dice.shuffle(&mut self.indexes)
  }

  fn links(&mut self, table: &Table, dice: &mut Dice) {
    for to in &table.references {
      if !to.enforced && dice.is_one_of(2) {
        continue;
      }
      let names = to.names.iter().map(|n| table.columns[*n].name);
      let mut pairs: Vec<_> = names.zip(to.its.iter().copied()).collect();
      dice.shuffle(&mut pairs);
      let is_key = pairs.iter().map(|(_, its)| its).eq(key_of(to.to));
      self.links.push(Link {
        to: to.to,
        pairs,
        is_bare: is_key && dice.is_one_of(2),
      })
    }
  }

  /// Changes one thing, or nothing.
  pub(crate) fn change(&mut self, dice: &mut Dice) {
    let column = dice.roll(self.columns.len());
    let name = self.columns[column].name;
    let kind = &KINDS[dice.roll(KINDS.len())];
    let made = dice.roll(self.indexes.len().max(1));
    match dice.roll(18) {
      0 if self.columns.len() > 1 => {
        self.columns.remove(column);
        let is_over = |made: &Made| made.parts.iter().any(|(part, _)| part.name() == name);
        self.indexes.retain(|made| !is_over(made));
        let is_over = |link: &Link| link.pairs.iter().any(|(of, _)| *of == name);
        self.links.retain(|link| !is_over(link));
        // a table without a key has a rowid
        self.has_rowid |= !self.indexes.iter().any(|made| made.way == Way::Primary)
      }
      1 => self.columns[column].ty = dice.pick(types(kind.class, self.is_strict)),
      2 => self.columns[column].null = !self.columns[column].null,
      3 => self.columns[column].checks.clear(),
      4 => self.columns[column]
        .checks
        .push(Check::of(name, kind.storage())),
      5 => {
        for check in &mut self.columns[column].checks {
          check.word = check.word.map(|_| kind.storage())
        }
      }
      6 => {
        for check in &mut self.columns[column].checks {
          check.test += " AND 1"
        }
      }
      7 => {
        for check in &mut self.columns[column].checks {
          check.of = "more"
        }
      }
      8 => {
        let (right, wrong) = dice.pick(&[
          ("'done'", "'Done'"),
          ("'done'", "'do ne'"),
          ("'In review'", "'Inreview'"),
        ]);
        for check in &mut self.columns[column].checks {
          // the name of a value, almost as it is
          check.test = check.test.replace(right, wrong)
        }
      }
      9 => self.foreign_keys = false,
      10 if !self.links.is_empty() => {
        let link = dice.roll(self.links.len());
        self.links.remove(link);
      }
      11 if !self.links.is_empty() => {
        let link = dice.roll(self.links.len());
        let link = &mut self.links[link];
        let its = dice.pick(&["a", "b c"]);
        match dice.roll(6) {
          0 => link.to = dice.pick(&["far", "Far two"]),
          1 => link.pairs.truncate(1),
          2 => link.pairs.push((name, its)),
          3 => link.pairs.push(link.pairs[0]),
          4 => link.is_bare = !link.is_bare,
          _ => link.pairs[0].1 = its,
        }
      }
      _ if self.indexes.is_empty() => {}
      12 => {
        let made = self.indexes.remove(made);
        self.has_rowid |= made.way == Way::Primary
      }
      13 => {
        let made = &mut self.indexes[made];
        made.is_partial = matches!(made.way, Way::Unique | Way::Plain)
      }
      14 => {
        let parts = &mut self.indexes[made].parts;
        let (a, b) = (dice.roll(parts.len()), dice.roll(parts.len()));
        parts.swap(a, b)
      }
      15 => {
        let parts = &mut self.indexes[made].parts;
        let part = dice.roll(parts.len());
        parts[part].1 = !parts[part].1
      }
      16 => {
        let made = &mut self.indexes[made];
        let part = dice.roll(made.parts.len());
        let name = made.parts[part].0.name();
        let is_plain = matches!(made.way, Way::Unique | Way::Plain);
        made.parts[part].0 = if is_plain && dice.is_one_of(2) {
          Part::Reckoned(name)
        } else {
          Part::Folded(name)
        }
      }
      _ => {
        let made = &mut self.indexes[made];
        if made.parts.len() > 1 && dice.is_one_of(2) {
          made.parts.pop();
        } else if !made.parts.iter().any(|(part, _)| part.name() == "more")
          && self.columns.iter().any(|column| column.name == "more")
        {
          let at = dice.roll(made.parts.len() + 1);
          made.parts.insert(at, (Part::Column("more"), false))
        }
      }
    }
  }

  fn column(&self, name: &str) -> Option<&Real> {
    self.columns.iter().find(|column| column.name == name)
  }

  fn primary(&self) -> Option<&Made> {
    self.indexes.iter().find(|made| made.way == Way::Primary)
  }

  /// The column that is the rowid by another name.
  fn alias(&self) -> Option<&'static str> {
    let [(part, _)] = self.primary()?.parts[..] else {
      return None;
    };
    let is_integer = self.column(part.name())?.ty == "INTEGER";
    (self.has_rowid && is_integer).then_some(part.name())
  }

  /// What SQLite makes of them.
  fn made(&self) -> Vec<Index> {
    let is_inside = |made: &&Made| matches!(made.way, Way::Primary | Way::Constraint);
    let (mut inside, behind): (Vec<_>, Vec<_>) = self.indexes.iter().partition(is_inside);
    let mut key = self.primary().map(|made| made.parts.clone());
    let is_integer = |part: Part| self.column(part.name()).is_some_and(|c| c.ty == "INTEGER");
    if let Some([(part, _)]) = key.as_deref_mut()
      && is_integer(*part)
    {
      // such a key is not made with the others: it is the rowid, or it is made at the end, and
      // forgets how it was to be compared
      *part = Part::Column(part.name());
      inside.sort_by_key(|made| made.way == Way::Primary)
    }
    let alias = self.alias().map(|name| (Part::Column(name), false));
    let mut all: Vec<Index> = vec![];
    let mut primary = None;
    for made in inside.iter().chain(&behind) {
      let is_primary = made.way == Way::Primary;
      let mut parts = made.parts.clone();
      if let (true, Some(key)) = (is_primary, &key) {
        parts.clone_from(key)
      }
      if let (true, Some(alias)) = (is_primary, alias) {
        parts = vec![alias]
      }
      // of two constraints over the same columns the first one stays, however they fall
      let is_same = |other: &Index| {
        let mut both = other.parts.iter().zip(&parts);
        other.parts.len() == parts.len() && both.all(|(a, b)| a.0 == b.0)
      };
      let same = match made.way {
        Way::Primary if alias.is_some() => None,
        Way::Primary | Way::Constraint => all.iter().position(is_same),
        _ => None,
      };
      if is_primary {
        primary = Some(same.unwrap_or(all.len()))
      }
      if same.is_none() && !(is_primary && alias.is_some()) {
        all.push(Index {
          is_unique: made.way != Way::Plain,
          is_partial: made.is_partial,
          is_inside: is_inside(made),
          own: parts.len(),
          parts,
        })
      }
    }
    if self.has_rowid {
      for index in &mut all {
        index.parts.extend(alias)
      }
      all.extend(alias.map(|alias| Index {
        is_unique: true,
        is_partial: false,
        is_inside: true,
        own: 1,
        parts: vec![alias],
      }));
      return all;
    }
    let Some(primary) = primary else {
      unreachable!("a table without a rowid has a key")
    };
    let key = all[primary].parts.clone();
    for (n, index) in all.iter_mut().enumerate() {
      let columns = self
        .columns
        .iter()
        .map(|real| (Part::Column(real.name), false));
      let behind: Vec<_> = if n == primary {
        columns.collect()
      } else {
        // behind a `UNIQUE` of the table's own lines the key rises, though it may fall itself
        let falls = |falls| falls && !index.is_inside;
        key
          .iter()
          .map(|(part, by_key)| (*part, falls(*by_key)))
          .collect()
      };
      for (part, falls) in behind {
        // the key has all columns behind it, whatever they are compared by
        let is_it = |has: Part| has == part || (n == primary && has.name() == part.name());
        if !index.parts.iter().any(|(has, _)| is_it(*has)) {
          index.parts.push((part, falls))
        }
      }
    }
    all
  }

  /// What is not as it is wanted: the rows that a check has to give, by their first three columns.
  pub(crate) fn differs(&self, table: &Table) -> BTreeSet<Row> {
    let mut rows = BTreeSet::new();
    let mut say = |is_so: bool, what, name: String| {
      if !is_so {
        rows.insert((what, name));
      }
    };
    let checks: Vec<_> = self.columns.iter().flat_map(|real| &real.checks).collect();
    for (n, column) in table.columns.iter().enumerate() {
      let shown = || table.spelled(n);
      let Some(real) = self.column(column.name) else {
        say(false, "column", shown());
        continue;
      };
      let is_fit = fits(real.ty, column.kind.class, self.is_strict, table.is_view);
      say(is_fit, "type", shown());
      if table.is_view {
        continue;
      }
      let is_in = |made: &Made| made.parts.iter().any(|(part, _)| part.name() == real.name);
      let is_never_null = !real.null
        || self.alias() == Some(real.name)
        || (self.is_strict || !self.has_rowid) && self.primary().is_some_and(is_in);
      say(is_never_null != column.null, "null", shown());
      let own = |word: Option<Storage>| Check {
        word,
        ..Check::of(column.name, column.kind.storage())
      };
      if !column.unchecked {
        let storage = Some(column.kind.storage());
        let mut words = checks
          .iter()
          .filter(|check| check.of == column.name)
          .filter_map(|check| check.word);
        let is_right = words.all(|word| column.kind.is_checked() && Some(word) == storage);
        let is_there = !column.kind.is_checked() || checks.contains(&&own(storage));
        say(is_right && is_there, "check", shown())
      }
      if column.values_checked {
        say(
          checks.contains(&&Check::of_values(column)),
          "values",
          shown(),
        )
      }
    }
    if table.is_view {
      return rows;
    }

    let name = |n: &usize| table.columns[*n].name;
    let listed = |all: &mut dyn Iterator<Item = String>| all.collect::<Vec<_>>().join(", ");
    let made = self.made();
    let holds_apart = |names: &[usize]| {
      let names: BTreeSet<_> = names.iter().map(name).collect();
      made.iter().any(|index| {
        let own = &index.parts[..index.own];
        let is_plain = own.iter().all(|(part, _)| matches!(part, Part::Column(_)));
        let own: BTreeSet<_> = own.iter().map(|(part, _)| part.name()).collect();
        index.is_unique && !index.is_partial && is_plain && own == names
      })
    };
    let shown = |(pins, order): &wanted::Index| {
      let pins = pins.iter().map(|n| table.spelled(*n));
      let order = order.iter().map(|(n, falls)| {
        let falls = if *falls { " desc" } else { "" };
        table.spelled(*n) + falls
      });
      listed(&mut pins.chain(order))
    };
    let is_served = |(pins, order): &wanted::Index| {
      made.iter().any(|index| {
        if index.is_partial || index.parts.len() < pins.len() + order.len() {
          return false;
        }
        let (first, rest) = index.parts.split_at(pins.len());
        let is_pinned = |n| first.iter().any(|(part, _)| *part == Part::Column(name(n)));
        let mut turned = BTreeSet::new();
        let goes_on = order.iter().zip(rest).all(|((n, falls), (part, real))| {
          turned.insert(falls != real);
          *part == Part::Column(name(n))
        });
        pins.iter().all(is_pinned) && goes_on && turned.len() < 2
      })
    };
    let by_key = (vec![], table.key.iter().map(|n| (*n, false)).collect());
    let uniques = table.uniques.iter().map(|one| ("unique", one));
    for (word, one) in uniques.chain([("key", &by_key)]) {
      let is_there = holds_apart(&wanted::columns(one));
      say(is_there, word, shown(one));
      // whatever makes it makes its order too
      say(
        !is_there || one.1.is_empty() || is_served(one),
        "index",
        shown(one),
      )
    }
    for index in &table.indexes {
      say(is_served(index), "index", shown(index))
    }

    for to in table.references.iter().filter(|to| to.enforced) {
      let wanted = to.names.iter().map(name).zip(to.its.iter().copied());
      let mut wanted: Vec<_> = wanted.collect();
      wanted.sort_unstable();
      let is_it = |link: &Link| link.to == to.to && link.read() == wanted;
      let shown = listed(&mut to.names.iter().map(|n| table.spelled(*n)));
      say(self.links.iter().any(is_it), "reference", shown);
      say(self.foreign_keys, "setting", "foreign_keys".into())
    }
    rows
  }

  /// The SQL that makes it.
  pub(crate) fn sql(&self, table: &Table, dice: &mut Dice) -> String {
    let part = table.part.map(|part| quoted(part) + ".");
    let part = part.unwrap_or_default();
    let mut sql = format!(
      "PRAGMA foreign_keys = {};\n",
      if self.foreign_keys { "on" } else { "off" }
    );
    if table.is_view {
      let columns = self.columns.iter().enumerate();
      let made = columns.clone().map(|(n, real)| format!("c{n} {}", real.ty));
      sql += &format!("CREATE TABLE {part}beneath ({});\n", joined(made));
      let shown = columns.map(|(n, real)| {
        // an expression has no type, and neither has a column without one
        let is_reckoned = real.ty.is_empty() && dice.is_one_of(2);
        let column = if is_reckoned {
          format!("max(c{n}, 1)")
        } else {
          format!("c{n}")
        };
        format!("{column} AS {}", said(real.name, dice))
      });
      let shown = joined(shown);
      let name = said(table.name, dice);
      return sql + &format!("CREATE VIEW {part}{name} AS SELECT {shown} FROM beneath;\n");
    }
    for (name, key) in FAR {
      let key = joined(key.iter().map(|name| quoted(name)));
      sql += &format!(
        "CREATE TABLE {part}{} (a, \"b c\", PRIMARY KEY ({key}));\n",
        quoted(name)
      )
    }
    let columns = self.columns.iter().map(|real| {
      let mut line = format!("{} {}", said(real.name, dice), real.ty);
      if !real.null {
        line += " NOT NULL"
      }
      for check in &real.checks {
        let label = quoted(&check.label());
        line += &loose(&format!(" CONSTRAINT {label} CHECK ({})", check.test), dice)
      }
      // a value of an enum that is in none of its checks
      line + dice.pick(&["", "", "", " DEFAULT 'done'", " DEFAULT 'In review'"])
    });
    let mut lines: Vec<_> = columns.collect();
    let mut behind = String::new();
    for (n, made) in self.indexes.iter().enumerate() {
      let parts = made.parts.iter().map(|(part, falls)| {
        let name = said(part.name(), dice);
        let way = if *falls {
          " DESC"
        } else {
          dice.pick(&["", " ASC"])
        };
        match part {
          Part::Column(_) => format!("{name}{}{way}", dice.pick(&["", " COLLATE binary"])),
          Part::Folded(_) => format!("{name} COLLATE NOCASE{way}"),
          Part::Reckoned(_) => format!("abs({name}){way}"),
        }
      });
      let parts = joined(parts);
      match made.way {
        Way::Primary => lines.push(format!("PRIMARY KEY ({parts})")),
        Way::Constraint => lines.push(format!("UNIQUE ({parts})")),
        way => {
          let unique = if way == Way::Unique { "UNIQUE " } else { "" };
          let rows = if made.is_partial { " WHERE 1 = 1" } else { "" };
          let of = said(table.name, dice);
          behind += &format!("CREATE {unique}INDEX {part}i{n} ON {of} ({parts}){rows};\n")
        }
      }
    }
    for link in &self.links {
      let (names, its): (Vec<_>, Vec<_>) = link.pairs.iter().copied().unzip();
      let names = joined(names.into_iter().map(|name| said(name, dice)));
      let its = if link.is_bare {
        String::new()
      } else {
        format!(" ({})", joined(its.iter().map(|name| said(name, dice))))
      };
      let to = said(link.to, dice);
      let more = dice.pick(&["", " ON DELETE CASCADE", " DEFERRABLE INITIALLY DEFERRED"]);
      lines.push(format!("FOREIGN KEY ({names}) REFERENCES {to}{its}{more}"))
    }
    let mut ends = vec![];
    ends.extend(self.is_strict.then_some("STRICT"));
    ends.extend((!self.has_rowid).then_some("WITHOUT ROWID"));
    let (name, lines) = (said(table.name, dice), lines.join(",\n  "));
    sql += &format!(
      "CREATE TABLE {part}{name} (\n  {lines}\n) {};\n",
      ends.join(", ")
    );
    sql + &behind
  }
}

impl Check {
  fn of_values(column: &Column) -> Self {
    let name = quoted(column.name);
    let test = column.kind.test.replace("(c", &format!("({name}"));
    Self {
      of: column.name,
      word: None,
      test: test.replace(" c ", &format!(" {name} ")),
    }
  }

  fn of(name: &'static str, storage: Storage) -> Self {
    let mut test = String::new();
    form::condition(name, storage, Global, &mut test).unwrap();
    Self {
      of: name,
      word: Some(storage),
      // where cribble wants none, one stands there all the same
      test: if test.is_empty() { "1".into() } else { test },
    }
  }

  fn label(&self) -> String {
    match self.word {
      Some(word) => CheckName::new(self.of, word).to_string(),
      None => CheckName::of_values(self.of).to_string(),
    }
  }
}

fn joined(all: impl Iterator<Item = String>) -> String {
  all.collect::<Vec<_>>().join(", ")
}

/// A name in one of the ways in which SQLite reads it.
fn said(name: &str, dice: &mut Dice) -> String {
  let name = match dice.roll(4) {
    0 => name.to_ascii_uppercase(),
    _ => name.to_owned(),
  };
  let is_word = ["select", "check", "constraint", "order"].contains(&&*name.to_ascii_lowercase());
  match dice.roll(4) {
    0 if spelled(&name) == name && !is_word => name,
    1 => format!("`{name}`"),
    2 => format!("[{name}]"),
    _ => quoted(&name),
  }
}

/// The same with other blanks, and outside of quotes in other letters.
fn loose(sql: &str, dice: &mut Dice) -> String {
  let (mut out, mut quote) = (String::new(), None);
  let is_loud = dice.is_one_of(3);
  for c in sql.chars() {
    match (quote, c) {
      (Some(end), _) => {
        quote = (c != end).then_some(end);
        out.push(c)
      }
      (_, '"' | '\'') => {
        quote = Some(c);
        out.push(c)
      }
      (_, ' ') => out += dice.pick(&[" ", " ", "  ", "\n", "\t", "\r\n    "]),
      (_, '(' | ')' | ',') => {
        out.push(c);
        out += dice.pick(&["", "", " "])
      }
      _ => out.push(if is_loud { c.to_ascii_uppercase() } else { c }),
    }
  }
  out
}
