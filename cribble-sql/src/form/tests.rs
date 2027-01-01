use super::*;
use crate::samples::Torn;
use cribble::{Blob, Path, Scalar, enums::EnumValue, kind, ops};
use cribble_testkit::memory::Metered;
use packvec::Utf8Bytes;
use std::{
  cmp::Ordering,
  format,
  string::{String, ToString},
};

/// What a type says, from a word of the vectors.
fn values(of: &str) -> Values {
  let plain = Values {
    kind: Some(KindName::Number),
    holds: Holds::UNSTATED,
    length: Length::UNSTATED,
    names: None,
  };
  let kind = |kind| Values {
    kind: Some(kind),
    ..plain
  };
  let holds = |holds| Values { holds, ..plain };
  let (name, inside) = of.trim_end_matches(')').split_once('(').unwrap_or((of, ""));
  match (name, inside.split_once(',')) {
    ("bool", _) => kind(KindName::Bool),
    ("f64", _) => kind(KindName::Float),
    ("text", _) => kind(KindName::Text),
    ("instant", _) => kind(KindName::Time),
    ("bytes", _) => Values {
      length: inside.parse().map_or(Length::UNSTATED, Length::exactly),
      ..kind(KindName::Bytes)
    },
    ("number", _) => plain,
    ("flags", _) => holds(Holds::flags(inside.parse().unwrap())),
    ("decimal", Some(("*", scale))) => holds(Holds::decimal_i128(scale.parse().unwrap())),
    ("decimal", Some((digits, scale))) => holds(Holds::decimal(
      digits.parse().unwrap(),
      scale.parse().unwrap(),
    )),
    _ => match name.split_at(1) {
      ("u", bits) => holds(Holds::unsigned(bits.parse().unwrap())),
      (_, bits) => holds(Holds::signed(bits.parse().unwrap())),
    },
  }
}

pub(super) fn form(of: &str, word: &str) -> Form {
  let named = word.parse().unwrap();
  values(of).form(Some(named), SetWide::default()).unwrap()
}

pub(super) fn number(text: &str) -> NumberBuf {
  NumberBuf::parse(text, u32::MAX).unwrap()
}

pub(super) fn shown(param: Param<'_>) -> String {
  match param {
    Param::Null => "null".into(),
    Param::I64(v) => format!("integer {v}"),
    Param::F64(v) => format!("real {v:?}"),
    Param::Text(v) => format!("text {v:?}"),
    Param::Bytes(v) => {
      let digits = Vec::from_iter(v.iter().map(|b| format!("{b:02X}")));
      format!("blob x'{}'", digits.concat())
    }
  }
}

fn lent(param: Param<'_>) -> Raw<'_> {
  match param {
    Param::Null => Raw::Null,
    Param::I64(v) => Raw::I64(v),
    Param::F64(v) => Raw::F64(v),
    Param::Text(v) => Raw::Text(v),
    Param::Bytes(v) => Raw::Bytes(v),
  }
}

/// What another program computed is written so, and read back.
#[test]
fn cells_are_frozen() {
  let mut lines = 0;
  for line in include_str!("../form_vectors.txt").lines() {
    let parts: Vec<&str> = line.split(" | ").collect();
    let [of, word, value, cell] = parts[..] else {
      panic!("{line}")
    };
    let (form, n, bytes) = (form(of, word), number("0"), Vec::from_iter(hex(value)));
    let text = value.trim_matches('"').replace(r"\0", "\0");
    let n = if form.of.kind == Some(KindName::Number) {
      number(value)
    } else {
      n
    };
    let value = match form.of.kind.unwrap() {
      KindName::Bool => ValueRef::Bool(value == "true"),
      KindName::Float => ValueRef::Float(value.parse().unwrap()),
      KindName::Text => ValueRef::Text(&text),
      KindName::Bytes => ValueRef::Bytes(&bytes),
      KindName::Time => ValueRef::Time(Nanos::new(value.parse().unwrap())),
      _ => ValueRef::Number(n.as_number()),
    };
    match form.write(Some(value), Global) {
      Ok(made) => {
        assert_eq!(shown(made.param()), cell, "{line}");
        let mut scratch = Scratch::new_in(Global);
        assert_eq!(
          form.read(lent(made.param()), &mut scratch),
          Ok(Some(value)),
          "{line}"
        );
      }
      Err(why) => assert!(format!("{why:?}").starts_with(cell), "{line} is {why:?}"),
    }
    lines += 1;
  }
  assert_eq!(lines, 670);
}

fn hex(text: &str) -> impl Iterator<Item = u8> {
  let digits = text.bytes().filter_map(|b| char::from(b).to_digit(16));
  let digits: Vec<u32> = digits.collect();
  (0..digits.len() / 2).map(move |i| (digits[2 * i] * 16 + digits[2 * i + 1]) as u8)
}

struct Decimal<const DIGITS: u32, const SCALE: u16>;

impl<const DIGITS: u32, const SCALE: u16> Scalar for Decimal<DIGITS, SCALE> {
  type Value = i128;
  type Kind = kind::Number;
  type Ops = ops::Ordered;
  const HOLDS: Holds = if DIGITS == 0 {
    Holds::decimal_i128(SCALE)
  } else {
    Holds::decimal(DIGITS, SCALE)
  };

  fn lower(v: &i128) -> Number<'_> {
    Number::int(*v).over(SCALE)
  }
}

