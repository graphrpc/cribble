use super::*;
use cribble_testkit::memory::Metered;
use std::{
  alloc::Global,
  collections::HashMap,
  format,
  string::{String, ToString},
};

fn name(column: &str, word: &str) -> String {
  CheckName::new(column, word.parse().unwrap()).to_string()
}

fn holds(column: &str, word: &str) -> String {
  let mut out = String::new();
  condition(column, word.parse().unwrap(), Global, &mut out).unwrap();
  assert_eq!(out.is_empty(), !is_checked(word.parse().unwrap()), "{word}");
  out
}

/// Each letter as it lies in databases. A line that changes here is a break.
#[test]
fn names_are_frozen() {
  let long = "a_column_of_twenty_nine_bytes";
  for (column, word, whole) in [
    ("seen", "unix-ms", "cribble seen unix-ms"),
    ("taken at", "unix-ms", "cribble taken_at~0ae054bd unix-ms"),
    ("1st", "bool", "cribble 1st~176bc8cb bool"),
    ("größe", "u64", "cribble gr__e~f58140da u64"),
    ("", "bool", "cribble ~84222325 bool"),
    (
      long,
      "decimal(1292913983,65535)",
      "cribble a_column_of_twenty_nine_bytes decimal(1292913983,65535)",
    ),
    (
      "a_column_of_twenty_nine_bytes1",
      "decimal(1292913983,65535)",
      "cribble a_column_of_twenty_n~fa033d93 decimal(1292913983,65535)",
    ),
  ] {
    assert_eq!(name(column, word), whole);
  }
}

#[test]
fn names() {
  let words = [
    "bool",
    "u64",
    "unix-s",
    "unix-ms",
    "text-number",
    "decimal(38,8)",
    "blob(4294967295)",
  ];
  // the first five are plain, and half of the names have no others: those get long too
  let letters = [
    "a", "B", "_", "7", "column", "é", " ", "\"", "~", "日本", "unix-ms",
  ];
  let (mut seen, mut seed) = (HashMap::<String, (String, &str)>::new(), 9u64);
  for _ in 0..300_000 {
    let mut column = String::new();
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let (word, mut left) = (words[(seed >> 40) as usize % words.len()], seed >> 20);
    let kinds = if seed >> 63 == 0 { 5 } else { letters.len() };
    for _ in 0..1 + seed as usize % 16 {
      column.push_str(letters[left as usize % kinds]);
      left = (left / 11) ^ (seed.rotate_left(left as u32 % 64) >> 8);
    }
    let name = name(&column, word);
    assert!(name.len() <= 63 && name.is_ascii(), "{name}");
    let plain = column.chars().all(is_letter) && !column.as_bytes()[0].is_ascii_digit();
    let stands = plain
      && name
        .strip_prefix("cribble ")
        .is_some_and(|n| n.starts_with(&column));
    assert_eq!(stands, !name.contains('~'), "{column:?} is {name}");
    if let Some(other) = seen.insert(name.clone(), (column.clone(), word)) {
      assert_eq!(other, (column, word), "two are {name}");
    }
  }
  assert!(seen.len() > 200_000, "{}", seen.len());
}

/// In whatever form, a name shows a plain column whole or has 63 bytes. 29 letters are always shown,
/// and at least 20 of a longer one.
#[test]
fn each_word_leaves_room() {
  let (most, scale) = (u32::MAX, u16::MAX);
  let storages = [
    Storage::Bool,
    Storage::I64,
    Storage::F64,
    Storage::Text,
    Storage::blob(most),
    Storage::signed(most),
    Storage::decimal(1_292_913_983, scale),
    Storage::decimal_i128(scale),
    Storage::coefficient(scale),
    Storage::TextNumber,
    Storage::UnixS,
    Storage::UnixMs,
    Storage::UnixUs,
    Storage::UnixNs,
  ];
  // no word has a q
  let least = |letters| {
    let column = "q".repeat(letters);
    let shown = storages.map(|storage| {
      let name = CheckName::new(&column, storage).to_string();
      let (len, shown) = (name.len(), name.matches('q').count());
      assert!(len == 63 || len < 63 && shown == letters, "{name}");
      shown
    });
    shown.into_iter().min().unwrap()
  };
  assert_eq!([29, 30, 100].map(least), [29, 20, 20]);
  assert_eq!([SHOWN, SHOWN - HASH], [29, 20]);
}

