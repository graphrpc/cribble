use super::*;
use std::{collections::BTreeSet, vec::Vec};

#[test]
fn every_parameter_stands_in_a_field_and_every_shared_input_is_there() {
  fn used(of: Of, seen: &mut BTreeSet<u8>) {
    match of {
      Of::Param(n) | Of::List(n) => {
        seen.insert(n);
      }
      Of::Shared(SharedOf { name, args }) => {
        let input = inputs().iter().find(|i| i.name() == name).expect(name);
        assert_eq!(args.len(), input.params().len(), "{name}");
        args.iter().for_each(|a| used(*a, seen));
      }
      _ => {}
    }
  }
  for i in inputs() {
    let mut seen = BTreeSet::new();
    i.fields().for_each(|f| used(f.of(), &mut seen));
    assert!(
      seen.iter().copied().eq(0..i.params().len() as u8),
      "{}",
      i.name()
    );
  }
}

#[test]
fn the_inputs_are_sorted_and_each_field_stands_once() {
  let names: Vec<_> = inputs().iter().map(Input::name).collect();
  assert_eq!(
    names,
    [
      "Each",
      "EachOrNull",
      "Equal",
      "EqualOrNull",
      "Flags",
      "FlagsOrNull",
      "Items",
      "ItemsOrNull",
      "Matching",
      "MatchingOrNull",
      "Ordered",
      "OrderedOrNull",
      "Span",
      "Stretch",
      "StretchOrNull",
      "Textual",
      "TextualOrNull",
      "To"
    ]
  );
  assert!(names.is_sorted());
  for i in inputs() {
    assert_eq!(
      i.fields()
        .map(InputField::wire)
        .collect::<BTreeSet<_>>()
        .len(),
      i.fields().count(),
      "{}",
      i.name()
    );
  }
}

#[test]
fn a_twin_is_its_input_with_the_tests_on_null_in_front() {
  let find = |name: &str| inputs().iter().find(|i| i.name() == name);
  let mut twins = 0;
  for twin in inputs() {
    let Some(one) = twin.name().strip_suffix("OrNull") else {
      continue;
    };
    let one = find(one).expect(one);
    let front: Vec<_> = twin
      .fields()
      .take(twin.fields().count() - one.fields().count())
      .map(InputField::wire)
      .collect();
    let has_eq = one.fields().any(|f| f.wire() == "eq");
    assert_eq!(
      front,
      if has_eq {
        &["isNull", "differsFrom"][..]
      } else {
        &["isNull"]
      },
      "{}",
      twin.name()
    );
    assert!(
      twin.fields().skip(front.len()).eq(one.fields()) && twin.params() == one.params(),
      "{}",
      twin.name()
    );
    twins += 1;
  }
  assert_eq!(twins, 8);
  assert!(find("SpanOrNull").is_none() && find("ToOrNull").is_none());
}

#[test]
fn only_a_range_has_fields_that_are_always_there() {
  assert!(
    inputs()
      .iter()
      .flat_map(Input::fields)
      .all(|f| f.needed() == (f.wire() == "start" || f.wire() == "end"))
  );
}

#[test]
fn a_name_on_the_wire_is_the_rust_name_in_camel_case() {
  let camel = |rust: &str| {
    let mut up = false;
    rust
      .chars()
      .filter_map(|c| {
        if c == '_' {
          up = true;
          None
        } else if core::mem::take(&mut up) {
          Some(c.to_ascii_uppercase())
        } else {
          Some(c)
        }
      })
      .collect::<std::string::String>()
  };
  for f in inputs().iter().flat_map(Input::fields) {
    assert_eq!(
      f.wire(),
      if f.rust() == "is_in" {
        "in".into()
      } else {
        camel(f.rust())
      }
    );
  }
  let words: Vec<_> = WORDS.iter().map(|w| (w.name(), w.values())).collect();
  assert_eq!(
    words,
    [
      ("Direction", &[("Asc", "ASC"), ("Desc", "DESC")][..]),
      ("Nulls", &[("First", "FIRST"), ("Last", "LAST")])
    ]
  );
}

/// Whoever writes an input to a wire gives each operator its word or a number there. A line that
/// changes here, or goes, breaks what others have stored or sent. A new one may come.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn an_operator_stays_what_it_is() {
  use std::{borrow::ToOwned, format, string::String};

  fn text(of: Of, params: &[&str]) -> String {
    match of {
      Of::Param(n) => params[usize::from(n)].to_owned(),
      Of::List(n) => format!("[{}!]", params[usize::from(n)]),
      Of::Text => "String".into(),
      Of::Flag => "Boolean".into(),
      Of::Int => "Int".into(),
      Of::Shared(SharedOf { name, args }) => {
        let args: Vec<_> = args.iter().map(|a| text(*a, params)).collect();
        format!("{name}<{}>", args.join(", "))
      }
    }
  }
  let mut said = String::new();
  for i in inputs() {
    said += &format!("{}<{}>\n", i.name(), i.params().join(", "));
    for f in i.fields() {
      let must = if f.needed() { "!" } else { "" };
      said += &format!("  {}: {}{must}\n", f.wire(), text(f.of(), i.params()));
    }
  }
  for word in WORDS {
    let values: Vec<_> = word.values().iter().map(|(_, wire)| *wire).collect();
    said += &format!("{} = {}\n", word.name(), values.join(" | "))
  }
  let there: Vec<_> = include_str!("inputs.txt").lines().collect();
  assert_eq!(said.lines().collect::<Vec<_>>(), there)
}

#[test]
fn what_a_field_holds_can_be_asked_for() {
  assert!(Of::Param(1).is_param() && Of::List(2).is_list() && Of::Text.is_text());
  assert_eq!(Of::Param(1).unwrap_param(), 1);
  assert_eq!(Of::Text.try_unwrap_param(), Err(Of::Text));
  assert_eq!(Of::List(2).unwrap_list(), 2);
  assert_eq!(Of::Int.try_unwrap_shared(), Err(Of::Int));
}
