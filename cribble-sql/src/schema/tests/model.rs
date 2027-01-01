//! Schemas of these tests' own making, and the rules once more, by another hand: nothing here uses
//! what the crate reads or writes with.
use std::{
  borrow::ToOwned,
  collections::{BTreeMap, BTreeSet},
  format,
  string::{String, ToString},
  vec::Vec,
};

pub(super) struct Dice(pub(super) u64);

impl Dice {
  /// One of so many numbers, from 0.
  pub(super) fn roll(&mut self, of: usize) -> usize {
    self.0 = self
      .0
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1);
    (self.0 >> 33) as usize % of
  }

  fn pick<'a, T: ?Sized>(&mut self, all: &[&'a T]) -> &'a T {
    all[self.roll(all.len())]
  }

  fn is_one_of(&mut self, of: usize) -> bool {
    self.roll(of) == 0
  }
}

/// The words of a schema, and what else is hard to tell from one.
const NAMES: [&str; 44] = [
  "table",
  "view",
  "entity",
  "revision",
  "elements",
  "of",
  "member",
  "present",
  "parent",
  "element",
  "position",
  "value",
  "list",
  "set",
  "column",
  "storage",
  "i64",
  "holds",
  "max",
  "length",
  "enum",
  "open",
  "null",
  "not-null",
  "unchecked",
  "was",
  "key",
  "unique",
  "index",
  "by",
  "desc",
  "nulls",
  "first",
  "reference",
  "to",
  "enforced",
  "_",
  "A",
  "a b",
  "a\"b",
  "\"\"",
  "a.b",
  "é, (ü)",
  "1a",
];

fn spelled(name: &str) -> String {
  let is_letter = |c: char| c == '_' || c.is_ascii_alphabetic();
  let is_plain =
    name.starts_with(is_letter) && name.chars().all(|c| is_letter(c) || c.is_ascii_digit());
  if is_plain {
    name.to_owned()
  } else {
    format!("\"{}\"", name.replace('"', "\"\""))
  }
}

fn listed<'a>(names: impl IntoIterator<Item = &'a str>) -> String {
  let names: Vec<_> = names.into_iter().map(spelled).collect();
  format!("({})", names.join(", "))
}

/// Some of these, each at most once.
fn some<'a>(dice: &mut Dice, all: &[&'a str], most: usize) -> Vec<&'a str> {
  let (mut left, mut some) = (all.to_vec(), Vec::new());
  while some.is_empty() || (some.len() < most && !left.is_empty() && dice.roll(2) == 0) {
    some.push(left.remove(dice.roll(left.len())))
  }
  some
}

fn was(dice: &mut Dice) -> String {
  if dice.roll(6) > 0 {
    return String::new();
  }
  format!(" was {}", listed(some(dice, &NAMES, 3)))
}

/// The way to a member, with the earlier names of its steps.
fn way(dice: &mut Dice) -> String {
  let steps: Vec<_> = (0..1 + dice.roll(3)).map(|_| dice.pick(&NAMES)).collect();
  let way = steps
    .iter()
    .map(|name| spelled(name))
    .collect::<Vec<_>>()
    .join(".");
  if dice.roll(5) > 0 {
    return way;
  }
  let first = dice.roll(steps.len());
  let was = (0..steps.len()).map(|n| {
    if n == first || dice.is_one_of(3) {
      listed(some(dice, &NAMES, 2))
    } else {
      "()".to_owned()
    }
  });
  format!("{way} was {}", was.collect::<Vec<_>>().join("."))
}

/// Each form with what may stand behind it, and whether a check of the values can say more. An `=`
/// stands before a form that has a check of its own.
const FORMS: [(&str, &[(&str, bool)]); 15] = [
  (
    "i64",
    &[
      ("", false),
      (" holds u8", true),
      (" holds u64", true),
      (" holds i32", true),
      (" holds i128", false),
      (" holds flags(7)", true),
      (" enum", true),
      (" enum open", false),
      (" holds u32 enum", true),
    ],
  ),
  (
    "=u64",
    &[("", false), (" holds u63", true), (" holds u8", true)],
  ),
  (
    "=i65",
    &[("", false), (" holds i64", true), (" holds u64", true)],
  ),
  ("=u65536", &[("", false), (" holds u128", true)]),
  (
    "=decimal(18,8)",
    &[("", false), (" holds decimal(9,8)", true)],
  ),
  (
    "=decimal(*,8)",
    &[("", false), (" holds decimal(38,8)", true)],
  ),
  (
    "=coefficient(2)",
    &[
      ("", false),
      (" holds decimal(18,2)", true),
      (" holds decimal(38,2)", false),
    ],
  ),
  (
    "=text-number",
    &[
      ("", false),
      (" holds i128", false),
      (" holds decimal(*,3)", false),
    ],
  ),
  (
    "text",
    &[
      ("", false),
      (" max 80", true),
      (" length 26", true),
      (" enum", true),
      (" enum open", false),
      (" max 5 enum", true),
      (" length 5 enum", true),
      (" max 5 enum open", false),
    ],
  ),
  ("blob", &[("", false), (" max 1000", true)]),
  ("=blob(16)", &[("", false)]),
  ("=bool", &[("", false)]),
  ("f64", &[("", false)]),
  ("=unix-ms", &[("", false)]),
  ("=unix-ns", &[("", false)]),
];

