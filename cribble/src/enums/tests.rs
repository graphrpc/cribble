use crate::{
  enums::{EnumValue, Held, Meant, NO_NAME},
  fixture::*,
  *,
};
use std::format;

#[test]
fn an_enum_keeps_a_value_that_it_does_not_know() {
  // by number: stored, found, and read as known by the build that knows it
  let v = old::Numbered::Other(2);
  assert_eq!(
    (
      old::Numbered::storable(&v),
      ValueRef::from(old::Numbered::lower(&v)),
      old::Numbered::lift(n(2, 0)),
      new::Numbered::lift(n(2, 0))
    ),
    (Ok(()), n(2, 0), Ok(v.clone()), Ok(new::Numbered::Done))
  );
  // by name, a name in the catch-all: the same
  heap! {
    let (v, done) = (old::HeldName::Other("done".into()), ValueRef::Text("done"));
    assert_eq!((old::HeldName::storable(&v), old::HeldName::lower(&v)), (Ok(()), "done"));
    assert_eq!((old::HeldName::lift(done), new::HeldName::lift(done)), (Ok(v.clone()), Ok(new::HeldName::Done)));
  }
  // by name, a number in the catch-all: refused by name, and never a silent digit
  assert_eq!(
    (
      old::Name::storable(&old::Name::Other(2)),
      old::Name::storable(&old::Name::Todo)
    ),
    (Err(Unstorable::no_name("name", 2)), Ok(()))
  );
  assert_eq!(
    format!("{}", Unstorable::no_name("name", 2)),
    "`name` is stored by name, and its unknown value 2 has none"
  );
  assert_eq!(
    old::Name::lift(ValueRef::Text("done")),
    Err(BadValue::Unknown(old::Name::META))
  );
  // the names are asked once: a catch-all that holds numbers is never handed one
  let done = ValueRef::Text("done");
  assert_eq!(
    [old::Name::META.lift(done), old::Name::META.read(done)],
    [Err(BadValue::Unknown(old::Name::META)); 2]
  );
  // in memory such a value is not `todo`, and no name is it
  let low = old::Name::lower(&old::Name::Other(2));
  assert!(low == NO_NAME && low != "2" && low != "done" && !low.is_empty());
  assert!(
    std::panic::catch_unwind(|| EnumMeta::by_name(
      "state",
      const { &[EnumValue::new("a"), EnumValue::new(NO_NAME)] }
    ))
    .is_err()
  );
}

/// Whoever writes a schema down gives each value a line of its own.
#[test]
fn a_value_is_named_as_a_member_is() {
  let is_made = |make: fn() -> EnumMeta| std::panic::catch_unwind(make).is_ok();
  let made: [fn() -> EnumMeta; 2] = [
    || {
      EnumMeta::by_name(
        "state",
        const { &[EnumValue::new("to do").with_was(&["öffen"])] },
      )
    },
    || EnumMeta::by_number("state", const { &[EnumValue::new("to do").with_number(1)] }),
  ];
  assert!(made.into_iter().all(is_made));
  let refused: [fn() -> EnumMeta; 5] = [
    || EnumMeta::by_name("state", const { &[EnumValue::new("")] }),
    || {
      EnumMeta::by_name(
        "state",
        const { &[EnumValue::new("a"), EnumValue::new("to\ndo")] },
      )
    },
    || {
      EnumMeta::by_name(
        "state",
        const { &[EnumValue::new("a").with_was(&["b", "c\u{85}"])] },
      )
    },
    || {
      EnumMeta::by_number(
        "state",
        const { &[EnumValue::new("to\tdo").with_number(1)] },
      )
    },
    || {
      EnumMeta::by_number(
        "state",
        const { &[EnumValue::new("a").with_number(1).with_was(&[""])] },
      )
    },
  ];
  assert!(!refused.into_iter().any(is_made));
}

#[test]
fn opening_an_enum_changes_no_stored_value() {
  assert_eq!(
    [Closed::lower(&Closed::Todo), Closed::lower(&Closed::Done)],
    [
      new::Name::lower(&new::Name::Todo),
      new::Name::lower(&new::Name::Done)
    ]
  );
  heap! {
    let held = [new::HeldName::lower(&new::HeldName::Todo), new::HeldName::lower(&new::HeldName::Done)];
    assert_eq!([Closed::lower(&Closed::Todo), Closed::lower(&Closed::Done)], held);
  }
  assert_eq!(
    [ClosedNumber::Todo, ClosedNumber::Done].map(|v| ClosedNumber::lower(&v).coefficient()),
    [new::Numbered::Todo, new::Numbered::Done].map(|v| new::Numbered::lower(&v).coefficient())
  );
  assert_eq!(
    (Closed::HOLDS, ClosedNumber::HOLDS),
    (new::Name::HOLDS, new::Numbered::HOLDS)
  );
}