const VALUES: &[EnumValue] = &[
  EnumValue::new("todo").with_number(1),
  EnumValue::new("done").with_number(2),
];
const BY_NAMES: EnumMeta = EnumMeta::by_name("State", VALUES);
const BY_NUMBERS: EnumMeta = EnumMeta::by_number("State", VALUES);
const OPEN: EnumMeta = EnumMeta::by_number("State", VALUES).with_unknown::<u32>();

macro_rules! codecs {
  ($($name:ident $kind:ident $value:ty, $v:ident => $lower:expr, { $($said:tt)* };)*) => { $(
    struct $name;

    impl Scalar for $name {
      type Value = $value;
      type Kind = kind::$kind;
      type Ops = ops::Equal;
      $($said)*

      fn lower<'v>($v: &'v $value) -> <kind::$kind as cribble::Kind>::Ref<'v> {
        $lower
      }
    }
  )* };
}

codecs! {
  Moment Time i64, v => Nanos::new(i128::from(*v)), {};
  Unstated Number i64, v => Number::int(i128::from(*v)), {};
  Rights Number i64, v => Number::int(i128::from(*v)), { const HOLDS: Holds = Holds::flags(5); };
  Digest Bytes [u8; 16], v => v, { const LENGTH: Length = Length::exactly(16); };
  Loose Bytes [u8; 16], v => v, { const LENGTH: Length = Length::at_most(16); };
  Named Text &'static str, v => v, {
    const ENUM: Option<&'static EnumMeta> = Some(&BY_NAMES);
    const LENGTH: Length = BY_NAMES.length();
  };
  Numbered Number i64, v => Number::int(i128::from(*v)), {
    const ENUM: Option<&'static EnumMeta> = Some(&BY_NUMBERS);
  };
  Open Number i64, v => Number::int(i128::from(*v)), {
    const ENUM: Option<&'static EnumMeta> = Some(&OPEN);
  };
  NumberedU32 Number i64, v => Number::int(i128::from(*v)), {
    const ENUM: Option<&'static EnumMeta> = Some(&BY_NUMBERS);
    const HOLDS: Holds = Holds::unsigned(32);
  };
}

/// It is stored by number, and its numbers are none of an enum's.
struct Halved;

impl Scalar for Halved {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;

  const HOLDS: Holds = Holds::decimal(4, 2);
  const ENUM: Option<&'static EnumMeta> = Some(&EnumMeta::by_number(
    "Halved",
    &[EnumValue::new("one").with_number(1)],
  ));

  fn lower(_: &Self) -> Number<'_> {
    Number::int(1)
  }
}

fn member<K: Scalar>() -> MemberMeta {
  Path::<(), K>::new(0).named("x")
}