/// What a column has behind its name, whether it can be null, and the lines of its values.
fn column(
  dice: &mut Dice,
  rows: bool,
  list: Option<bool>,
  view: bool,
  key: bool,
) -> (String, bool, String) {
  let mut said = String::new();
  let mut only = None;
  let (has_row, has_element) = match (rows, list.is_some()) {
    (true, true) => [(true, true), (true, false), (false, true)][dice.roll(3)],
    sides => sides,
  };
  if has_row {
    let is_there = dice.is_one_of(5);
    only = is_there.then_some("=bool");
    said = format!(
      " {} {}",
      if is_there { "present" } else { "member" },
      way(dice)
    );
  }
  if has_element {
    let (word, form) = match dice.roll(6) {
      0 if only.is_none() && list == Some(true) => (" position".to_owned(), Some("i64")),
      1 | 2 => (format!(" parent {}", way(dice)), only),
      3 => (" value".to_owned(), only),
      4 if only != Some("i64") => (" value-present".to_owned(), Some("=bool")),
      5 if only != Some("i64") => (format!(" element-present {}", way(dice)), Some("=bool")),
      _ => (format!(" element {}", way(dice)), only),
    };
    said += &word;
    only = form;
  }
  let forms: Vec<_> = FORMS
    .iter()
    .filter(|(form, _)| only.is_none_or(|only| only == *form))
    .collect();
  let (form, behind) = forms[dice.roll(forms.len())];
  let (mut behind, can_be_checked) = match only {
    Some("i64") => ("", false),
    _ => behind[dice.roll(behind.len())],
  };
  let mut names = some(dice, &NAMES, 4);
  names.sort_unstable();
  // the names say it themselves
  let is_needless = match behind {
    " max 5 enum" => names.iter().all(|name| name.len() <= 5),
    " length 5 enum" => names.iter().all(|name| name.len() == 5),
    _ => false,
  };
  if is_needless {
    behind = " enum"
  }
  let null = !key && dice.is_one_of(2);
  said += &format!(" storage {}{behind}", form.trim_start_matches('='));
  said += if null { " null" } else { " not-null" };
  if form.starts_with('=') && !view && dice.is_one_of(3) {
    said += " unchecked"
  }
  if can_be_checked && !view && dice.is_one_of(2) {
    said += " values-checked"
  }
  let mut values = String::new();
  if behind.contains("enum") {
    let mut number = dice.roll(3);
    for name in names {
      let stored = if *form == "i64" {
        format!(" {number}")
      } else {
        String::new()
      };
      values += &format!("    value {}{stored}{}\n", spelled(name), was(dice));
      number += 1 + dice.roll(1000)
    }
  }
  (said, null, values)
}

/// Any schema, as cribble has to write it.
pub(super) fn schema(dice: &mut Dice) -> String {
  let mut tables = BTreeMap::new();
  for _ in 0..dice.roll(4) {
    let part = dice.is_one_of(3).then(|| dice.pick(&NAMES));
    let name = (part, dice.pick(&NAMES));
    let is_view = dice.is_one_of(4);
    tables.insert(name, table(dice, name, is_view));
  }
  let mut text = "cribble-schema 1\n".to_owned();
  for (table, columns) in tables.values() {
    text += table;
    let mut references = BTreeMap::new();
    let is_view = table.starts_with("view");
    for _ in 0..if is_view { 0 } else { dice.roll(3) } {
      let to = dice.roll(tables.len());
      let Some((to, (_, there))) = tables.iter().nth(to) else {
        continue;
      };
      let (mut mine, mut its) = (some(dice, columns, 3), some(dice, there, 3));
      mine.truncate(its.len());
      its.truncate(mine.len());
      let (mine, to, its) = (listed(mine), path(*to), listed(its));
      let line = format!("  reference {mine} to {to} {its}");
      references.insert(line, if dice.is_one_of(3) { " enforced" } else { "" });
    }
    let lines = references.iter();
    lines.for_each(|(line, end)| text += &format!("{line}{end}\n"))
  }
  text
}

