use crate::*;
use core::marker::PhantomData;

#[test]
fn a_type_over_another_has_the_operators_of_its_inside_or_fewer() {
  use kind::{Number, Text};
  use ops::*;
  type Pattern = Ops<true, true, true, false, true>;

  struct Of<K, O>(PhantomData<(K, O)>);

  impl<K: Kind, O: OpsOn<K>> Scalar for Of<K, O> {
    type Value = ();
    type Kind = K;
    type Ops = O;

    fn lower(_: &()) -> K::Ref<'_> {
      unreachable!("there is no value")
    }
  }

  fn may<K: Kind, O: OpsOn<K>, In: OpsOn<K>>() -> bool {
    std::panic::catch_unwind(fewer::<Of<K, O>, Of<K, In>>).is_ok()
  }

  assert_eq!(
    [
      may::<Text, Opaque, Opaque>(),
      may::<Text, Opaque, Pattern>(),
      may::<Text, Equal, Ordered>(),
      may::<Text, Pattern, Pattern>(),
      may::<Number, Flags, Flags>(),
      may::<Number, Equal, Flags>()
    ],
    [true; 6]
  );
  // each lacks one: equality, an order, text, regular expressions, bits
  assert_eq!(
    [
      may::<Text, Equal, Opaque>(),
      may::<Text, Ordered, Equal>(),
      may::<Text, Textual, Ordered>(),
      may::<Text, Pattern, Textual>(),
      may::<Number, Flags, Equal>()
    ],
    [false; 5]
  );
}

#[test]
fn an_operator_exists_or_not_for_the_program_as_for_the_compiler() {
  fn set<K: Kind, O: ops::OpsOn<K>>() -> [bool; 5] {
    let s = O::SET;
    [s.eq(), s.ord(), s.text(), s.bits(), s.regex()]
  }

  type Pattern = ops::Ops<true, true, true, false, true>;
  assert_eq!(
    [
      set::<kind::Text, ops::Opaque>(),
      set::<kind::Text, ops::Equal>(),
      set::<kind::Text, ops::Ordered>(),
      set::<kind::Text, ops::Textual>(),
      set::<kind::Text, Pattern>(),
      set::<kind::Number, ops::Flags>(),
      set::<kind::Octet, ops::Flags>()
    ],
    [
      [false; 5],
      [true, false, false, false, false],
      [true, true, false, false, false],
      [true, true, true, false, false],
      [true, true, true, false, true],
      [true, false, false, true, false],
      [true, false, false, true, false]
    ]
  );
  macro_rules! every {
    ($($k:ident)*) => { $(
      let sets = [
        set::<kind::$k, ops::Opaque>(),
        set::<kind::$k, ops::Equal>(),
        set::<kind::$k, ops::Ordered>(),
        set::<kind::$k, ops::Ops<false, true, false, false, false>>(),
      ];
      assert_eq!(
        sets,
        [
          [false, false, false, false, false],
          [true, false, false, false, false],
          [true, true, false, false, false],
          [false, true, false, false, false],
        ]
      );
    )* };
  }
  every!(Bool Number Octet Float Text Bytes Time);

  fn generic_base<K: Kind>() -> [[bool; 5]; 3] {
    [
      set::<K, ops::Opaque>(),
      set::<K, ops::Equal>(),
      set::<K, ops::Ordered>(),
    ]
  }
  assert_eq!(generic_base::<kind::Bool>(), generic_base::<kind::Text>());
  assert_eq!(generic_base::<kind::Number>(), generic_base::<kind::Time>());
  assert_eq!(generic_base::<kind::Octet>(), generic_base::<kind::Bytes>());
  assert_eq!(
    generic_base::<kind::Float>(),
    generic_base::<kind::Number>()
  );
  fn has<O: ops::HasEq + ops::HasOrd + ops::HasText + ops::HasRegex>() {}
  has::<Pattern>();
  fn bits<O: ops::HasEq + ops::HasBits>() {}
  bits::<ops::Flags>();
  assert_eq!(
    [
      <kind::Octet as Kind>::NAME,
      <kind::Number as Kind>::NAME,
      <u8 as Scalar>::Kind::NAME
    ],
    [KindName::Number; 3]
  );
}