/// The form of a type that nobody said a word about. A line that changes here is a break.
#[test]
fn defaults_are_frozen() {
  let silent = SetWide::default();
  let millis = silent.with_instants(Storage::UnixMs);
  for (member, set, word) in [
    (member::<bool>(), silent, Ok("bool")),
    (member::<i8>(), silent, Ok("i64")),
    (member::<i16>(), silent, Ok("i64")),
    (member::<i32>(), silent, Ok("i64")),
    (member::<i64>(), silent, Ok("i64")),
    (member::<i128>(), silent, Ok("i128")),
    (member::<u8>(), silent, Ok("i64")),
    (member::<u16>(), silent, Ok("i64")),
    (member::<u32>(), silent, Ok("i64")),
    (member::<u64>(), silent, Ok("i64")),
    (member::<core::num::NonZero<u64>>(), silent, Ok("i64")),
    (member::<u128>(), silent, Ok("u128")),
    (member::<char>(), silent, Ok("i64")),
    (member::<f32>(), silent, Ok("f64")),
    (member::<f64>(), silent, Ok("f64")),
    (member::<&str>(), silent, Ok("text")),
    (member::<String>(), silent, Ok("text")),
    (member::<Utf8Bytes>(), silent, Ok("text")),
    (member::<Blob>(), silent, Ok("blob")),
    (member::<Blob<Vec<u8>>>(), silent, Ok("blob")),
    (member::<Blob<[u8; 32]>>(), silent, Ok("blob(32)")),
    (member::<Digest>(), silent, Ok("blob(16)")),
    (member::<Loose>(), silent, Ok("blob")),
    (member::<Decimal<18, 8>>(), silent, Ok("decimal(18,8)")),
    (member::<Decimal<0, 8>>(), silent, Ok("decimal(*,8)")),
    (member::<Rights>(), silent, Ok("i64")),
    (member::<Named>(), silent, Ok("text")),
    (member::<Numbered>(), silent, Ok("i64")),
    (member::<NumberedU32>(), silent, Ok("i64")),
    (member::<Unstated>(), silent, Err(Unfit::NoWidth)),
    (member::<Moment>(), silent, Err(Unfit::NoUnit)),
    (member::<Torn>(), silent, Err(Unfit::Contradictory)),
    (member::<Halved>(), silent, Err(Unfit::Contradictory)),
    (member::<Moment>(), millis, Ok("unix-ms")),
  ] {
    let form = Form::of(&member, None, set).map(|form| form.storage().to_string());
    assert_eq!(form.as_deref().map_err(|why| *why), word);
  }
}