fn path((part, name): (Option<&str>, &str)) -> String {
  let part = part.map(|part| format!("{}.", spelled(part)));
  format!("{}{}", part.unwrap_or_default(), spelled(name))
}

/// A table without its references, and the names of its columns.
fn table(
  dice: &mut Dice,
  name: (Option<&str>, &str),
  is_view: bool,
) -> (String, Vec<&'static str>) {
  let word = if is_view { "view" } else { "table" };
  let mut text = format!("{word} {}\n", path(name));
  let list = dice.is_one_of(2).then(|| dice.is_one_of(2));
  let rows = list.is_none() || dice.is_one_of(3);
  if rows {
    text += &format!("  entity {}", spelled(dice.pick(&NAMES)));
    if dice.is_one_of(4) {
      text += &format!(" revision {}", 1 + dice.roll(70_000))
    }
    text += &format!("{}\n", was(dice))
  }
  if let Some(is_list) = list {
    let kind = if is_list { "list" } else { "set" };
    let of = spelled(dice.pick(&NAMES));
    text += &format!("  elements of {of} member {} {kind}\n", way(dice))
  }
  let mut names = some(dice, &NAMES, 9);
  names.sort_unstable();
  let keys = some(dice, &names, 3);
  let mut nullable = BTreeSet::new();
  for name in &names {
    let (said, null, values) = column(dice, rows, list, is_view, keys.contains(name));
    text += &format!("  column {}{said}\n{values}", spelled(name));
    if null {
      nullable.insert(*name);
    }
  }
  if is_view {
    return (text, names);
  }
  text += &format!("  key {}\n", listed(keys));
  let mut wants = BTreeSet::new();
  for _ in 0..dice.roll(5) {
    // both are written alike, and those that say more of the rows stand first
    let word = ["unique", "index"][dice.roll(2)];
    let all = some(dice, &names, 6);
    let (pins, keys) = all.split_at(1 + dice.roll(all.len()));
    let key = |name: &&str| {
      let turn = if dice.is_one_of(2) { " desc" } else { "" };
      let nulls = match nullable.contains(name) {
        true if dice.is_one_of(2) => " nulls first",
        true => " nulls last",
        false => "",
      };
      format!("{}{turn}{nulls}", spelled(name))
    };
    let keys: Vec<_> = keys.iter().map(key).collect();
    let order = if keys.is_empty() {
      String::new()
    } else {
      format!(" by ({})", keys.join(", "))
    };
    let line = format!("  {word} {}{order}\n", listed(pins.iter().copied()));
    wants.insert((word == "index", line));
  }
  wants.iter().for_each(|(_, line)| text += line);
  (text, names)
}

/// The name with which a text begins, and what is behind it. `Err`: it is not spelled so.
fn name(text: &str) -> Result<(String, &str), String> {
  let mut end = 0;
  if text.starts_with('"') {
    let mut inside = false;
    for (n, c) in text.char_indices() {
      inside ^= c == '"';
      let next = text[n + c.len_utf8()..].starts_with('"');
      if !inside && !next {
        end = n + 1;
        break;
      }
    }
  } else {
    end = text
      .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
      .unwrap_or(text.len())
  }
  let (own, rest) = text.split_at(end);
  let bare = own.strip_prefix('"').and_then(|own| own.strip_suffix('"'));
  let said = bare.map_or(own.to_owned(), |own| own.replace("\"\"", "\""));
  if said.is_empty() || said.chars().any(char::is_control) || spelled(&said) != own {
    return Err(format!("{own:?} is no name, or not spelled so"));
  }
  Ok((said, rest))
}

/// Names parsed from a parenthesised list, each with its trailing order clause, and the rest.
type Bracketed<'a> = (Vec<(String, &'a str)>, &'a str);

