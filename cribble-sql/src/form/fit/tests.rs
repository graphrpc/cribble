use super::*;
use crate::form::tests::{by_cell, form, number, shown};
use core::cmp::Ordering;
use cribble::NumberBuf;
use cribble_testkit::memory::Metered;
use std::{
  alloc::Global,
  format,
  string::{String, ToString},
  vec::Vec,
};

/// A test that an order decides.
type Test = (&'static str, fn(Ordering) -> bool);

const TESTS: [Test; 5] = [
  ("=", Ordering::is_eq),
  ("<", Ordering::is_lt),
  ("<=", Ordering::is_le),
  (">", Ordering::is_gt),
  (">=", Ordering::is_ge),
];

/// Whether a cell passes that test, by where its operand lies. Where that is outside of all cells,
/// each passes or none.
fn passes(cell: Param<'_>, (test, is): Test, at: &Fit<Encoded<'_>>) -> bool {
  match (at, test) {
    (Fit::Exact(c), _) => is(by_cell(cell, c.param())),
    (_, "=") => false,
    (Fit::Between(b), "<" | "<=") => by_cell(cell, b.param()).is_le(),
    (Fit::Between(b), _) => by_cell(cell, b.param()).is_gt(),
    (Fit::Above, _) => test.starts_with('<'),
    (Fit::Below, _) => test.starts_with('>'),
  }
}

fn told(at: &Fit<Encoded<'_>>) -> String {
  match at {
    Fit::Exact(cell) => format!("at {}", shown(cell.param())),
    Fit::Between(cell) => format!("behind {}", shown(cell.param())),
    Fit::Above => "above".into(),
    Fit::Below => "below".into(),
  }
}

fn said(value: &ValueRef<'_>) -> String {
  match value {
    ValueRef::Number(_) => {
      let text = form("number", "text-number").write(Some(*value), Global);
      shown(text.unwrap().param())
    }
    ValueRef::Time(v) => v.get().to_string(),
    ValueRef::Float(v) => format!("{v:?}"),
    ValueRef::Text(v) => format!("{v:?}"),
    ValueRef::Bytes(v) => format!("{v:?}"),
    value => format!("{value:?}"),
  }
}

/// Holds each operand against each value that has a cell: what is written for it has to say of the
/// cells what is so of the values. It counts how many lie at a cell, behind one, above all and below
/// all.
fn hold<'v>(
  name: &str,
  form: Form,
  values: &[ValueRef<'v>],
  operands: &[ValueRef<'v>],
) -> [u32; 4] {
  let written = |v: &ValueRef<'v>| form.write(Some(*v), Global).ok();
  let cells = Vec::from_iter(values.iter().filter_map(|v| Some((v, written(v)?))));
  let mut seen = [0; 4];
  for operand in operands {
    let at = form.fit(*operand, Global).unwrap();
    for (value, cell) in &cells {
      let order = value.partial_cmp(&operand).unwrap();
      for test in TESTS {
        // the text of a number has no order
        if test.0 == "=" || !form.storage().is_text_number() {
          assert_eq!(
            passes(cell.param(), test, &at),
            test.1(order),
            "{name}: {} {} {}, which lies {}",
            said(value),
            test.0,
            said(operand),
            told(&at)
          )
        }
      }
    }
    // what can be written is a cell, and the same one
    if let Some(cell) = written(operand) {
      let at = told(&at);
      assert_eq!(at, format!("at {}", shown(cell.param())), "{name}")
    }
    seen[match at {
      Fit::Exact(_) => 0,
      Fit::Between(_) => 1,
      Fit::Above => 2,
      Fit::Below => 3,
    }] += 1
  }
  seen
}

/// An operand is at a cell, behind one, or outside of all, by the type's numbers and by the room of
/// the column. Around each end of both it is one more and one less, and half of one.
#[test]
fn numbers() {
  let mut seed = 11u64;
  let mut next = |n: usize| {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (seed >> 33) as usize % n
  };
  let ends = [7, 8, 15, 16, 31, 32, 62, 63, 64, 70, 126].map(|bits| 1i128 << bits);
  let ends = ends
    .into_iter()
    .chain([4, 6, 9, 18, 37].map(|digits| 10i128.pow(digits)));
  let near = ends.flat_map(|end| [end - 1, end, end + 1]);
  let near = Vec::from_iter([0, 1].into_iter().chain(near).flat_map(|v| [v, -v]));
  for (of, word, digits) in [
    ("u8", "i64", 3),
    ("i8", "i64", 3),
    ("u32", "i64", 10),
    ("i64", "i64", 19),
    ("u64", "i64", 20),
    ("i128", "i64", 30),
    ("u64", "u64", 20),
    ("i64", "i65", 19),
    ("u70", "u70", 22),
    ("i71", "i71", 22),
    ("u128", "u128", 39),
    ("i128", "i128", 39),
    ("i256", "i256", 77),
    ("u8", "text-number", 3),
    ("i128", "text-number", 39),
    ("u256", "text-number", 78),
    ("decimal(4,2)", "decimal(4,2)", 4),
    ("decimal(4,2)", "decimal(6,2)", 6),
    ("decimal(4,2)", "coefficient(2)", 4),
    ("decimal(4,2)", "text-number", 4),
    ("decimal(18,8)", "decimal(38,8)", 18),
    ("decimal(18,8)", "coefficient(8)", 18),
    ("decimal(38,8)", "decimal(38,8)", 38),
    ("decimal(38,8)", "coefficient(8)", 19),
    ("decimal(*,8)", "decimal(*,8)", 39),
    ("decimal(*,8)", "coefficient(8)", 19),
    ("decimal(76,18)", "decimal(76,18)", 76),
    ("number", "i64", 19),
    ("number", "i128", 39),
    ("number", "decimal(38,8)", 38),
    ("number", "coefficient(8)", 19),
  ] {
    let (form, name) = (form(of, word), format!("{of} in {word}"));
    let scale = [form.of.holds, form.storage.holds().unwrap()];
    let scale = scale.map(|holds| holds.scale()).into_iter().max().unwrap();
    // one step is a unit of the last digit that the column has
    let at = |v: i128| Number::int(v).over(scale);
    let half = |v: &i128| Some(Number::int(v.checked_mul(10)?.checked_add(5)?).over(scale + 1));
    let random = Vec::from_iter((0..120).map(|i| {
      let count = match next(2) {
        0 => 1 + next(digits),
        _ => digits + next(4),
      };
      let digit = |_| char::from(b"0019958"[next(7)]);
      let mut text = String::from_iter((0..count).map(digit));
      let behind = usize::from(scale) + next(if i < 50 { 1 } else { 3 });
      while text.len() <= behind {
        text.insert(0, '0')
      }
      if behind > 0 {
        text.insert(text.len() - behind, '.')
      }
      if i % 2 == 0 {
        text.insert(0, '-')
      }
      number(&text)
    }));
    let whole = near.iter().map(|v| ValueRef::Number(at(*v)));
    let halves = near.iter().filter_map(half).map(ValueRef::Number);
    let random = random
      .iter()
      .map(NumberBuf::as_number)
      .map(ValueRef::Number);
    let values = Vec::from_iter(whole.chain(random.clone().take(50)));
    let operands = Vec::from_iter(values.iter().copied().chain(halves).chain(random.skip(50)));
    let seen = hold(&name, form, &values, &operands);
    assert!(seen.iter().all(|n| *n > 3), "{name}: {seen:?}")
  }
}

/// The same of what is no number.
#[test]
fn other_kinds() {
  let bools = [false, true].map(ValueRef::Bool);
  assert_eq!(
    hold("bool", form("bool", "bool"), &bools, &bools),
    [2, 0, 0, 0]
  );

  let floats = [
    f64::NEG_INFINITY,
    f64::MIN,
    -1.5,
    -f64::from_bits(1),
    -0.0,
    0.0,
    f64::from_bits(1),
    0.1,
    1e300,
    f64::INFINITY,
    f64::NAN,
    -f64::NAN,
  ]
  .map(ValueRef::Float);
  // above all, and no cell: SQLite has none
  assert_eq!(
    hold("f64", form("f64", "f64"), &floats, &floats),
    [10, 0, 2, 0]
  );

  for (word, step) in [
    ("unix-s", 1_000_000_000),
    ("unix-ms", 1_000_000),
    ("unix-us", 1_000),
    ("unix-ns", 1),
  ] {
    let (least, most) = (i128::from(i64::MIN), i128::from(i64::MAX));
    let units = [least - 1, least, -2, -1, 0, 1, 1 << 31, most, most + 1];
    let rests = [0, 1, step / 2, step - 1].map(|rest| rest % step);
    let times = units.iter().flat_map(|v| rests.map(|rest| v * step + rest));
    let times = times.chain([i128::MIN, i128::MIN + 1, i128::MAX]);
    let times = Vec::from_iter(times.map(|v| ValueRef::Time(Nanos::new(v))));
    let seen = hold(word, form("instant", word), &times, &times);
    let behind = if step == 1 { 0 } else { 21 };
    assert_eq!(seen, [28 - behind, behind, 5, 6], "{word}")
  }

  // another program may have put any of them there
  let texts = ["", "a", "a\0", "a\0b", "B", "ä", "b", "\u{10FFFF}"].map(ValueRef::Text);
  assert_eq!(
    hold("text", form("text", "text"), &texts, &texts),
    [8, 0, 0, 0]
  );
  let bytes: [&[u8]; 5] = [b"", b"a", b"a\0", b"abc", &[0xFF]];
  let bytes = bytes.map(ValueRef::Bytes);
  for word in ["blob", "blob(1)"] {
    let of = word.replace("blob", "bytes");
    assert_eq!(hold(word, form(&of, word), &bytes, &bytes), [5, 0, 0, 0])
  }

  // what are no flags of the type lies between those that are
  let flags = Vec::from_iter((-1..9).map(|v| ValueRef::Number(Number::int(v))));
  let seen = hold("flags", form("flags(5)", "i64"), &flags, &flags);
  assert_eq!(seen, [10, 0, 0, 0])
}

/// Where some operands lie, by hand. Nothing is rounded to the nearer side.
#[test]
fn where_an_operand_lies() {
  for (of, word, operand, place) in [
    (
      "u64",
      "i64",
      "9223372036854775807",
      "at integer 9223372036854775807",
    ),
    (
      "u64",
      "i64",
      "9223372036854775807.9",
      "behind integer 9223372036854775807",
    ),
    ("u64", "i64", "9223372036854775808", "above"),
    ("u64", "i64", "18446744073709551616", "above"),
    ("u64", "i64", "0.1", "behind integer 0"),
    ("u64", "i64", "-0.1", "below"),
    ("u64", "i64", "-1", "below"),
    ("i64", "i64", "-0.1", "behind integer -1"),
    (
      "i64",
      "i64",
      "-9223372036854775808",
      "at integer -9223372036854775808",
    ),
    ("i64", "i64", "-9223372036854775808.1", "below"),
    ("u8", "i64", "254.5", "behind integer 254"),
    ("u8", "i64", "255.5", "above"),
    ("u8", "i64", "256", "above"),
    ("i128", "i64", "-9223372036854775809", "below"),
    ("decimal(4,2)", "decimal(4,2)", "1.5", "at blob x'00028096'"),
    (
      "decimal(4,2)",
      "decimal(4,2)",
      "1.509",
      "behind blob x'00028096'",
    ),
    (
      "decimal(4,2)",
      "coefficient(2)",
      "-1.501",
      "behind integer -151",
    ),
    (
      "decimal(4,2)",
      "coefficient(2)",
      "99.995",
      "behind integer 9999",
    ),
    ("decimal(4,2)", "coefficient(2)", "100", "above"),
    (
      "decimal(4,2)",
      "coefficient(2)",
      "-99.99",
      "at integer -9999",
    ),
    ("decimal(4,2)", "coefficient(2)", "-99.991", "below"),
    ("decimal(4,2)", "text-number", "1.50", r#"at text "1.5""#),
    ("number", "text-number", "-0.25", r#"at text "-0.25""#),
    ("flags(5)", "i64", "2", "at integer 2"),
  ] {
    let n = number(operand);
    let at = form(of, word).fit(ValueRef::Number(n.as_number()), Global);
    assert_eq!(told(&at.unwrap()), place, "{operand} for {of} in {word}")
  }
  // the text of this one would be longer than any that is kept
  let long = "7".repeat(70_000);
  let n = number(&long);
  let at = form("number", "text-number").fit(ValueRef::Number(n.as_number()), Global);
  assert_eq!(told(&at.unwrap()), "above")
}

/// No checked query has such an operand.
#[test]
fn an_operand_of_another_kind() {
  let kinds = [
    ("bool", "bool", ValueRef::Bool(true)),
    ("f64", "f64", ValueRef::Float(1.0)),
    ("text", "text", ValueRef::Text("1")),
    ("bytes", "blob", ValueRef::Bytes(b"1")),
    ("instant", "unix-s", ValueRef::Time(Nanos::new(0))),
    ("u64", "i64", ValueRef::Number(Number::int(1))),
    ("u128", "u128", ValueRef::Number(Number::int(1))),
    (
      "decimal(4,2)",
      "coefficient(2)",
      ValueRef::Number(Number::int(1)),
    ),
    ("number", "text-number", ValueRef::Number(Number::int(1))),
  ];
  for (of, word, own) in kinds {
    for (_, _, operand) in kinds {
      let is_own = own.partial_cmp(&operand).is_some();
      let at = form(of, word).fit(operand, Global);
      let at = at.map(|at| told(&at).starts_with("at "));
      let right = if is_own { Ok(true) } else { Err(Misfit::Range) };
      assert_eq!(at, right, "{operand:?} for {of} in {word}")
    }
  }
}

/// What a mask asks of a number in memory it asks of its cell, however wide it is.
#[test]
fn masks() {
  /// The sign goes on above it, and all of it is zero.
  struct Lean(usize);

  impl Limbs for Lean {
    fn negative(&self) -> bool {
      true
    }

    fn limbs(&self) -> usize {
      self.0
    }

    fn limb(&self, _: usize) -> u64 {
      0
    }
  }

  let least = i64::MIN;
  let cells = [
    0,
    1,
    5,
    64,
    1 << 62,
    i64::MAX,
    -1,
    -2,
    -64,
    least + 1,
    least,
  ];
  let hold = |bound: i64, wide: i128| {
    for cell in cells {
      let all = i128::from(cell) & wide;
      assert_eq!(
        cell & bound == bound,
        all == wide,
        "{cell} has all of {wide:#x}"
      );
      assert_eq!(cell & bound != 0, all != 0, "{cell} has any of {wide:#x}")
    }
  };
  for one in [0, 1, 4, 5, 65, 1 << 62, 1 << 63, 1 << 64, 3 << 63, 1 << 126] {
    for wide in [one, one - 1, -one, i128::MAX - one, i128::MIN + one] {
      hold(mask(&Number::int(wide)), wide)
    }
  }
  assert_eq!(
    mask(&number(&"9".repeat(60)).as_number()),
    i64::MIN | 0xFFF_FFFF_FFFF_FFFF
  );
  hold(mask(&Number::wide(&Lean(1))), -1 << 64);
  // below it is nothing that a cell has but its sign
  for limbs in 2..5 {
    assert_eq!(mask(&Number::wide(&Lean(limbs))), i64::MIN)
  }
}

/// Where a request for memory is refused it has no place, and nothing is held.
#[test]
fn memory() {
  let operand = number(&format!("-{}.0000000000000000005", "123456789".repeat(6)));
  let operand = ValueRef::Number(operand.as_number());
  for word in ["decimal(76,18)", "text-number"] {
    let form = form("decimal(76,18)", word);
    let fit = |alloc: &Metered| {
      let at = form.fit(operand, alloc);
      at.map(|at| at.is_between())
    };
    let all = Metered::granting_all();
    assert_eq!(fit(&all), Ok(true));
    assert!(all.asked() > 0);
    for n in 0..all.asked() {
      let some = Metered::without(n);
      assert_eq!(fit(&some), Err(Misfit::OutOfMemory), "{word} {n}");
      assert_eq!(some.held(), 0)
    }
  }
  // what the program has already is lent
  let none = Metered::granting(0);
  let text = form("text", "text").fit(ValueRef::Text("abc"), &none);
  assert!(text.is_ok_and(|at| at.is_exact()))
}
