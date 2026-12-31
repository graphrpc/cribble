use crate::{fixture::*, *};

/// A value of one length, and a type that holds one.
enum Digest {}

impl Scalar for Digest {
  type Value = [u8; 32];
  type Kind = kind::Bytes;
  type Ops = ops::Equal;
  const LENGTH: Length = Length::exactly(32);

  fn lower(v: &[u8; 32]) -> &[u8] {
    v
  }
}

impl Lift for Digest {
  fn lift(v: ValueRef<'_>) -> Result<[u8; 32], BadValue> {
    let ValueRef::Bytes(b) = v else {
      return Err(BadValue::Kind(BadKind::new(KindName::Bytes, v.kind())));
    };
    b.try_into().map_err(|_| BadValue::Form("32 bytes"))
  }
}

struct Short;

impl Scalar for Short {
  type Value = [u8; 32];
  type Kind = <Digest as Scalar>::Kind;
  type Ops = <Digest as Scalar>::Ops;
  const LENGTH: Length = Digest::LENGTH;

  fn lower(v: &[u8; 32]) -> &[u8] {
    Digest::lower(v)
  }
}

#[test]
fn what_two_types_hold_is_compared_whole() {
  let all = [
    Holds::UNSTATED,
    Holds::unsigned(64),
    Holds::signed(64),
    Holds::signed(65),
    Holds::decimal(18, 0),
    Holds::decimal(19, 0),
    Holds::decimal(18, 8),
    Holds::decimal_i128(0),
    Holds::decimal(38, 0),
    Holds::flags(7),
    Holds::flags(8),
    Holds::unsigned(63),
    Holds::unsigned(64).with_all_bits(),
  ];
  for (i, a) in all.iter().enumerate() {
    for (j, b) in all.iter().enumerate() {
      assert_eq!((a == b, a.same(*b)), (i == j, i == j), "{a:?} {b:?}")
    }
  }
  assert_eq!(
    [
      i8::HOLDS,
      u8::HOLDS,
      u128::HOLDS,
      core::num::NonZero::<u16>::HOLDS,
      char::HOLDS,
      f64::HOLDS,
      <&str>::HOLDS
    ],
    [
      Holds::signed(8),
      Holds::unsigned(8),
      Holds::unsigned(128),
      Holds::unsigned(16),
      Holds::unsigned(21),
      Holds::UNSTATED,
      Holds::UNSTATED
    ]
  );
  assert_eq!(
    [
      Holds::flags(1 << 62).bits(),
      Holds::UNSTATED.bits(),
      Holds::decimal_i128(3).bits()
    ],
    [Some(63), None, Some(128)]
  );
}

/// That all of its bits are used is a word about a `u64`, and changes neither which numbers it holds
/// nor how one is written.
#[test]
fn a_u64_that_uses_all_its_bits_holds_the_same() {
  let (plain, all) = (Holds::unsigned(64), Holds::unsigned(64).with_all_bits());
  let is_said = |of: Holds| of.form().unwrap_integer().uses_all_bits();
  assert_eq!((is_said(plain), is_said(all)), (false, true));
  assert_eq!(all.with_all_bits(), all);
  let facts = |of: Holds| (of.bits(), of.is_signed(), of.scale());
  assert_eq!(facts(plain), facts(all));
  for n in [-1, 0, 1, 1 << 63, u64::MAX.into(), 1 << 64] {
    let written = |of| {
      let mut out = [0; 8];
      let len = stored::write(Number::int(n), of, &mut out).ok();
      (len, out)
    };
    assert_eq!(written(plain), written(all), "{n}")
  }
  let others = [
    Holds::UNSTATED,
    Holds::unsigned(32),
    Holds::unsigned(63),
    Holds::unsigned(65),
    Holds::unsigned(128),
    Holds::signed(64),
    Holds::decimal(19, 0),
    Holds::flags(1),
  ];
  for other in others {
    let is_refused = std::panic::catch_unwind(|| other.with_all_bits()).is_err();
    assert!(is_refused, "{other:?}")
  }
}

#[test]
fn a_type_states_how_long_it_is() {
  const fn said<S: Scalar>(max: u32) -> Length {
    S::LENGTH.with_max(max)
  }

  const NAME: Length = said::<&str>(200);
  const ALL: Length = said::<Digest>(32);
  const LESS: Length = said::<Closed>(4);
  assert_eq!(
    [
      Closed::LENGTH,
      old::Name::LENGTH,
      ClosedNumber::LENGTH,
      Short::LENGTH,
      <&str>::LENGTH
    ],
    [
      Length::at_most(4),
      Length::at_most(4),
      Length::UNSTATED,
      Length::exactly(32),
      Length::UNSTATED
    ]
  );
  heap! {
    use std::string::String;
    assert_eq!((new::HeldName::LENGTH, String::LENGTH), (Length::UNSTATED, Length::UNSTATED));
  }
  assert_eq!(
    [NAME, ALL, LESS],
    [
      Length::at_most(200),
      Length::exactly(32),
      Length::at_most(4)
    ]
  );
  assert_eq!(
    [Length::exactly(3), Length::at_most(3), Length::UNSTATED].map(|l| (l.most(), l.is_exact())),
    [(Some(3), true), (Some(3), false), (None, false)]
  );
  codec::<Digest>(&[[0; 32], [1; 32], [255; 32]]);
  assert_eq!(
    Digest::lift(ValueRef::Bytes(&[0; 31])),
    Err(BadValue::Form("32 bytes"))
  );
  let int = Holds::signed(64).form();
  assert!(int.is_integer() && !int.is_unstated() && HoldsForm::Unstated.is_unstated());
  assert_eq!(int.unwrap_integer(), IntegerForm::new(true, 64, false));
  assert_eq!(
    HoldsForm::Unstated.try_unwrap_integer(),
    Err(HoldsForm::Unstated)
  );
}