/// The names in brackets with which a text begins, each with what an order says of it.
fn in_brackets(text: &str) -> Result<Bracketed<'_>, String> {
  let mut rest = text.strip_prefix('(').ok_or("no list")?;
  let mut names = Vec::new();
  loop {
    let (one, more) = name(rest)?;
    let end = more.find([',', ')']).ok_or("a list has no end")?;
    let (between, more) = more.split_at(end);
    names.push((one, between));
    let is_known = [
      "",
      " desc",
      " nulls first",
      " nulls last",
      " desc nulls first",
      " desc nulls last",
    ];
    if !is_known.contains(&between) {
      return Err(format!("{between:?} in a list"));
    }
    if let Some(more) = more.strip_prefix(')') {
      return Ok((names, more));
    }
    rest = more.strip_prefix(", ").ok_or("no blank behind a comma")?
  }
}

/// Whether the names of an enum say how long a text is that has only them, and it is said once more.
fn is_said_twice<'t>(form: &str, values: impl Iterator<Item = &'t str>) -> bool {
  let words: Vec<_> = form.split(' ').collect();
  let ["text", word, most, "enum", null, ..] = words[..] else {
    return false;
  };
  let mut lens = values.map(|value| name(value).map_or(0, |(name, _)| name.len()));
  let most = most.parse::<usize>().unwrap_or(0);
  null != "open" && lens.all(|len| len == most || (len < most && word == "max"))
}

/// Skips a `way` (dotted names with optional ` was (...)` clauses) and returns the rest.
fn skip_way(mut rest: &str) -> Result<&str, String> {
  rest = name(rest)?.1;
  while let Some(more) = rest.strip_prefix('.') {
    rest = name(more)?.1;
  }
  if let Some(mut more) = rest.strip_prefix(" was ") {
    loop {
      more = if let Some(after) = more.strip_prefix("()") {
        after
      } else {
        in_brackets(more)?.1
      };
      match more.strip_prefix('.') {
        Some(next) => more = next,
        None => return Ok(more),
      }
    }
  }
  Ok(rest)
}

