use crate::{
  enums::{Held, Meant},
  fixture::*,
  *,
};
use core::cmp::Ordering;
use std::format;

#[test]
fn values_of_two_kinds_are_neither_equal_nor_ordered() {
  for (i, a) in ONE_OF_EACH.iter().enumerate() {
    for (j, b) in ONE_OF_EACH.iter().enumerate() {
      assert_eq!(
        (a.partial_cmp(b), a == b),
        ((i == j).then_some(Ordering::Equal), i == j)
      )
    }
  }
  assert_eq!(ValueRef::from(7u8), n(70, 1));
}

#[test]
fn no_message_shows_a_value() {
  let shown = format!(
    "{:?}",
    [
      ValueRef::Number(Number::int(77777)),
      ValueRef::Float(77777.0),
      ValueRef::Text("77777"),
      ValueRef::Bytes(b"77777"),
      ValueRef::Time(Nanos::new(77777))
    ]
  );
  assert_eq!(
    shown,
    "[Number(..), Float(..), Text(..), Bytes(..), Time(..)]"
  );
  heap! {
    let kept = NumberBuf::parse("77777", 9).unwrap();
    let shown = format!("{kept:?} {:?} {:?}", kept.as_number(), kept.as_number().fit(Holds::signed(64)).unwrap());
    assert_eq!(shown, "NumberBuf(..) Number(..) Exact(NumberBuf(..))");
  }
  let shown = format!(
    "{:?} {:?} {:?}",
    Meant::Unknown(Held::Name("77777")),
    Held::Number(77777),
    Unstorable::no_name("state", 77777)
  );
  assert_eq!(
    shown,
    "Unknown(Name(..)) Number(..) NoName(NoNameUnstorable { of: \"state\", .. })"
  );
  assert!(!format!("{:?}", NoNameUnstorable::new("state", Some(77777))).contains("77777"));
  assert_eq!(
    [
      i64::read(ValueRef::Text("77777x")).unwrap_err(),
      u8::read(ValueRef::Text("77777")).unwrap_err(),
      bool::lift(n(77777, 0)).unwrap_err()
    ]
    .map(|e| format!("{e}")),
    [
      "a plain decimal number is wanted",
      "outside what the type holds",
      "a bool is wanted, and this is a number"
    ]
  );
}

#[test]
fn a_borrowed_value_crosses_threads() {
  fn sent<T: Send + Sync>() {}
  sent::<ValueRef<'_>>();
  sent::<Number<'_>>();
  sent::<BadValue>();
  heap! { sent::<NumberBuf>() }
  assert!(
    size_of::<ValueRef<'_>>() <= 64,
    "{}",
    size_of::<ValueRef<'_>>()
  );
}

#[test]
fn a_value_and_its_error_say_their_variant_without_showing_values() {
  let text = ValueRef::Text("s3cret");
  assert!(text.is_text() && !text.is_bool());
  assert!(ValueRef::Bool(true).is_bool());
  assert!(ValueRef::Number(Number::int(7)).is_number());
  assert!(ValueRef::Float(1.5).is_float());
  assert!(ValueRef::Bytes(b"a").is_bytes());
  assert!(ValueRef::Time(Nanos::new(1)).is_time());
  assert_eq!(text.unwrap_text(), "s3cret");
  assert_eq!(text.try_unwrap_bool(), Err(text));

  let panic_text = |f: fn()| {
    let err = std::panic::catch_unwind(f).unwrap_err();
    err
      .downcast_ref::<&str>()
      .map(|s| std::string::String::from(*s))
      .or_else(|| err.downcast_ref::<std::string::String>().cloned())
      .unwrap()
  };
  let cases: [(fn(), &str, &str); 6] = [
    (
      || {
        let _ = ValueRef::Bool(true).unwrap_text();
      },
      "Bool",
      "true",
    ),
    (
      || {
        let _ = ValueRef::Number(Number::int(77777)).unwrap_text();
      },
      "Number",
      "77777",
    ),
    (
      || {
        let _ = ValueRef::Float(77777.0).unwrap_bool();
      },
      "Float",
      "77777",
    ),
    (
      || {
        let _ = ValueRef::Text("s3cret").unwrap_bool();
      },
      "Text",
      "s3cret",
    ),
    (
      || {
        let _ = ValueRef::Bytes(b"s3cret").unwrap_bool();
      },
      "Bytes",
      "s3cret",
    ),
    (
      || {
        let _ = ValueRef::Time(Nanos::new(77777)).unwrap_bool();
      },
      "Time",
      "77777",
    ),
  ];
  for (f, variant, secret) in cases {
    let msg = panic_text(f);
    assert!(msg.contains(variant) && !msg.contains(secret), "{msg}");
  }

  let form = BadValue::Form("32 bytes");
  assert!(form.is_form() && !form.is_range());
  assert!(BadValue::Range.is_range() && BadValue::Finer.is_finer());
  assert_eq!(form.unwrap_form(), "32 bytes");
  assert_eq!(BadValue::Range.try_unwrap_form(), Err(BadValue::Range));
}