#[test]
fn an_enum_is_read_in_any_case_unless_it_is_open_by_name() {
  let t = ValueRef::Text;
  assert_eq!(
    [
      Closed::read(t("DONE")),
      Closed::read(t("done")),
      Closed::lift(t("done")),
      Closed::lift(t("DONE")),
      Closed::read(t("dönE"))
    ],
    [
      Ok(Closed::Done),
      Ok(Closed::Done),
      Ok(Closed::Done),
      Err(BadValue::Unknown(Closed::META)),
      Err(BadValue::Unknown(Closed::META))
    ]
  );
  // or `Done` would never again ask for the rows that hold `Done`
  heap! {
    assert_eq!(new::HeldName::read(t("Done")), Ok(new::HeldName::Other("Done".into())));
    assert_eq!(new::HeldName::read(t("done")), Ok(new::HeldName::Done));
  }
  // beside a catch-all of numbers too: `Done` may be a value that this build does not know
  assert_eq!(
    [new::Name::read(t("Done")), new::Name::read(t("done"))],
    [Err(BadValue::Unknown(new::Name::META)), Ok(new::Name::Done)]
  );
  // an enum by number is asked for by its names too, since those are what a client is told
  assert_eq!(
    [
      ClosedNumber::read(t("Done")),
      ClosedNumber::read(n(20, 1)),
      ClosedNumber::read(n(3, 0)),
      ClosedNumber::read(n(15, 1)),
      ClosedNumber::lift(t("done"))
    ],
    [
      Ok(ClosedNumber::Done),
      Ok(ClosedNumber::Done),
      Err(BadValue::Unknown(ClosedNumber::META)),
      Err(BadValue::Unknown(ClosedNumber::META)),
      Err(BadValue::Kind(BadKind::new(
        KindName::Number,
        KindName::Text
      )))
    ]
  );
  assert_eq!(
    [
      new::Numbered::read(t("done")),
      new::Numbered::read(t("DONE")),
      new::Numbered::lift(n(-1, 0)),
      new::Numbered::lift(n(1 << 32, 0)),
      new::Numbered::lift(n(u32::MAX as i128, 0))
    ],
    [
      Ok(new::Numbered::Done),
      Ok(new::Numbered::Done),
      Err(BadValue::Range),
      Err(BadValue::Range),
      Ok(new::Numbered::Other(u32::MAX))
    ]
  );
  // one stored by name never takes a number, which it could not store
  assert_eq!(
    [new::Name::read(n(2, 0)).err(), Closed::read(n(2, 0)).err()],
    [Some(BadValue::Kind(BadKind::new(
      KindName::Text,
      KindName::Number
    ))); 2]
  );
  assert_eq!(
    format!("{}", Closed::read(t("gone")).unwrap_err()),
    "no value of `closed`, which has `todo`, `done`"
  );
  // two names that differ in case alone: the exact one first
  const TWO: &EnumMeta = &EnumMeta::by_name("two", &[EnumValue::new("a"), EnumValue::new("A")]);
  assert_eq!(
    [TWO.read(t("A")), TWO.read(t("a"))],
    [Ok(Meant::Value(1)), Ok(Meant::Value(0))]
  );
  let was = EnumMeta::by_name(
    "state",
    const { &[EnumValue::new("open").with_was(&["new"])] },
  )
  .with_was(&["phase"]);
  assert_eq!(
    (
      was.was(),
      was.values()[0].was(),
      was.is_open(),
      was.is_by_number()
    ),
    (&["phase"][..], &["new"][..], false, false)
  );
}

#[test]
fn enum_answers_say_their_variant_without_showing_values() {
  let value = Meant::Value(2);
  let unknown = Meant::Unknown(Held::Name("s3cret"));
  assert!(value.is_value() && !value.is_unknown());
  assert!(unknown.is_unknown() && !unknown.is_value());
  assert_eq!(value.unwrap_value(), 2);
  assert_eq!(unknown.try_unwrap_value(), Err(unknown));
  assert_eq!(unknown.unwrap_unknown(), Held::Name("s3cret"));
  assert_eq!(value.try_unwrap_unknown(), Err(value));

  let name = Held::Name("s3cret");
  let number = Held::Number(77777);
  assert!(name.is_name() && !name.is_number());
  assert!(number.is_number() && !number.is_name());
  assert_eq!(name.unwrap_name(), "s3cret");
  assert_eq!(number.try_unwrap_name(), Err(number));
  assert_eq!(number.unwrap_number(), 77777);
  assert_eq!(name.try_unwrap_number(), Err(name));

  let panic_text = |f: fn()| {
    let err = std::panic::catch_unwind(f).unwrap_err();
    err
      .downcast_ref::<&str>()
      .map(|s| std::string::String::from(*s))
      .or_else(|| err.downcast_ref::<std::string::String>().cloned())
      .unwrap()
  };
  let on_name = panic_text(|| {
    let _ = Held::Name("s3cret").unwrap_number();
  });
  assert!(
    on_name.contains("Name") && !on_name.contains("s3cret"),
    "{on_name}"
  );
  let on_number = panic_text(|| {
    let _ = Held::Number(77777).unwrap_name();
  });
  assert!(
    on_number.contains("Number") && !on_number.contains("77777"),
    "{on_number}"
  );
}