/// Whether it is spelled as cribble would spell it, as far as names, order, repetition, the nulls of a
/// key, what a reference leads to, and lengths go.
pub(super) fn is_right(text: &str) -> Result<(), String> {
  let rises = |last: &Option<String>, next: &str| last.as_deref().is_none_or(|last| last < next);
  let mut lines = text.strip_suffix('\n').ok_or("no end")?.split('\n');
  if lines.next() != Some("cribble-schema 1") {
    return Err("no first line".to_string());
  }
  let mut tables: BTreeMap<(Option<String>, String), Vec<String>> = BTreeMap::new();
  let mut references = Vec::new();
  let mut lines = lines.peekable();
  while let Some(line) = lines.next() {
    let place = line
      .strip_prefix("table ")
      .or(line.strip_prefix("view "))
      .ok_or("no table")?;
    let is_view = line.starts_with("view");
    let whole = |place| {
      let (first, rest) = name(place)?;
      Ok::<_, String>(match rest.strip_prefix('.') {
        Some(rest) => name(rest).map(|(name, rest)| ((Some(first), name), rest))?,
        None => ((None, first), rest),
      })
    };
    let (table, rest) = whole(place)?;
    if !rest.is_empty() {
      return Err(format!("{line}: trailing text behind table name"));
    }
    let last = tables.last_key_value();
    if last.is_some_and(|(before, _)| *before >= table) {
      return Err(format!("{line}: this table comes before the last"));
    }
    let (mut columns, mut kind) = (Vec::<String>::new(), 0);
    let (mut has_rows, mut has_list) = (false, None::<bool>);
    let mut nullable = BTreeSet::new();
    let (mut value, mut last) = (None::<(u64, String)>, None::<String>);
    while let Some(line) = lines.next_if(|line| line.starts_with(' ')) {
      let words = [
        "  entity ",
        "  elements of ",
        "  column ",
        "    value ",
        "  key ",
        "  unique ",
        "  index ",
        "  reference ",
      ];
      let which = words
        .iter()
        .position(|word| line.starts_with(word))
        .ok_or(line)?;
      let rest = &line[words[which].len()..];
      let at = if which == 3 { 3 } else { which + 1 };
      let may_stay = at == 3 || at > 5;
      if at < kind || (at == kind && !may_stay) || (is_view && at > 4) {
        return Err(format!("{line}: it does not belong here"));
      }
      if at > kind {
        last = None
      }
      kind = at;
      match which {
        0 => {
          _ = name(rest)?;
          has_rows = true
        }
        1 => {
          _ = name(rest)?;
          has_list = Some(rest.ends_with(" list"))
        }
        2 => {
          let (one, rest) = name(rest)?;
          if columns.last().is_some_and(|last| *last >= one) {
            return Err(format!("{line}: this column comes before the last"));
          }
          // no name stands behind the form
          let (role, form) = rest.rsplit_once(" storage ").ok_or("no form")?;
          let (has_row_role, after_row) = if let Some(more) = role
            .strip_prefix(" member ")
            .or_else(|| role.strip_prefix(" present "))
          {
            (true, skip_way(more)?)
          } else {
            (false, role)
          };
          let (has_elem_role, is_position, tail) = if after_row.is_empty() {
            (false, false, after_row)
          } else if let Some(more) = after_row
            .strip_prefix(" element ")
            .or_else(|| after_row.strip_prefix(" element-present "))
            .or_else(|| after_row.strip_prefix(" parent "))
          {
            (true, false, skip_way(more)?)
          } else if let Some(more) = after_row.strip_prefix(" position") {
            (true, true, more)
          } else if let Some(more) = after_row
            .strip_prefix(" value-present")
            .or_else(|| after_row.strip_prefix(" value"))
          {
            (true, false, more)
          } else {
            return Err(format!("{line}: unknown column role"));
          };
          if !tail.is_empty()
            || (has_row_role && !has_rows)
            || (has_elem_role && has_list.is_none())
            || (!has_row_role && !has_elem_role)
            || (is_position && has_list != Some(true))
          {
            return Err(format!("{line}: column role does not match section"));
          }
          if form.split(' ').any(|word| word == "null") {
            nullable.insert(one.clone());
          }
          let values = lines
            .clone()
            .map_while(|line| line.strip_prefix("    value "));
          if form.starts_with("blob length ") || is_said_twice(form, values) {
            return Err(format!("{line}: a length that is said already"));
          }
          columns.push(one);
          value = None
        }
        3 => {
          let (one, rest) = name(rest)?;
          let number = rest
            .trim_start()
            .split(' ')
            .next()
            .and_then(|word| word.parse().ok());
          // by the number alone where there is one
          let next = (
            number.unwrap_or(0),
            if number.is_some() { String::new() } else { one },
          );
          if value.as_ref().is_some_and(|last| *last >= next) {
            return Err(format!("{line}: this value comes before the last"));
          }
          value = Some(next)
        }
        _ => {
          let (pins, rest) = in_brackets(rest)?;
          let keys = match rest.strip_prefix(" by ") {
            Some(keys) => in_brackets(keys)?.0,
            None => Vec::new(),
          };
          if pins.iter().any(|(_, said)| !said.is_empty()) {
            return Err(format!("{line}: an order of what stands in none"));
          }
          let says =
            |(name, said): &(String, &str)| said.contains("nulls") == nullable.contains(name);
          if !keys.iter().all(says) {
            return Err(format!("{line}: the nulls of a key"));
          }
          let names: Vec<_> = pins.into_iter().chain(keys).map(|(name, _)| name).collect();
          if let Some(other) = names.iter().find(|name| !columns.contains(name)) {
            return Err(format!("{line}: no column {other}"));
          }
          if which == 4 && names.iter().any(|name| nullable.contains(name)) {
            return Err(format!("{line}: a key that can be null"));
          }
          let is_twice =
            |names: &[String]| (1..names.len()).any(|n| names[..n].contains(&names[n]));
          if is_twice(&names) {
            return Err(format!("{line}: a column twice"));
          }
          if which == 7 {
            let to = rest.strip_prefix(" to ").ok_or("a reference to nothing")?;
            let (to, rest) = whole(to)?;
            let its = in_brackets(rest.strip_prefix(' ').ok_or("no columns")?)?.0;
            if its.iter().any(|(_, said)| !said.is_empty()) {
              return Err(format!("{line}: an order of what stands in none"));
            }
            let its: Vec<_> = its.into_iter().map(|(name, _)| name).collect();
            if its.len() != names.len() || is_twice(&its) {
              return Err(format!("{line}: these are not each one's other"));
            }
            references.push((line, to, its))
          }
          let text = line.strip_suffix(" enforced").unwrap_or(line);
          if !rises(&last, text) {
            return Err(format!("{line}: this comes before the last"));
          }
          last = Some(text.to_owned())
        }
      }
    }
    if columns.is_empty() || (kind < 5 && !is_view) {
      return Err(format!("{line}: it has no column, or no key"));
    }
    tables.insert(table, columns);
  }
  for (line, to, its) in references {
    let there = tables.get(&to);
    if !there.is_some_and(|there| its.iter().all(|name| there.contains(name))) {
      return Err(format!("{line}: there is nothing of that name"));
    }
  }
  Ok(())
}