/// The same for the conditions: they were written down by hand, not printed.
#[test]
fn conditions_are_frozen() {
  let bytes = r#"typeof("c") IN ('blob', 'null') AND length("c") = "#;
  let number = r#"typeof("c") IN ('integer', 'null')"#;
  for (word, whole) in [
    ("bool", format!(r#"{number} AND "c" IN (0, 1)"#)),
    ("u64", format!("{bytes}8")),
    ("i128", format!("{bytes}16")),
    ("blob(16)", format!("{bytes}16")),
    (
      "i65",
      format!(r#"{bytes}9 AND "c" BETWEEN x'7F0000000000000000' AND x'80FFFFFFFFFFFFFFFF'"#),
    ),
    (
      "u70",
      format!(r#"{bytes}9 AND "c" BETWEEN x'000000000000000000' AND x'3FFFFFFFFFFFFFFFFF'"#),
    ),
    (
      "i71",
      format!(r#"{bytes}9 AND "c" BETWEEN x'400000000000000000' AND x'BFFFFFFFFFFFFFFFFF'"#),
    ),
    (
      "decimal(20,8)",
      format!(
        r#"{bytes}11 AND "c" BETWEEN x'00087A9438A1D29CF00001' AND x'0008856BC75E2D630FFFFF'"#
      ),
    ),
    (
      "decimal(*,8)",
      format!(r#"{bytes}18 AND substr("c", 1, 2) = x'0008'"#),
    ),
    ("coefficient(8)", number.into()),
    ("unix-s", number.into()),
    ("unix-ms", number.into()),
    ("unix-us", number.into()),
    ("unix-ns", number.into()),
    (
      "text-number",
      concat!(
        r#"typeof("c") IN ('text', 'null') AND instr("c", char(0)) = 0 AND "#,
        r#""c" NOT GLOB '*[^-.0-9]*' AND "c" GLOB '*[0-9]' AND "c" NOT GLOB '?*-*' AND "#,
        r#""c" NOT GLOB '*.*.*' AND "c" NOT GLOB '*.*0' AND "#,
        r#"ltrim("c", '-') NOT GLOB '0[0-9]*' AND ltrim("c", '-') NOT GLOB '.*' "#,
        r#"AND "c" NOT GLOB '-0' "#,
        r#"AND (instr("c", '.') = 0 OR length("c") - instr("c", '.') <= 65535) "#,
        r#"AND length("c") <= 65538"#,
      )
      .into(),
    ),
    ("i64", String::new()),
    ("f64", String::new()),
    ("text", String::new()),
    ("blob", String::new()),
  ] {
    assert_eq!(holds("c", word), whole, "{word}");
  }
  assert!(holds(r#"a "b""#, "bool").starts_with(r#"typeof("a ""b""") IN"#));
}

/// The ends of a decimal that no `i128` holds are those of as many nines.
#[test]
fn a_wide_decimal() {
  let nines = Holds::decimal(76, 18);
  let ends = ["-", ""].map(|sign| {
    let end = NumberBuf::parse(&format!("{sign}{}", "9".repeat(76)), 76).unwrap();
    let mut cell = [0; 34];
    stored::write(end.as_number().over(18), nines, &mut cell).unwrap();
    cell.iter().map(|b| format!("{b:02X}")).collect::<String>()
  });
  let whole = holds("c", "decimal(76,18)");
  assert!(whole.ends_with(&format!(
    r#"= 34 AND "c" BETWEEN x'{}' AND x'{}'"#,
    ends[0], ends[1]
  )));

  let run = |alloc: &Metered| {
    let mut out = String::new();
    condition("c", Storage::decimal(76, 18), alloc, &mut out).map(|_| out)
  };
  let all = Metered::granting_all();
  assert_eq!(run(&all), Ok(whole));
  assert!((0..all.asked()).all(|n| run(&Metered::without(n)).is_err()));
  assert!(all.asked() > 1 && all.held() == 0);
}