#[test]
fn by_hand() {
  use Unfit::{Contradictory, Enumerated, Kind, Narrow, Scale};
  let words = [
    "bool",
    "i64",
    "f64",
    "text",
    "blob",
    "blob(16)",
    "u64",
    "u128",
    "i65",
    "i128",
    "decimal(18,8)",
    "decimal(38,8)",
    "decimal(39,8)",
    "decimal(*,8)",
    "decimal(18,2)",
    "coefficient(8)",
    "coefficient(2)",
    "text-number",
    "unix-s",
    "unix-ns",
  ];
  let is = |member: MemberMeta, taken: &[&str], refused: &[(&str, Unfit)], other: Unfit| {
    for word in words {
      let right = if taken.contains(&word) {
        Ok(word.parse().unwrap())
      } else {
        let named = refused.iter().find(|(w, _)| *w == word);
        Err(named.map_or(other, |(_, why)| *why))
      };
      let form = Form::of(&member, Some(word.parse().unwrap()), SetWide::default());
      assert_eq!(
        form.map(|form| form.storage()),
        right,
        "{word} for {member:?}"
      );
    }
  };
  is(member::<bool>(), &["bool"], &[], Kind);
  is(member::<f64>(), &["f64"], &[], Kind);
  is(member::<&str>(), &["text"], &[], Kind);
  is(member::<Digest>(), &["blob(16)"], &[], Kind);
  is(member::<Loose>(), &["blob"], &[], Kind);
  is(member::<Moment>(), &["unix-s", "unix-ns"], &[], Kind);
  is(member::<Rights>(), &["i64"], &[], Kind);
  is(member::<Named>(), &["text"], &[], Enumerated);
  is(member::<Numbered>(), &["i64"], &[], Enumerated);
  is(member::<NumberedU32>(), &["i64"], &[], Enumerated);
  is(member::<Torn>(), &[], &[], Contradictory);
  is(member::<Halved>(), &[], &[], Contradictory);
  let wide = ["i64", "u64", "u128", "i65", "i128", "text-number"];
  is(member::<u32>(), &wide, &[], Kind);
  is(member::<u64>(), &wide, &[], Kind);
  is(
    member::<i64>(),
    &["i64", "i65", "i128", "text-number"],
    &[("u64", Narrow), ("u128", Narrow)],
    Kind,
  );
  let narrow = [("u64", Narrow), ("i65", Narrow), ("i128", Narrow)];
  is(
    member::<u128>(),
    &["i64", "u128", "text-number"],
    &narrow,
    Kind,
  );
  let narrow = [("u64", Narrow), ("u128", Narrow), ("i65", Narrow)];
  is(
    member::<i128>(),
    &["i64", "i128", "text-number"],
    &narrow,
    Kind,
  );
  let scale = [("decimal(18,2)", Scale), ("coefficient(2)", Scale)];
  let all = [
    "decimal(18,8)",
    "decimal(38,8)",
    "decimal(39,8)",
    "decimal(*,8)",
    "coefficient(8)",
    "text-number",
  ];
  is(member::<Decimal<18, 8>>(), &all, &scale, Kind);
  let narrow = |more: &[(&'static str, Unfit)]| [&scale[..], more].concat();
  is(
    member::<Decimal<38, 8>>(),
    &all[1..],
    &narrow(&[(all[0], Narrow)]),
    Kind,
  );
  is(
    member::<Decimal<39, 8>>(),
    &["decimal(39,8)", "coefficient(8)", "text-number"],
    &narrow(&[(all[0], Narrow), (all[1], Narrow), (all[3], Narrow)]),
    Kind,
  );
  is(
    member::<Decimal<0, 8>>(),
    &all[2..],
    &narrow(&[(all[0], Narrow), (all[1], Narrow)]),
    Kind,
  );
  let numbers = [&wide[..], &all, &["decimal(18,2)", "coefficient(2)"]].concat();
  is(member::<Unstated>(), &numbers, &[], Kind);
}

/// The column's word wins over the set's, and that over the default.
#[test]
fn the_nearer_word() {
  let set = SetWide::default()
    .with_instants(Storage::UnixMs)
    .with_u64s(Storage::unsigned(64));
  let of = |member: MemberMeta, named| Form::of(&member, named, set).map(|form| form.storage());
  assert_eq!(of(member::<u64>(), None), Ok(Storage::unsigned(64)));
  assert_eq!(of(member::<u64>(), Some(Storage::I64)), Ok(Storage::I64));
  assert_eq!(of(member::<Moment>(), None), Ok(Storage::UnixMs));
  assert_eq!(
    of(member::<Moment>(), Some(Storage::UnixS)),
    Ok(Storage::UnixS)
  );
  // it speaks for a `u64` alone, through a list too
  assert_eq!(of(member::<u32>(), None), Ok(Storage::I64));
  assert_eq!(of(member::<u128>(), None), Ok(Storage::unsigned(128)));
  let list = Path::<(), cribble::List<u64>>::new(0).named("x");
  assert_eq!(of(list, None), Ok(Storage::unsigned(64)));
  // what the type says of itself stands between the two
  let marked = member::<u64>().with_all_bits();
  for u64s in [None, Some(Storage::I64), Some(Storage::unsigned(64))] {
    let set = u64s.map_or(SetWide::default(), |form| {
      SetWide::default().with_u64s(form)
    });
    let of = |named| Form::of(&marked, named, set).map(|form| form.storage());
    assert_eq!(of(None), Ok(Storage::unsigned(64)));
    assert_eq!(of(Some(Storage::I64)), Ok(Storage::I64));
    assert_eq!(of(Some(Storage::TextNumber)), Ok(Storage::TextNumber))
  }
  let wrong = SetWide::default()
    .with_u64s(Storage::UnixS)
    .with_instants(Storage::I64);
  assert_eq!(
    Form::of(&member::<u64>(), None, wrong).unwrap_err(),
    Unfit::Kind
  );
  assert_eq!(
    Form::of(&member::<Moment>(), None, wrong).unwrap_err(),
    Unfit::Kind
  );
}

/// How SQLite sorts two cells of one class.
pub(super) fn by_cell(a: Param<'_>, b: Param<'_>) -> Ordering {
  match (a, b) {
    (Param::I64(a), Param::I64(b)) => a.cmp(&b),
    (Param::F64(a), Param::F64(b)) => a.partial_cmp(&b).unwrap(),
    (Param::Bytes(a), Param::Bytes(b)) => a.cmp(b),
    (Param::Text(a), Param::Text(b)) => a.cmp(b),
    _ => panic!("two classes in one column"),
  }
}

#[test]
fn round_trip_and_order() {
  let mut seed = 5u64;
  let mut next = |n: usize| {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (seed >> 33) as usize % n
  };
  for (of, word, digits) in [
    ("u32", "i64", 10),
    ("i64", "i64", 19),
    ("u64", "i64", 20),
    ("u64", "u64", 20),
    ("i64", "i65", 19),
    ("u70", "u70", 22),
    ("i71", "i71", 22),
    ("u128", "u128", 39),
    ("i128", "i128", 39),
    ("i128", "text-number", 39),
    ("i256", "i256", 77),
    ("u256", "text-number", 78),
    ("decimal(4,2)", "decimal(4,2)", 4),
    ("decimal(18,8)", "decimal(38,8)", 18),
    ("decimal(18,8)", "text-number", 18),
    ("decimal(18,8)", "coefficient(8)", 18),
    ("decimal(*,8)", "decimal(*,8)", 39),
    ("decimal(76,18)", "decimal(76,18)", 76),
    ("decimal(76,18)", "text-number", 76),
  ] {
    let form = form(of, word);
    let scale = usize::from(form.of.holds.scale());
    let numbers = Vec::from_iter((0..4_000).map(|_| {
      let count = 1 + next(digits + 1);
      let mut text: String = (0..count)
        .map(|_| char::from(b"0019958"[next(7)]))
        .collect();
      while text.len() <= scale {
        text.insert(0, '0');
      }
      if scale > 0 {
        text.insert(text.len() - scale, '.');
      }
      if next(2) == 0 {
        text.insert(0, '-');
      }
      number(&text)
    }));
    let (mut kept, mut refused) = (Vec::new(), 0);
    for n in &numbers {
      match form.write(Some(ValueRef::Number(n.as_number())), Global) {
        Ok(made) => kept.push((n, made)),
        Err(why) => {
          assert_eq!(why, Misfit::Range);
          assert!(
            !is_held(&n.as_number(), form.of.holds) || word == "i64",
            "{n:?} in {of}"
          );
          refused += 1
        }
      }
    }
    assert!(
      kept.len() > 800 && refused > 10,
      "{of} in {word}: {refused}"
    );
    for (n, made) in &kept {
      let mut scratch = Scratch::new_in(Global);
      let read = form.read(lent(made.param()), &mut scratch);
      assert_eq!(read, Ok(Some(ValueRef::Number(n.as_number()))));
    }
    kept.sort_by_key(|(n, _)| *n);
    for pair in kept.windows(2) {
      let [(a, x), (b, y)] = pair else { continue };
      let cells = by_cell(x.param(), y.param());
      if word == "text-number" {
        assert_eq!(cells.is_eq(), a == b);
      } else {
        assert_eq!(cells, a.cmp(b), "{of} in {word}");
      }
    }
  }
}

#[test]
fn a_foreign_cell() {
  use BadCell::{Class, Length, Range, Scale, Spelling};
  for (of, word, raw, why) in [
    ("bool", "bool", Raw::I64(2), Range),
    ("bool", "bool", Raw::I64(-1), Range),
    ("bool", "bool", Raw::F64(1.0), Class),
    ("bool", "bool", Raw::Text("1"), Class),
    ("f64", "f64", Raw::I64(1), Class),
    ("f64", "f64", Raw::F64(f64::NAN), Range),
    ("text", "text", Raw::Bytes(b"a"), Class),
    ("text", "text", Raw::I64(1), Class),
    ("bytes", "blob", Raw::Text("a"), Class),
    ("bytes(2)", "blob(2)", Raw::Bytes(b"abc"), Length),
    // another program's `u64` above 2^63 - 1, by `as i64`
    ("u64", "i64", Raw::I64(-1), Range),
    ("u64", "i64", Raw::I64(i64::MIN), Range),
    ("u8", "i64", Raw::I64(256), Range),
    ("i8", "i64", Raw::I64(-129), Range),
    ("flags(5)", "i64", Raw::I64(2), Range),
    ("u64", "i64", Raw::F64(1.0), Class),
    ("u64", "i64", Raw::Text("1"), Class),
    ("u64", "i64", Raw::Bytes(&[0; 8]), Class),
    ("u64", "u64", Raw::I64(1), Class),
    ("u64", "u64", Raw::Bytes(&[0; 9]), Length),
    ("u64", "u128", Raw::Bytes(&[1; 16]), Range),
    (
      "u65",
      "u65",
      Raw::Bytes(&[2, 0, 0, 0, 0, 0, 0, 0, 0]),
      Range,
    ),
    (
      "decimal(4,2)",
      "decimal(4,2)",
      Raw::Bytes(&[0, 3, 0x80, 0]),
      Scale,
    ),
    (
      "decimal(4,2)",
      "decimal(4,2)",
      Raw::Bytes(&[0, 2, 0x80]),
      Length,
    ),
    (
      "decimal(4,2)",
      "decimal(4,2)",
      Raw::Bytes(&[0, 2, 0xA7, 0x10]),
      Range,
    ),
    (
      "decimal(4,2)",
      "decimal(6,2)",
      Raw::Bytes(&[0, 2, 0x80, 0x27, 0x10]),
      Range,
    ),
    ("decimal(4,2)", "coefficient(2)", Raw::I64(10_000), Range),
    ("decimal(4,2)", "coefficient(2)", Raw::Bytes(b""), Class),
    ("decimal(4,2)", "text-number", Raw::Text("100"), Range),
    ("decimal(4,2)", "text-number", Raw::Text("1.005"), Scale),
    ("u64", "text-number", Raw::Text("-1"), Range),
    ("u64", "text-number", Raw::Text("0.5"), Scale),
    ("u64", "text-number", Raw::I64(1), Class),
    ("instant", "unix-ms", Raw::F64(1.0), Class),
    ("instant", "unix-ms", Raw::Text("2026-12-29"), Class),
  ] {
    let mut scratch = Scratch::new_in(Global);
    assert_eq!(
      form(of, word).read(raw, &mut scratch),
      Err(why),
      "{of} in {word}"
    );
  }
  let text = form("number", "text-number");
  for wrong in [
    "", "-", ".", "-.5", ".5", "5.", "1.50", "1.0", "0.0", "-0", "-0.0", "00", "01", "-01", "+1",
    "1e5", " 1", "1 ", "1-", "--1", "1.2.3", "1,5", "١", "1\0", "0x1", "NaN",
  ] {
    let mut scratch = Scratch::new_in(Global);
    assert_eq!(
      text.read(Raw::Text(wrong), &mut scratch),
      Err(Spelling),
      "{wrong:?}"
    );
  }
  // what is longer than any number of the type is not read, and what is one of an open type is
  let long = "7".repeat(100_000);
  let mut scratch = Scratch::new_in(Global);
  let wide = form("i256", "text-number").read(Raw::Text(&long), &mut scratch);
  assert_eq!(wide, Err(Range));
  let fine = format!("0.{}", "7".repeat(65_536));
  let mut scratch = Scratch::new_in(Global);
  assert_eq!(text.read(Raw::Text(&fine), &mut scratch), Err(Scale));
}

/// A smaller `max` leaves the old rows as they are.
#[test]
fn a_length_is_held_where_it_is_written() {
  let short = Form::of(&member::<&str>().with_max(3), None, SetWide::default()).unwrap();
  let write = |v| {
    short
      .write(Some(ValueRef::Text(v)), Global)
      .map(|made| shown(made.param()))
  };
  assert_eq!(write("abc"), Ok(r#"text "abc""#.into()));
  assert_eq!(write("éa"), Ok(r#"text "éa""#.into()));
  assert_eq!(write("éé"), Err(Misfit::Long(LongMisfit::new(3))));
  let mut scratch = Scratch::new_in(Global);
  assert_eq!(
    short.read(Raw::Text("abcd"), &mut scratch),
    Ok(Some(ValueRef::Text("abcd")))
  );
}

/// Above its limbs a number goes on with its sign, so -2^256 may come without a fifth one.
#[test]
fn a_number_without_a_limb_for_its_sign() {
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

  let form = form("number", "text-number");
  for (limbs, text) in [
    (2, "-340282366920938463463374607431768211456"),
    (
      4,
      "-115792089237316195423570985008687907853269984665640564039457584007913129639936",
    ),
  ] {
    let lean = Lean(limbs);
    let made = form.write(Some(ValueRef::Number(Number::wide(&lean))), Global);
    assert_eq!(made.unwrap().param(), Param::Text(text));
  }
}

#[test]
fn what_has_no_cell() {
  let named = Form::of(&member::<Named>(), None, SetWide::default()).unwrap();
  let write = |form: Form, v| form.write(Some(v), Global).map(|made| shown(made.param()));
  assert_eq!(
    write(named, ValueRef::Text("done")),
    Ok(r#"text "done""#.into())
  );
  // a text with a NUL has none, and what another program wrote is read
  let no_name = Unstorable::NoName(NoNameUnstorable::new("State", None));
  for (form, alone) in [
    (named, Misfit::Unstorable(no_name)),
    (form("text", "text"), Misfit::Nul),
  ] {
    for (text, why) in [
      (NO_NAME, alone),
      ("a\0b", Misfit::Nul),
      ("a\0", Misfit::Nul),
    ] {
      assert_eq!(write(form, ValueRef::Text(text)), Err(why));
      let mut scratch = Scratch::new_in(Global);
      let read = form.read(Raw::Text(text), &mut scratch);
      assert_eq!(read, Ok(Some(ValueRef::Text(text))));
    }
  }
  // and that is the reason, however short the member's texts have to be
  let short = Form::of(&member::<Named>().with_max(0), None, SetWide::default()).unwrap();
  let refused = write(short, ValueRef::Text(NO_NAME));
  assert_eq!(refused, Err(Misfit::Unstorable(no_name)));
  // no typed door lends a value of another kind
  let one = ValueRef::Number(Number::int(1));
  assert_eq!(write(form("bool", "bool"), one), Err(Misfit::Range));
  assert_eq!(write(form("instant", "unix-s"), one), Err(Misfit::Range));
  assert_eq!(
    write(form("u64", "i64"), ValueRef::Bool(true)),
    Err(Misfit::Range)
  );
  assert_eq!(
    write(form("u64", "i64"), ValueRef::Time(Nanos::new(0))),
    Err(Misfit::Range)
  );
}

/// Where a check of the values can say more than the one of the form.
#[test]
fn what_a_check_can_say() {
  for (of, word, can) in [
    ("bool", "bool", false),
    ("f64", "f64", false),
    ("text", "text", false),
    ("instant", "unix-ms", false),
    ("bytes", "blob", false),
    ("bytes(16)", "blob(16)", false),
    ("flags(5)", "i64", true),
    ("i32", "i64", true),
    ("i64", "i64", false),
    ("i64", "i72", true),
    ("u32", "i64", true),
    // below zero
    ("u64", "i64", true),
    ("u64", "i72", true),
    ("u64", "u64", false),
    ("u64", "u72", true),
    // a type of no bits holds zero
    ("i0", "i64", true),
    ("i0", "i72", true),
    ("u0", "i64", true),
    ("i128", "i128", false),
    ("i32", "text-number", false),
    ("decimal(9,2)", "decimal(9,2)", false),
    ("decimal(9,2)", "decimal(12,2)", true),
    ("decimal(9,2)", "decimal(*,2)", true),
    ("decimal(*,2)", "decimal(*,2)", false),
    ("decimal(9,2)", "coefficient(2)", true),
    ("decimal(9,2)", "text-number", false),
  ] {
    assert_eq!(form(of, word).has_checkable_values(), can, "{of} as {word}");
  }

  let is = |member: MemberMeta| {
    let form = Form::of(&member, None, SetWide::default());
    form.unwrap().has_checkable_values()
  };
  assert!(is(member::<Named>()) && is(member::<Numbered>()) && is(member::<NumberedU32>()));
  assert!(is(member::<&str>().with_max(3)) && is(member::<Loose>()));
  assert!(!is(member::<Open>()) && !is(member::<Digest>()) && !is(member::<&str>()));
}

/// Which numbers an enum has is for its `Lift` to say, and which are none of its type's for the form.
#[test]
fn an_enum_by_its_numbers() {
  let form = Form::of(&member::<NumberedU32>(), None, SetWide::default()).unwrap();
  for (v, held) in [(-1, false), (2, true), (7, true), (1 << 32, false)] {
    let number = ValueRef::Number(Number::int(v.into()));
    let write = form.write(Some(number), Global);
    let (write, param) = (
      write.map(|made| shown(made.param())),
      format!("integer {v}"),
    );
    assert_eq!(write, if held { Ok(param) } else { Err(Misfit::Range) });
    let mut scratch = Scratch::new_in(Global);
    let read = form.read(Raw::I64(v), &mut scratch);
    assert_eq!(
      read,
      if held {
        Ok(Some(number))
      } else {
        Err(BadCell::Range)
      }
    );
  }
}

#[test]
fn a_null_is_one_in_every_form() {
  for (of, word) in [
    ("bool", "bool"),
    ("u64", "i64"),
    ("u128", "u128"),
    ("i64", "text-number"),
  ] {
    let form = form(of, word);
    assert_eq!(shown(form.write(None, Global).unwrap().param()), "null");
    assert_eq!(form.read(Raw::Null, &mut Scratch::new_in(Global)), Ok(None));
  }
}

/// The text of a number has room for a sign and for each scale, and for no byte more. What is far
/// too long is refused before memory is asked for.
#[test]
fn the_longest_text_of_a_number() {
  struct Large(usize);

  impl Limbs for Large {
    fn negative(&self) -> bool {
      false
    }

    fn limbs(&self) -> usize {
      self.0
    }

    fn limb(&self, i: usize) -> u64 {
      (i + 1 == self.0).into()
    }
  }

  let form = form("number", "text-number");
  let nines = |n: usize| "9".repeat(n);
  for (text, has_room) in [
    (format!("-0.{}", nines(65_535)), true),
    (nines(65_538), true),
    (format!("-{}", nines(65_538)), false),
    (format!("12.{}", nines(65_535)), true),
    (format!("123.{}", nines(65_535)), false),
  ] {
    let n = number(&text);
    let value = Some(ValueRef::Number(n.as_number()));
    let write = form.write(value, Global);
    let write = write.map(|made| made.param() == Param::Text(&text));
    assert_eq!(write, has_room.then_some(true).ok_or(Misfit::Range));
    let mut scratch = Scratch::new_in(Global);
    let read = form
      .read(Raw::Text(&text), &mut scratch)
      .map(|read| read == value);
    assert_eq!(read, has_room.then_some(true).ok_or(BadCell::Range));
  }

  let none = Metered::granting(0);
  let mut scratch = Scratch::new_in(&none);
  let one_more = nines(65_539);
  let read = form.read(Raw::Text(&one_more), &mut scratch);
  assert_eq!(read, Err(BadCell::Range));
  for (limbs, scale) in [(3_451, 0), (1 << 20, u16::MAX)] {
    let large = Large(limbs);
    let value = ValueRef::Number(Number::wide(&large).over(scale));
    let write = form.write(Some(value), &none);
    let write = write.map(|made| shown(made.param()));
    assert_eq!(write, Err(Misfit::Range), "{limbs} {scale}");
  }
}

/// Where a request for memory is refused there is no cell and no value, and none is held.
#[test]
fn memory() {
  let value = number(&format!("-{}.5", "123456789".repeat(6)));
  let value = value.as_number();
  for (of, word) in [
    ("decimal(76,18)", "decimal(76,18)"),
    ("decimal(76,18)", "text-number"),
  ] {
    let form = form(of, word);
    let write = |alloc: &Metered| {
      form
        .write(Some(ValueRef::Number(value)), alloc)
        .map(|made| shown(made.param()))
    };
    let all = Metered::granting_all();
    let cell = write(&all).unwrap();
    assert!(all.asked() > 0);
    for n in 0..all.asked() {
      let some = Metered::without(n);
      assert_eq!(write(&some), Err(Misfit::OutOfMemory), "{word} {n}");
      assert_eq!(some.held(), 0);
    }
    if let Some(text) = cell.strip_prefix("text ") {
      let read = |alloc: &Metered| {
        let mut scratch = Scratch::new_in(alloc);
        form
          .read(Raw::Text(text.trim_matches('"')), &mut scratch)
          .map(|v| v == Some(ValueRef::Number(value)))
      };
      let all = Metered::granting_all();
      assert_eq!(read(&all), Ok(true));
      assert!((0..all.asked()).all(|n| read(&Metered::without(n)) == Err(BadCell::OutOfMemory)));
    }
  }
  // what is short lies inside
  let none = Metered::granting(0);
  let short = |of, word, v| {
    form(of, word)
      .write(Some(v), &none)
      .map(|made| shown(made.param()))
  };
  let v = ValueRef::Number(Number::int(-15).over(1));
  assert_eq!(
    short("number", "text-number", v),
    Ok(r#"text "-1.5""#.into())
  );
  assert!(short("i128", "i128", ValueRef::Number(Number::int(-15))).is_ok());
}
