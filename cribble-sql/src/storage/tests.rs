use super::*;
use cribble::Holds;
use std::{format, string::ToString, vec::Vec};

/// Each word as it lies in databases. A line that changes here is a break.
const WORDS: [(Storage, &str); 21] = [
  (Storage::Bool, "bool"),
  (Storage::I64, "i64"),
  (Storage::F64, "f64"),
  (Storage::Text, "text"),
  (Storage::BLOB, "blob"),
  (Storage::blob(0), "blob(0)"),
  (Storage::blob(16), "blob(16)"),
  (Storage::unsigned(64), "u64"),
  (Storage::unsigned(u32::MAX), "u4294967295"),
  (Storage::signed(65), "i65"),
  (Storage::signed(256), "i256"),
  (Storage::decimal(18, 8), "decimal(18,8)"),
  (
    Storage::decimal(MOST_DIGITS, u16::MAX),
    "decimal(1292913983,65535)",
  ),
  (Storage::decimal(0, 0), "decimal(0,0)"),
  (Storage::decimal_i128(8), "decimal(*,8)"),
  (Storage::coefficient(8), "coefficient(8)"),
  (Storage::TextNumber, "text-number"),
  (Storage::UnixS, "unix-s"),
  (Storage::UnixMs, "unix-ms"),
  (Storage::UnixUs, "unix-us"),
  (Storage::UnixNs, "unix-ns"),
];

#[test]
fn words_are_frozen() {
  for (form, word) in WORDS {
    assert_eq!(form.to_string(), word);
    assert_eq!(word.parse(), Ok(form), "{word}");
  }
}

#[test]
fn one_spelling() {
  let wrong = [
    "",
    "Bool",
    "i64 ",
    " i64",
    "u63",
    "i32",
    "i63",
    "u064",
    "u+64",
    "i-65",
    "u",
    "i",
    "u4294967296",
    "blob()",
    "blob(0016)",
    "blob(16",
    "blob16)",
    "blob(16))",
    "blob(16,1)",
    "blob(-1)",
    "decimal",
    "decimal(18)",
    "decimal(018,8)",
    "decimal(18, 8)",
    "decimal(18,08)",
    "decimal(18,+8)",
    "decimal(*,65536)",
    "decimal(1292913984,0)",
    "decimal(18,8,1)",
    "decimal(,8)",
    "coefficient",
    "coefficient(*)",
    "coefficient(65536)",
    "coefficient(00)",
    "unix-MS",
    "unix",
    "textnumber",
  ];
  for word in wrong {
    assert_eq!(word.parse::<Storage>(), Err(BadStorage), "{word}");
  }
  // one step off a good word: another word, or none
  let (letters, mut seed, mut read) = (b"0189u6i4(*,)- m", 1u64, 0);
  for _ in 0..100_000 {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let (a, at, to) = (seed >> 33, seed as usize >> 40, seed as usize >> 52);
    let mut word: Vec<u8> = WORDS[a as usize % WORDS.len()].1.into();
    let at = at % word.len();
    match a % 3 {
      0 => word[at] = letters[to % letters.len()],
      1 => word.insert(at, letters[to % letters.len()]),
      _ => drop(word.remove(at)),
    }
    let word = core::str::from_utf8(&word).unwrap();
    if let Ok(form) = word.parse::<Storage>() {
      assert_eq!(form.to_string(), word);
      read += 1
    }
  }
  assert!(read > 5_000, "{read}");
}

#[test]
#[should_panic = "lies in `Storage::I64`"]
fn a_short_unsigned_one() {
  Storage::unsigned(63);
}

#[test]
#[should_panic = "lies in `Storage::I64`"]
fn a_short_signed_one() {
  Storage::signed(64);
}

/// The most digits are the most that cribble has a count of bits for.
#[test]
#[should_panic = "at most 1,292,913,983 digits"]
fn too_many_digits() {
  assert!(Holds::decimal(MOST_DIGITS, 0).bits().is_some());
  Storage::decimal(MOST_DIGITS + 1, 0);
}

#[test]
fn no_value_is_shown() {
  let shown = format!("{:?}", [crate::Param::I64(7), crate::Param::Text("7")]);
  assert!(!shown.contains('7'), "{shown}");
}
