use super::*;
use crate::{
  FilterInput, Gate, Rejection, Settings,
  fixture::entities::*,
  input::{
    Direction, Each, EachOrNull, Equal, EqualOrNull, Flags, FlagsOrNull, Items, ItemsOrNull,
    Matching, MatchingOrNull, Nulls, Ordered, OrderedOrNull, Presence, Span, Stretch,
    StretchOrNull, Textual, TextualOrNull, To,
  },
  read::Reader,
};
use cribble_model::{WORDS, inputs};
use packvec::Utf8Bytes;
use serde_1::{
  Deserialize, Deserializer, Serialize, Serializer,
  de::{self, DeserializeSeed, EnumAccess, MapAccess, SeqAccess, VariantAccess, Visitor},
  ser::{self, SerializeMap, SerializeSeq, SerializeStruct},
};
use serde_json::{Value, from_str, to_string, to_value};
use std::{
  alloc::Allocator,
  boxed::Box,
  collections::BTreeSet,
  fmt::Debug,
  format,
  string::{String, ToString},
  vec,
  vec::Vec,
};

fn txt(s: &str) -> Utf8Bytes {
  Utf8Bytes::try_copy_from_str(s).unwrap()
}

#[track_caller]
fn round_trip<T>(value: &T) -> Value
where
  T: Serialize + for<'de> Deserialize<'de> + PartialEq + Debug,
{
  let json = to_string(value).unwrap();
  let back: T = from_str(&json).unwrap();
  assert_eq!(&back, value, "{json}");
  from_str(&json).unwrap()
}

#[track_caller]
fn wire_keys<T>(name: &str, empty: &T, full: &T, all_null: &T)
where
  T: Serialize + for<'de> Deserialize<'de> + PartialEq + Debug,
{
  let expected: BTreeSet<&str> = inputs()
    .iter()
    .find(|input| input.name() == name)
    .unwrap_or_else(|| panic!("missing model input {name}"))
    .fields()
    .map(|f| f.wire())
    .collect();

  // Absent fields are omitted.
  assert_eq!(to_string(empty).unwrap(), "{}", "{name} empty");
  assert_eq!(from_str::<T>("{}").unwrap(), *empty, "{name} empty parse");
  wire_round_trip(empty);

  // Populated fields match `cribble_model::inputs()` wire names and round-trip.
  let full_json = round_trip(full);
  wire_round_trip(full);
  let full_keys: BTreeSet<&str> = full_json
    .as_object()
    .unwrap()
    .keys()
    .map(String::as_str)
    .collect();
  assert_eq!(full_keys, expected, "{name} full keys");

  // Null fields serialize as `null` and round-trip as `Presence::Null`.
  let null_json = round_trip(all_null);
  wire_round_trip(all_null);
  let null_map = null_json.as_object().unwrap();
  let null_keys: BTreeSet<&str> = null_map.keys().map(String::as_str).collect();
  assert_eq!(null_keys, expected, "{name} null keys");
  assert!(
    null_map.values().all(Value::is_null),
    "{name} null values: {null_json}"
  );

  // Unknown field is an error that names it.
  let unknown = from_str::<T>(r#"{"noSuchWireField":1}"#)
    .unwrap_err()
    .to_string();
  assert!(unknown.contains("noSuchWireField"), "{name}: {unknown}");

  // Duplicate field is an error that names it (both null-then-null and first-field check).
  for field in &expected {
    let dup = format!(r#"{{"{field}":null,"{field}":null}}"#);
    let err = from_str::<T>(&dup).unwrap_err().to_string();
    assert!(err.contains(field), "{name} dup {field}: {err}");
  }
}

#[test]
fn every_shipped_input_round_trips_and_matches_model_wire_names() {
  let inner = || Equal::default().with_eq(1i64);
  let count = || Ordered::default().with_gt(2i32);
  let span = || Span::new(1i64, 5i64);

  wire_keys(
    "Each",
    &Each::<Equal<i64>>::default(),
    &Each::default()
      .with_any(inner())
      .with_all(inner())
      .with_none(inner())
      .with_is_empty(false)
      .with_count(count()),
    &Each::<Equal<i64>>::default()
      .with_any(Presence::Null)
      .with_all(Presence::Null)
      .with_none(Presence::Null)
      .with_is_empty(Presence::Null)
      .with_count(Presence::Null),
  );

  wire_keys(
    "EachOrNull",
    &EachOrNull::<Equal<i64>>::default(),
    &EachOrNull::default()
      .with_is_null(false)
      .with_any(inner())
      .with_all(inner())
      .with_none(inner())
      .with_is_empty(true)
      .with_count(count()),
    &EachOrNull::<Equal<i64>>::default()
      .with_is_null(Presence::Null)
      .with_any(Presence::Null)
      .with_all(Presence::Null)
      .with_none(Presence::Null)
      .with_is_empty(Presence::Null)
      .with_count(Presence::Null),
  );

  wire_keys(
    "Equal",
    &Equal::<i64>::default(),
    &Equal::default()
      .with_eq(1)
      .with_ne(2)
      .with_is_in(vec![3, 4])
      .with_not_in(vec![5]),
    &Equal::<i64>::default()
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null),
  );

  wire_keys(
    "EqualOrNull",
    &EqualOrNull::<i64>::default(),
    &EqualOrNull::default()
      .with_is_null(false)
      .with_differs_from(0)
      .with_eq(1)
      .with_ne(2)
      .with_is_in(vec![3])
      .with_not_in(vec![4]),
    &EqualOrNull::<i64>::default()
      .with_is_null(Presence::Null)
      .with_differs_from(Presence::Null)
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null),
  );

  wire_keys(
    "Flags",
    &Flags::<u32>::default(),
    &Flags::default()
      .with_eq(1)
      .with_ne(2)
      .with_is_in(vec![3])
      .with_not_in(vec![4])
      .with_has_all(5)
      .with_has_any(6)
      .with_has_none(7),
    &Flags::<u32>::default()
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_has_all(Presence::Null)
      .with_has_any(Presence::Null)
      .with_has_none(Presence::Null),
  );

  wire_keys(
    "FlagsOrNull",
    &FlagsOrNull::<u32>::default(),
    &FlagsOrNull::default()
      .with_is_null(true)
      .with_differs_from(0)
      .with_eq(1)
      .with_ne(2)
      .with_is_in(vec![3])
      .with_not_in(vec![4])
      .with_has_all(5)
      .with_has_any(6)
      .with_has_none(7),
    &FlagsOrNull::<u32>::default()
      .with_is_null(Presence::Null)
      .with_differs_from(Presence::Null)
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_has_all(Presence::Null)
      .with_has_any(Presence::Null)
      .with_has_none(Presence::Null),
  );

  wire_keys(
    "Items",
    &Items::<i64, Equal<i64>>::default(),
    &Items::default()
      .with_has(1)
      .with_has_all(vec![2])
      .with_has_any(vec![3])
      .with_within_set(vec![4])
      .with_any(inner())
      .with_all(inner())
      .with_none(inner())
      .with_is_empty(false)
      .with_count(count()),
    &Items::<i64, Equal<i64>>::default()
      .with_has(Presence::Null)
      .with_has_all(Presence::Null)
      .with_has_any(Presence::Null)
      .with_within_set(Presence::Null)
      .with_any(Presence::Null)
      .with_all(Presence::Null)
      .with_none(Presence::Null)
      .with_is_empty(Presence::Null)
      .with_count(Presence::Null),
  );

  wire_keys(
    "ItemsOrNull",
    &ItemsOrNull::<i64, Equal<i64>>::default(),
    &ItemsOrNull::default()
      .with_is_null(false)
      .with_has(1)
      .with_has_all(vec![2])
      .with_has_any(vec![3])
      .with_within_set(vec![4])
      .with_any(inner())
      .with_all(inner())
      .with_none(inner())
      .with_is_empty(false)
      .with_count(count()),
    &ItemsOrNull::<i64, Equal<i64>>::default()
      .with_is_null(Presence::Null)
      .with_has(Presence::Null)
      .with_has_all(Presence::Null)
      .with_has_any(Presence::Null)
      .with_within_set(Presence::Null)
      .with_any(Presence::Null)
      .with_all(Presence::Null)
      .with_none(Presence::Null)
      .with_is_empty(Presence::Null)
      .with_count(Presence::Null),
  );

  wire_keys(
    "Matching",
    &Matching::<String>::default(),
    &Matching::default()
      .with_eq(String::from("a"))
      .with_ne(String::from("b"))
      .with_is_in(vec![String::from("c")])
      .with_not_in(vec![String::from("d")])
      .with_lt(String::from("e"))
      .with_le(String::from("f"))
      .with_gt(String::from("g"))
      .with_ge(String::from("h"))
      .with_starts_with(txt("pre"))
      .with_ends_with(txt("suf"))
      .with_contains(txt("mid"))
      .with_ascii_ci(true)
      .with_matches(txt("^[a-z]+$")),
    &Matching::<String>::default()
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_lt(Presence::Null)
      .with_le(Presence::Null)
      .with_gt(Presence::Null)
      .with_ge(Presence::Null)
      .with_starts_with(Presence::Null)
      .with_ends_with(Presence::Null)
      .with_contains(Presence::Null)
      .with_ascii_ci(Presence::Null)
      .with_matches(Presence::Null),
  );

  wire_keys(
    "MatchingOrNull",
    &MatchingOrNull::<String>::default(),
    &MatchingOrNull::default()
      .with_is_null(false)
      .with_differs_from(String::from("z"))
      .with_eq(String::from("a"))
      .with_ne(String::from("b"))
      .with_is_in(vec![String::from("c")])
      .with_not_in(vec![String::from("d")])
      .with_lt(String::from("e"))
      .with_le(String::from("f"))
      .with_gt(String::from("g"))
      .with_ge(String::from("h"))
      .with_starts_with(txt("pre"))
      .with_ends_with(txt("suf"))
      .with_contains(txt("mid"))
      .with_ascii_ci(false)
      .with_matches(txt("a+")),
    &MatchingOrNull::<String>::default()
      .with_is_null(Presence::Null)
      .with_differs_from(Presence::Null)
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_lt(Presence::Null)
      .with_le(Presence::Null)
      .with_gt(Presence::Null)
      .with_ge(Presence::Null)
      .with_starts_with(Presence::Null)
      .with_ends_with(Presence::Null)
      .with_contains(Presence::Null)
      .with_ascii_ci(Presence::Null)
      .with_matches(Presence::Null),
  );

  wire_keys(
    "Ordered",
    &Ordered::<i64>::default(),
    &Ordered::default()
      .with_eq(1)
      .with_ne(2)
      .with_is_in(vec![3])
      .with_not_in(vec![4])
      .with_lt(5)
      .with_le(6)
      .with_gt(7)
      .with_ge(8),
    &Ordered::<i64>::default()
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_lt(Presence::Null)
      .with_le(Presence::Null)
      .with_gt(Presence::Null)
      .with_ge(Presence::Null),
  );

  wire_keys(
    "OrderedOrNull",
    &OrderedOrNull::<i64>::default(),
    &OrderedOrNull::default()
      .with_is_null(false)
      .with_differs_from(0)
      .with_eq(1)
      .with_ne(2)
      .with_is_in(vec![3])
      .with_not_in(vec![4])
      .with_lt(5)
      .with_le(6)
      .with_gt(7)
      .with_ge(8),
    &OrderedOrNull::<i64>::default()
      .with_is_null(Presence::Null)
      .with_differs_from(Presence::Null)
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_lt(Presence::Null)
      .with_le(Presence::Null)
      .with_gt(Presence::Null)
      .with_ge(Presence::Null),
  );

  wire_keys(
    "Span",
    &Span::<i64>::default(),
    &Span::new(1, 5),
    &Span::<i64>::default()
      .with_start(Presence::Null)
      .with_end(Presence::Null),
  );

  wire_keys(
    "Stretch",
    &Stretch::<i64>::default(),
    &Stretch::default()
      .with_overlaps(span())
      .with_encloses(span())
      .with_enclosed_by(span()),
    &Stretch::<i64>::default()
      .with_overlaps(Presence::Null)
      .with_encloses(Presence::Null)
      .with_enclosed_by(Presence::Null),
  );

  wire_keys(
    "StretchOrNull",
    &StretchOrNull::<i64>::default(),
    &StretchOrNull::default()
      .with_is_null(false)
      .with_overlaps(span())
      .with_encloses(span())
      .with_enclosed_by(span()),
    &StretchOrNull::<i64>::default()
      .with_is_null(Presence::Null)
      .with_overlaps(Presence::Null)
      .with_encloses(Presence::Null)
      .with_enclosed_by(Presence::Null),
  );

  wire_keys(
    "Textual",
    &Textual::<String>::default(),
    &Textual::default()
      .with_eq(String::from("a"))
      .with_ne(String::from("b"))
      .with_is_in(vec![String::from("c")])
      .with_not_in(vec![String::from("d")])
      .with_lt(String::from("e"))
      .with_le(String::from("f"))
      .with_gt(String::from("g"))
      .with_ge(String::from("h"))
      .with_starts_with(txt("pre"))
      .with_ends_with(txt("suf"))
      .with_contains(txt("mid"))
      .with_ascii_ci(true),
    &Textual::<String>::default()
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_lt(Presence::Null)
      .with_le(Presence::Null)
      .with_gt(Presence::Null)
      .with_ge(Presence::Null)
      .with_starts_with(Presence::Null)
      .with_ends_with(Presence::Null)
      .with_contains(Presence::Null)
      .with_ascii_ci(Presence::Null),
  );

  wire_keys(
    "TextualOrNull",
    &TextualOrNull::<String>::default(),
    &TextualOrNull::default()
      .with_is_null(false)
      .with_differs_from(String::from("z"))
      .with_eq(String::from("a"))
      .with_ne(String::from("b"))
      .with_is_in(vec![String::from("c")])
      .with_not_in(vec![String::from("d")])
      .with_lt(String::from("e"))
      .with_le(String::from("f"))
      .with_gt(String::from("g"))
      .with_ge(String::from("h"))
      .with_starts_with(txt("pre"))
      .with_ends_with(txt("suf"))
      .with_contains(txt("mid"))
      .with_ascii_ci(false),
    &TextualOrNull::<String>::default()
      .with_is_null(Presence::Null)
      .with_differs_from(Presence::Null)
      .with_eq(Presence::Null)
      .with_ne(Presence::Null)
      .with_is_in(Presence::Null)
      .with_not_in(Presence::Null)
      .with_lt(Presence::Null)
      .with_le(Presence::Null)
      .with_gt(Presence::Null)
      .with_ge(Presence::Null)
      .with_starts_with(Presence::Null)
      .with_ends_with(Presence::Null)
      .with_contains(Presence::Null)
      .with_ascii_ci(Presence::Null),
  );

  wire_keys(
    "To",
    &To::<Equal<i64>>::default(),
    &To::default().with_is(inner()).with_is_found(true),
    &To::<Equal<i64>>::default()
      .with_is(Presence::Null)
      .with_is_found(Presence::Null),
  );

  assert_eq!(inputs().len(), 18);
}

#[test]
fn direction_nulls_and_paging_round_trip() {
  let words = |name: &str| {
    WORDS
      .iter()
      .find(|w| w.name() == name)
      .unwrap()
      .values()
      .iter()
      .map(|(_, wire)| *wire)
      .collect::<Vec<_>>()
  };
  assert_eq!(
    [Direction::Asc, Direction::Desc].map(|v| to_value(v).unwrap()),
    words("Direction")
      .into_iter()
      .map(Value::from)
      .collect::<Vec<_>>()
      .as_slice()
  );
  assert_eq!(from_str::<Direction>(r#""ASC""#).unwrap(), Direction::Asc);
  assert_eq!(from_str::<Direction>(r#""DESC""#).unwrap(), Direction::Desc);

  assert_eq!(
    [Nulls::First, Nulls::Last].map(|v| to_value(v).unwrap()),
    words("Nulls")
      .into_iter()
      .map(Value::from)
      .collect::<Vec<_>>()
      .as_slice()
  );
  assert_eq!(from_str::<Nulls>(r#""FIRST""#).unwrap(), Nulls::First);
  assert_eq!(from_str::<Nulls>(r#""LAST""#).unwrap(), Nulls::Last);

  // Paging: empty omits all fields; populated round-trips; borrowed `&str` works; null maps to None.
  let empty = Paging::<String>::new();
  assert_eq!(to_string(&empty).unwrap(), "{}");
  let back: Paging<String> = from_str("{}").unwrap();
  assert_eq!(
    (back.first(), back.after(), back.last(), back.before()),
    (None, None, None, None)
  );

  let forward = Paging::new()
    .with_first(Some(20))
    .with_after(Some(String::from("tok1")));
  let json = to_string(&forward).unwrap();
  assert_eq!(json, r#"{"first":20,"after":"tok1"}"#);
  let back: Paging<String> = from_str(&json).unwrap();
  assert_eq!(
    (
      back.first(),
      back.after().map(String::as_str),
      back.last(),
      back.before()
    ),
    (Some(20), Some("tok1"), None, None)
  );

  let borrowed: Paging<&str> = from_str(r#"{"last":5,"before":"tok2"}"#).unwrap();
  assert_eq!(
    (
      borrowed.first(),
      borrowed.after(),
      borrowed.last(),
      borrowed.before()
    ),
    (None, None, Some(5), Some(&"tok2"))
  );
  assert_eq!(
    to_string(&borrowed).unwrap(),
    r#"{"last":5,"before":"tok2"}"#
  );

  let nulls: Paging<String> =
    from_str(r#"{"first":null,"after":null,"last":null,"before":null}"#).unwrap();
  assert_eq!(
    (nulls.first(), nulls.after(), nulls.last(), nulls.before()),
    (None, None, None, None)
  );
  assert_eq!(to_string(&nulls).unwrap(), "{}");

  // In `Paging`, null equals absent, while repeating a field (even null then value) is doubled.
  let null_first: Paging<String> = from_str(r#"{"first":null,"last":10}"#).unwrap();
  let only_last: Paging<String> = from_str(r#"{"last":10}"#).unwrap();
  assert_eq!(
    (
      null_first.first(),
      null_first.after(),
      null_first.last(),
      null_first.before(),
    ),
    (
      only_last.first(),
      only_last.after(),
      only_last.last(),
      only_last.before(),
    )
  );
  assert_eq!(to_string(&null_first).unwrap(), r#"{"last":10}"#);
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let take = gate.read_page(&null_first).expect("null first is absent");
  assert!(take.is_last());
  assert_eq!(take.size(), Some(10));

  let dup_null_first = from_str::<Paging<String>>(r#"{"first":null,"first":1}"#)
    .unwrap_err()
    .to_string();
  assert!(
    dup_null_first.contains("first"),
    "paging duplicate null-then-value: {dup_null_first}"
  );

  // Non-human-readable round-trip for `Direction`, `Nulls`, and `Paging` (including `Option`
  // framing for `Paging` fields).
  for d in [Direction::Asc, Direction::Desc] {
    wire_round_trip(&d);
  }
  for n in [Nulls::First, Nulls::Last] {
    wire_round_trip(&n);
  }
  for page in [
    Paging::<String>::new(),
    Paging::new()
      .with_first(Some(20))
      .with_after(Some(String::from("tok1"))),
    Paging::new()
      .with_last(Some(5))
      .with_before(Some(String::from("tok2"))),
  ] {
    let encoded = page.serialize(WireSer).unwrap();
    let decoded = Paging::<String>::deserialize(encoded).unwrap();
    assert_eq!(
      (
        decoded.first(),
        decoded.after(),
        decoded.last(),
        decoded.before(),
      ),
      (page.first(), page.after(), page.last(), page.before())
    );
  }
}

#[test]
fn absent_null_and_value_stay_distinct_and_gate_refuses_null() {
  // Absent is omitted on serialize; null is written as null; value is written as value.
  let mixed: OrderedOrNull<i64> = from_str(r#"{"eq":null,"gt":3}"#).unwrap();
  assert!(mixed.is_null().is_absent());
  assert!(mixed.ne().is_absent());
  assert!(mixed.eq().is_null());
  assert_eq!(mixed.gt(), &Presence::Value(3));
  assert_eq!(to_string(&mixed).unwrap(), r#"{"eq":null,"gt":3}"#);

  // Serde accepts nulls; the gate refuses them.
  struct OneNo(Presence<Ordered<i64>>);

  impl FilterInput for OneNo {
    type Of = Issue;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
      r.member(Issue::NO, &self.0)
    }
  }

  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);

  let ok_input: Ordered<i64> = from_str(r#"{"eq":7,"lt":10}"#).unwrap();
  assert!(
    gate
      .check(gate.read(&OneNo(Presence::Value(ok_input))))
      .is_ok()
  );

  let null_input: Ordered<i64> = from_str(r#"{"eq":null}"#).unwrap();
  assert!(matches!(
    gate.check(gate.read(&OneNo(Presence::Value(null_input)))),
    Err(Rejection::Null(_))
  ));

  // Incomplete `Span` (absent end) and null end are both read by serde and refused by the gate.
  struct OneShift(Presence<StretchOrNull<i64>>);

  impl FilterInput for OneShift {
    type Of = Issue;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
      r.member(Issue::SHIFT, &self.0)
    }
  }

  for json in [
    r#"{"overlaps":{"start":1}}"#,
    r#"{"overlaps":{"start":1,"end":null}}"#,
    r#"{"overlaps":null}"#,
  ] {
    let shift: StretchOrNull<i64> = from_str(json).unwrap();
    assert!(
      matches!(
        gate.check(gate.read(&OneShift(Presence::Value(shift)))),
        Err(Rejection::Null(_))
      ),
      "{json}"
    );
  }
}

#[test]
fn unknown_and_duplicate_fields_name_the_field() {
  // Rust names that differ from wire names are refused as unknown fields naming them.
  let rust_names = [
    (
      "is_in",
      from_str::<Equal<i64>>(r#"{"is_in":[1]}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "is_null",
      from_str::<EqualOrNull<i64>>(r#"{"is_null":true}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "differs_from",
      from_str::<OrderedOrNull<i64>>(r#"{"differs_from":1}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "starts_with",
      from_str::<Textual<String>>(r#"{"starts_with":"a"}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "has_all",
      from_str::<Flags<u32>>(r#"{"has_all":1}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "within_set",
      from_str::<Items<i64, Equal<i64>>>(r#"{"within_set":[1]}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "is_empty",
      from_str::<Each<Equal<i64>>>(r#"{"is_empty":true}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "is_found",
      from_str::<To<Equal<i64>>>(r#"{"is_found":true}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "enclosed_by",
      from_str::<Stretch<i64>>(r#"{"enclosed_by":{"start":1,"end":2}}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "isNull",
      from_str::<Equal<i64>>(r#"{"isNull":true}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "extraPageField",
      from_str::<Paging<String>>(r#"{"extraPageField":1}"#)
        .unwrap_err()
        .to_string(),
    ),
  ];
  for (field, err) in rust_names {
    assert!(err.contains(field), "expected `{field}` in `{err}`");
  }

  // Duplicates name the wire field, whether value-value, null-value, or value-null.
  let duplicates = [
    (
      "eq",
      from_str::<Equal<i64>>(r#"{"eq":1,"eq":2}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "eq",
      from_str::<Equal<i64>>(r#"{"eq":null,"eq":2}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "in",
      from_str::<Equal<i64>>(r#"{"in":[1],"in":[2]}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "start",
      from_str::<Span<i64>>(r#"{"start":1,"start":2}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "first",
      from_str::<Paging<String>>(r#"{"first":1,"first":2}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "first",
      from_str::<Paging<String>>(r#"{"first":null,"first":2}"#)
        .unwrap_err()
        .to_string(),
    ),
    (
      "after",
      from_str::<Paging<String>>(r#"{"after":null,"after":null}"#)
        .unwrap_err()
        .to_string(),
    ),
  ];
  for (field, err) in duplicates {
    assert!(err.contains(field), "expected `{field}` in `{err}`");
  }
}

#[test]
fn no_error_prints_a_client_sent_value() {
  const SECRET_STR: &str = "s3cret_tok3n_9xQ";
  const SECRET_INT: &str = "9876543210987654321";
  const SECRET_I32_OVER: &str = "9876543210";
  const SECRET_FLOAT: &str = "31415.9265";

  let check_no_secret = |label: &str, err: serde_json::Error| {
    let msg = err.to_string();
    for secret in [SECRET_STR, SECRET_INT, SECRET_I32_OVER, SECRET_FLOAT] {
      assert!(!msg.contains(secret), "{label} leaked `{secret}`: {msg}");
    }
    assert!(
      !msg.contains("boolean `true`") && !msg.contains("boolean `false`"),
      "{label} leaked boolean value: {msg}"
    );
  };

  // Invalid `Direction` and `Nulls` values.
  check_no_secret(
    "Direction str",
    from_str::<Direction>(&format!(r#""{SECRET_STR}""#)).unwrap_err(),
  );
  check_no_secret(
    "Direction int",
    from_str::<Direction>(SECRET_INT).unwrap_err(),
  );
  check_no_secret("Direction bool", from_str::<Direction>("true").unwrap_err());
  check_no_secret(
    "Direction float",
    from_str::<Direction>(SECRET_FLOAT).unwrap_err(),
  );
  check_no_secret(
    "Direction map",
    from_str::<Direction>(r#"{"ASC":null}"#).unwrap_err(),
  );
  check_no_secret(
    "Nulls str",
    from_str::<Nulls>(&format!(r#""{SECRET_STR}""#)).unwrap_err(),
  );
  check_no_secret("Nulls int", from_str::<Nulls>(SECRET_INT).unwrap_err());
  check_no_secret("Nulls bool", from_str::<Nulls>("false").unwrap_err());

  // Wrong top-level type for input structs and `Paging`.
  check_no_secret(
    "Equal str",
    from_str::<Equal<i64>>(&format!(r#""{SECRET_STR}""#)).unwrap_err(),
  );
  check_no_secret("Equal int", from_str::<Equal<i64>>(SECRET_INT).unwrap_err());
  check_no_secret("Equal bool", from_str::<Equal<i64>>("true").unwrap_err());
  check_no_secret(
    "Equal float",
    from_str::<Equal<i64>>(SECRET_FLOAT).unwrap_err(),
  );
  check_no_secret(
    "Paging str",
    from_str::<Paging<String>>(&format!(r#""{SECRET_STR}""#)).unwrap_err(),
  );
  check_no_secret(
    "Paging int",
    from_str::<Paging<String>>(SECRET_INT).unwrap_err(),
  );

  let check_leaf = |label: &str, field: &str, err: serde_json::Error| {
    let msg = err.to_string();
    let want = format!("the value of `{field}` cannot be read");
    assert!(msg.contains(&want), "{label} expected `{want}` in `{msg}`");
    check_no_secret(label, err);
  };

  // Wrong value types inside fields name the field and hide the value.
  check_leaf(
    "Equal.eq str",
    "eq",
    from_str::<Equal<i64>>(&format!(r#"{{"eq":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal.eq big int",
    "eq",
    from_str::<Equal<i64>>(&format!(r#"{{"eq":{SECRET_INT}}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal.eq bool",
    "eq",
    from_str::<Equal<i64>>(r#"{"eq":true}"#).unwrap_err(),
  );
  check_leaf(
    "Equal.eq float",
    "eq",
    from_str::<Equal<i64>>(&format!(r#"{{"eq":{SECRET_FLOAT}}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal.in elem",
    "in",
    from_str::<Equal<i64>>(&format!(r#"{{"in":[1,"{SECRET_STR}"]}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal<String>.eq int",
    "eq",
    from_str::<Equal<String>>(&format!(r#"{{"eq":{SECRET_INT}}}"#)).unwrap_err(),
  );
  check_leaf(
    "EqualOrNull.isNull str",
    "isNull",
    from_str::<EqualOrNull<i64>>(&format!(r#"{{"isNull":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Textual.startsWith int",
    "startsWith",
    from_str::<Textual<String>>(&format!(r#"{{"startsWith":{SECRET_INT}}}"#)).unwrap_err(),
  );
  check_leaf(
    "Textual.asciiCi str",
    "asciiCi",
    from_str::<Textual<String>>(&format!(r#"{{"asciiCi":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Matching.matches int",
    "matches",
    from_str::<Matching<String>>(&format!(r#"{{"matches":{SECRET_INT}}}"#)).unwrap_err(),
  );
  check_no_secret(
    "Stretch.overlaps str",
    from_str::<Stretch<i64>>(&format!(r#"{{"overlaps":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Span.start str",
    "start",
    from_str::<Stretch<i64>>(&format!(r#"{{"overlaps":{{"start":"{SECRET_STR}"}}}}"#)).unwrap_err(),
  );
  check_no_secret(
    "Each.count str",
    from_str::<Each<Equal<i64>>>(&format!(r#"{{"count":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Each.count.lt str",
    "lt",
    from_str::<Each<Equal<i64>>>(&format!(r#"{{"count":{{"lt":"{SECRET_STR}"}}}}"#)).unwrap_err(),
  );
  check_no_secret(
    "Each.any str",
    from_str::<Each<Equal<i64>>>(&format!(r#"{{"any":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Each.isEmpty str",
    "isEmpty",
    from_str::<Each<Equal<i64>>>(&format!(r#"{{"isEmpty":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_no_secret(
    "To.is str",
    from_str::<To<Equal<i64>>>(&format!(r#"{{"is":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "To.isFound str",
    "isFound",
    from_str::<To<Equal<i64>>>(&format!(r#"{{"isFound":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal<Direction>.eq str",
    "eq",
    from_str::<Equal<Direction>>(&format!(r#"{{"eq":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Paging.first str",
    "first",
    from_str::<Paging<String>>(&format!(r#"{{"first":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Paging.first overflow",
    "first",
    from_str::<Paging<String>>(&format!(r#"{{"first":{SECRET_I32_OVER}}}"#)).unwrap_err(),
  );
  check_leaf(
    "Paging.after int",
    "after",
    from_str::<Paging<String>>(&format!(r#"{{"after":{SECRET_INT}}}"#)).unwrap_err(),
  );
  check_leaf(
    "Paging.last str",
    "last",
    from_str::<Paging<String>>(&format!(r#"{{"last":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Paging.before int",
    "before",
    from_str::<Paging<String>>(&format!(r#"{{"before":{SECRET_INT}}}"#)).unwrap_err(),
  );

  // Unknown and duplicate fields do not echo the associated value either.
  let unknown = from_str::<Equal<i64>>(&format!(r#"{{"bogus":"{SECRET_STR}"}}"#)).unwrap_err();
  assert!(unknown.to_string().contains("bogus"));
  check_no_secret("unknown with secret value", unknown);

  let dup = from_str::<Equal<i64>>(&format!(r#"{{"eq":1,"eq":"{SECRET_STR}"}}"#)).unwrap_err();
  assert!(dup.to_string().contains("eq"));
  check_no_secret("duplicate with secret value", dup);

  // Narrow integer overflow, char, and 128-bit integers also name the field and hide the value.
  check_leaf(
    "Equal<u8> range",
    "eq",
    from_str::<Equal<u8>>(r#"{"eq":9876543210}"#).unwrap_err(),
  );
  check_leaf(
    "Equal<char> str",
    "eq",
    from_str::<Equal<char>>(&format!(r#"{{"eq":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal<u128> str",
    "eq",
    from_str::<Equal<u128>>(&format!(r#"{{"eq":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal<i128> str",
    "eq",
    from_str::<Equal<i128>>(&format!(r#"{{"eq":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal<u64> neg",
    "eq",
    from_str::<Equal<u64>>(&format!(r#"{{"eq":-{SECRET_I32_OVER}}}"#)).unwrap_err(),
  );
  check_leaf(
    "Paging.first neg overflow",
    "first",
    from_str::<Paging<String>>(&format!(r#"{{"first":-{SECRET_I32_OVER}}}"#)).unwrap_err(),
  );
  check_leaf(
    "Items.hasAll elem",
    "hasAll",
    from_str::<Items<i64, Equal<i64>>>(&format!(r#"{{"hasAll":[1,"{SECRET_STR}"]}}"#)).unwrap_err(),
  );
  check_leaf(
    "Flags.hasNone str",
    "hasNone",
    from_str::<Flags<u32>>(&format!(r#"{{"hasNone":"{SECRET_STR}"}}"#)).unwrap_err(),
  );

  // A value whose own `Deserialize` puts client text into `de::Error::custom` is still hidden.
  struct EchoesCustom;

  impl<'de> Deserialize<'de> for EchoesCustom {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      struct V;

      impl Visitor<'_> for V {
        type Value = EchoesCustom;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("id")
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<EchoesCustom, E> {
          Err(de::Error::custom(format!("bad id {v}")))
        }
      }

      deserializer.deserialize_str(V)
    }
  }

  check_leaf(
    "Equal<EchoesCustom>.eq",
    "eq",
    from_str::<Equal<EchoesCustom>>(&format!(r#"{{"eq":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Paging<EchoesCustom>.after",
    "after",
    from_str::<Paging<EchoesCustom>>(&format!(r#"{{"after":"{SECRET_STR}"}}"#)).unwrap_err(),
  );

  enum WireEnum {
    Open,
  }

  impl<'de> Deserialize<'de> for WireEnum {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      struct Key;

      impl<'de> Deserialize<'de> for Key {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
          struct KeyVisitor;

          impl Visitor<'_> for KeyVisitor {
            type Value = Key;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
              f.write_str("variant")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Key, E> {
              match v {
                "Open" => Ok(Key),
                other => Err(de::Error::unknown_variant(other, &["Open"])),
              }
            }
          }

          deserializer.deserialize_identifier(KeyVisitor)
        }
      }

      struct EnumVisitor;

      impl<'de> Visitor<'de> for EnumVisitor {
        type Value = WireEnum;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("enum WireEnum")
        }

        fn visit_enum<A: EnumAccess<'de>>(self, data: A) -> Result<WireEnum, A::Error> {
          let (Key, variant) = data.variant()?;
          variant.unit_variant()?;
          Ok(WireEnum::Open)
        }
      }

      deserializer.deserialize_enum("WireEnum", &["Open"], EnumVisitor)
    }
  }

  check_leaf(
    "Equal<WireEnum> unknown variant",
    "eq",
    from_str::<Equal<WireEnum>>(&format!(r#"{{"eq":"{SECRET_STR}"}}"#)).unwrap_err(),
  );
  check_leaf(
    "Equal<WireEnum> wrong type int",
    "eq",
    from_str::<Equal<WireEnum>>(&format!(r#"{{"eq":{SECRET_INT}}}"#)).unwrap_err(),
  );

  // Owned-string paths (such as `serde_json::from_value`) also redact values.
  check_no_secret(
    "from_value Equal str",
    serde_json::from_value::<Equal<i64>>(Value::String(String::from(SECRET_STR))).unwrap_err(),
  );
  check_no_secret(
    "from_value Direction str",
    serde_json::from_value::<Direction>(Value::String(String::from(SECRET_STR))).unwrap_err(),
  );
  check_leaf(
    "from_value Equal.eq str",
    "eq",
    serde_json::from_value::<Equal<i64>>(serde_json::json!({ "eq": SECRET_STR })).unwrap_err(),
  );
}

/// A human-readable reader that stores only text and parses integers on `deserialize_i32` while
/// `deserialize_any` hands over raw text: leaf values must receive typed `deserialize_*` calls.
#[test]
fn typed_text_reader_reads_ordered_i32() {
  #[derive(Debug)]
  struct TextErr(String);

  impl fmt::Display for TextErr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
      f.write_str(&self.0)
    }
  }

  impl core::error::Error for TextErr {}

  impl de::Error for TextErr {
    fn custom<T: fmt::Display>(msg: T) -> Self {
      Self(msg.to_string())
    }
  }

  struct TextVal<'a>(&'a str);

  impl<'de> Deserializer<'de> for TextVal<'de> {
    type Error = TextErr;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
      visitor.visit_borrowed_str(self.0)
    }

    fn deserialize_i32<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
      visitor.visit_i32(self.0.parse::<i32>().map_err(de::Error::custom)?)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
      if self.0 == "null" {
        visitor.visit_none()
      } else {
        visitor.visit_some(self)
      }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
      self,
      _: &'static str,
      visitor: V,
    ) -> Result<V::Value, Self::Error> {
      visitor.visit_newtype_struct(self)
    }

    serde_1::forward_to_deserialize_any! {
      bool i8 i16 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
      unit unit_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
  }

  struct TextMap<'a>(&'a [(&'a str, &'a str)]);

  impl<'de> Deserializer<'de> for TextMap<'de> {
    type Error = TextErr;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
      struct Pairs<'a>(&'a [(&'a str, &'a str)], Option<&'a str>);

      impl<'de> MapAccess<'de> for Pairs<'de> {
        type Error = TextErr;

        fn next_key_seed<K: DeserializeSeed<'de>>(
          &mut self,
          seed: K,
        ) -> Result<Option<K::Value>, Self::Error> {
          let Some((&(k, v), rest)) = self.0.split_first() else {
            return Ok(None);
          };
          self.0 = rest;
          self.1 = Some(v);
          seed.deserialize(TextVal(k)).map(Some)
        }

        fn next_value_seed<V: DeserializeSeed<'de>>(
          &mut self,
          seed: V,
        ) -> Result<V::Value, Self::Error> {
          seed.deserialize(TextVal(self.1.take().unwrap()))
        }
      }

      visitor.visit_map(Pairs(self.0, None))
    }

    serde_1::forward_to_deserialize_any! {
      bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf
      option unit unit_struct newtype_struct seq tuple tuple_struct map struct enum identifier ignored_any
    }
  }

  let got = Ordered::<i32>::deserialize(TextMap(&[("eq", "5"), ("lt", "10"), ("gt", "null")]))
    .expect("typed i32 reader succeeds");
  assert_eq!(got.eq(), &Presence::Value(5));
  assert_eq!(got.lt(), &Presence::Value(10));
  assert!(got.gt().is_null());
  assert!(got.ne().is_absent());

  let err = Ordered::<i32>::deserialize(TextMap(&[("eq", "not_a_number")])).unwrap_err();
  assert_eq!(err.to_string(), "the value of `eq` cannot be read");

  let page = Paging::<String>::deserialize(TextMap(&[("first", "20")])).expect("paging reads i32");
  assert_eq!(page.first(), Some(20));
}

#[test]
fn wide_numbers_floats_escaped_and_borrowed_text_round_trip() {
  round_trip(&Equal::default().with_eq(u128::MAX).with_ne(0u128));
  round_trip(&Equal::default().with_eq(i128::MIN).with_ne(i128::MAX));
  round_trip(&Equal::default().with_eq(1.5f64).with_ne(-0.25f64));
  let inf = to_string(&Equal::default().with_eq(f64::INFINITY)).unwrap();
  assert_eq!(inf, r#"{"eq":null}"#);
  assert!(from_str::<Equal<f64>>(&inf).unwrap().eq().is_null());
  round_trip(
    &Textual::default()
      .with_eq(String::from("a\nb\t\"c\""))
      .with_contains(txt("a\nb")),
  );
  let borrowed: Equal<&str> = from_str(r#"{"eq":"borrowed"}"#).unwrap();
  assert_eq!(borrowed.eq(), &Presence::Value("borrowed"));
}

/// Recursive filter structs containing `Each` and `To` compile and round-trip without unbounded
/// deserializer nesting.
#[test]
fn recursive_filter_through_each_and_to_round_trips() {
  #[derive(Default, Debug, PartialEq)]
  struct NodeFilter {
    no: Presence<Ordered<i64>>,
    children: Presence<Box<Each<NodeFilter>>>,
    parent: Presence<Box<To<NodeFilter>>>,
  }

  impl Serialize for NodeFilter {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
      let len = usize::from(!self.no.is_absent())
        + usize::from(!self.children.is_absent())
        + usize::from(!self.parent.is_absent());
      let mut state = serializer.serialize_struct("NodeFilter", len)?;
      if !self.no.is_absent() {
        state.serialize_field("no", &self.no)?;
      }
      if !self.children.is_absent() {
        state.serialize_field("children", &self.children)?;
      }
      if !self.parent.is_absent() {
        state.serialize_field("parent", &self.parent)?;
      }
      state.end()
    }
  }

  impl<'de> Deserialize<'de> for NodeFilter {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
      const FIELDS: &[&str] = &["no", "children", "parent"];

      struct V;

      impl<'de> Visitor<'de> for V {
        type Value = NodeFilter;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
          f.write_str("struct NodeFilter")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
          let mut out = NodeFilter::default();
          while let Some(FieldKey(idx)) = map.next_key_seed(FieldKeySeed(FIELDS))? {
            match idx {
              0 => out.no = map.next_value()?,
              1 => out.children = map.next_value()?,
              2 => out.parent = map.next_value()?,
              _ => unreachable!(),
            }
          }
          Ok(out)
        }
      }

      deserializer.deserialize_struct("NodeFilter", FIELDS, V)
    }
  }

  let leaf = NodeFilter {
    no: Presence::Value(Ordered::default().with_eq(7)),
    ..NodeFilter::default()
  };
  let root = NodeFilter {
    children: Presence::Value(Box::new(Each::default().with_any(NodeFilter {
      parent: Presence::Value(Box::new(To::default().with_is(leaf))),
      ..NodeFilter::default()
    }))),
    ..NodeFilter::default()
  };
  round_trip(&root);
}

/// Non-human-readable tagged format that distinguishes `Some` from bare values and, like CBOR
/// readers on `deserialize_struct` and `deserialize_str`, prints rejected values on wrong kinds.
#[derive(Debug, Clone)]
enum Wire {
  Bool(bool),
  I32(i32),
  I64(i64),
  U32(u32),
  Str(String),
  Bytes(Vec<u8>),
  None,
  Some(Box<Wire>),
  Seq(Vec<Wire>),
  Map(Vec<(Wire, Wire)>),
}

#[derive(Debug)]
struct WireErr(String);

impl fmt::Display for WireErr {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.0)
  }
}

impl core::error::Error for WireErr {}

impl ser::Error for WireErr {
  fn custom<T: fmt::Display>(msg: T) -> Self {
    Self(msg.to_string())
  }
}

impl de::Error for WireErr {
  fn custom<T: fmt::Display>(msg: T) -> Self {
    Self(msg.to_string())
  }
}

struct WireSer;

struct WireSeqSer(Vec<Wire>);

struct WireMapSer {
  entries: Vec<(Wire, Wire)>,
  key: Option<Wire>,
}

impl SerializeSeq for WireSeqSer {
  type Ok = Wire;
  type Error = WireErr;

  fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
    self.0.push(value.serialize(WireSer)?);
    Ok(())
  }

  fn end(self) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::Seq(self.0))
  }
}

impl SerializeMap for WireMapSer {
  type Ok = Wire;
  type Error = WireErr;

  fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Self::Error> {
    self.key = Some(key.serialize(WireSer)?);
    Ok(())
  }

  fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
    let key = self.key.take().expect("map key before value");
    self.entries.push((key, value.serialize(WireSer)?));
    Ok(())
  }

  fn end(self) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::Map(self.entries))
  }
}

impl SerializeStruct for WireMapSer {
  type Ok = Wire;
  type Error = WireErr;

  fn serialize_field<T: ?Sized + Serialize>(
    &mut self,
    key: &'static str,
    value: &T,
  ) -> Result<(), Self::Error> {
    self
      .entries
      .push((Wire::Str(String::from(key)), value.serialize(WireSer)?));
    Ok(())
  }

  fn end(self) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::Map(self.entries))
  }
}

impl Serializer for WireSer {
  type Ok = Wire;
  type Error = WireErr;
  type SerializeSeq = WireSeqSer;
  type SerializeTuple = ser::Impossible<Wire, WireErr>;
  type SerializeTupleStruct = ser::Impossible<Wire, WireErr>;
  type SerializeTupleVariant = ser::Impossible<Wire, WireErr>;
  type SerializeMap = WireMapSer;
  type SerializeStruct = WireMapSer;
  type SerializeStructVariant = ser::Impossible<Wire, WireErr>;

  fn is_human_readable(&self) -> bool {
    false
  }

  fn serialize_bool(self, v: bool) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::Bool(v))
  }

  fn serialize_i8(self, _: i8) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_i16(self, _: i16) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_i32(self, v: i32) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::I32(v))
  }

  fn serialize_i64(self, v: i64) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::I64(v))
  }

  fn serialize_u8(self, _: u8) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_u16(self, _: u16) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_u32(self, v: u32) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::U32(v))
  }

  fn serialize_u64(self, _: u64) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_f32(self, _: f32) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_f64(self, _: f64) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_char(self, _: char) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_str(self, v: &str) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::Str(String::from(v)))
  }

  fn serialize_bytes(self, v: &[u8]) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::Bytes(v.to_vec()))
  }

  fn serialize_none(self) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::None)
  }

  fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<Self::Ok, Self::Error> {
    Ok(Wire::Some(Box::new(value.serialize(self)?)))
  }

  fn serialize_unit(self) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_unit_struct(self, _: &'static str) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_unit_variant(
    self,
    _: &'static str,
    _: u32,
    _: &'static str,
  ) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_newtype_struct<T: ?Sized + Serialize>(
    self,
    _: &'static str,
    value: &T,
  ) -> Result<Self::Ok, Self::Error> {
    value.serialize(self)
  }

  fn serialize_newtype_variant<T: ?Sized + Serialize>(
    self,
    _: &'static str,
    _: u32,
    _: &'static str,
    _: &T,
  ) -> Result<Self::Ok, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
    Ok(WireSeqSer(Vec::with_capacity(len.unwrap_or(0))))
  }

  fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_tuple_struct(
    self,
    _: &'static str,
    _: usize,
  ) -> Result<Self::SerializeTupleStruct, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_tuple_variant(
    self,
    _: &'static str,
    _: u32,
    _: &'static str,
    _: usize,
  ) -> Result<Self::SerializeTupleVariant, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }

  fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
    Ok(WireMapSer {
      entries: Vec::with_capacity(len.unwrap_or(0)),
      key: None,
    })
  }

  fn serialize_struct(
    self,
    _: &'static str,
    len: usize,
  ) -> Result<Self::SerializeStruct, Self::Error> {
    Ok(WireMapSer {
      entries: Vec::with_capacity(len),
      key: None,
    })
  }

  fn serialize_struct_variant(
    self,
    _: &'static str,
    _: u32,
    _: &'static str,
    _: usize,
  ) -> Result<Self::SerializeStructVariant, Self::Error> {
    Err(WireErr(String::from("unsupported")))
  }
}

struct WireSeqAccess(std::vec::IntoIter<Wire>);

impl<'de> SeqAccess<'de> for WireSeqAccess {
  type Error = WireErr;

  fn next_element_seed<T: DeserializeSeed<'de>>(
    &mut self,
    seed: T,
  ) -> Result<Option<T::Value>, Self::Error> {
    self.0.next().map(|v| seed.deserialize(v)).transpose()
  }
}

struct WireMapAccess {
  entries: std::vec::IntoIter<(Wire, Wire)>,
  value: Option<Wire>,
}

impl<'de> MapAccess<'de> for WireMapAccess {
  type Error = WireErr;

  fn next_key_seed<K: DeserializeSeed<'de>>(
    &mut self,
    seed: K,
  ) -> Result<Option<K::Value>, Self::Error> {
    let Some((k, v)) = self.entries.next() else {
      return Ok(None);
    };
    self.value = Some(v);
    seed.deserialize(k).map(Some)
  }

  fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Self::Error> {
    seed.deserialize(self.value.take().expect("map value after key"))
  }
}

impl<'de> Deserializer<'de> for Wire {
  type Error = WireErr;

  fn is_human_readable(&self) -> bool {
    false
  }

  fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
    match self {
      Self::Bool(v) => visitor.visit_bool(v),
      Self::I32(v) => visitor.visit_i32(v),
      Self::I64(v) => visitor.visit_i64(v),
      Self::U32(v) => visitor.visit_u32(v),
      Self::Str(v) => visitor.visit_string(v),
      Self::Bytes(v) => visitor.visit_byte_buf(v),
      Self::None => visitor.visit_none(),
      Self::Some(v) => visitor.visit_some(*v),
      Self::Seq(items) => visitor.visit_seq(WireSeqAccess(items.into_iter())),
      Self::Map(entries) => visitor.visit_map(WireMapAccess {
        entries: entries.into_iter(),
        value: None,
      }),
    }
  }

  fn deserialize_struct<V: Visitor<'de>>(
    self,
    _: &'static str,
    _: &'static [&'static str],
    visitor: V,
  ) -> Result<V::Value, Self::Error> {
    match self {
      Self::Map(entries) => visitor.visit_map(WireMapAccess {
        entries: entries.into_iter(),
        value: None,
      }),
      other => Err(WireErr(format!("expected struct, got {other:?}"))),
    }
  }

  fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
    match self {
      Self::Str(v) => visitor.visit_string(v),
      other => Err(WireErr(format!("expected str, got {other:?}"))),
    }
  }

  fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
    match self {
      Self::None => visitor.visit_none(),
      Self::Some(v) => visitor.visit_some(*v),
      other => Err(WireErr(format!("expected option, got {other:?}"))),
    }
  }

  fn deserialize_newtype_struct<V: Visitor<'de>>(
    self,
    _: &'static str,
    visitor: V,
  ) -> Result<V::Value, Self::Error> {
    visitor.visit_newtype_struct(self)
  }

  serde_1::forward_to_deserialize_any! {
    bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char string bytes byte_buf
    unit unit_struct seq tuple tuple_struct map enum identifier ignored_any
  }
}

#[track_caller]
fn wire_round_trip<T>(value: &T)
where
  T: Serialize + for<'de> Deserialize<'de> + PartialEq + Debug,
{
  let encoded = value.serialize(WireSer).unwrap();
  let back = T::deserialize(encoded).unwrap();
  assert_eq!(&back, value);
}

#[test]
fn non_human_readable_wrong_kinds_do_not_print_values() {
  // `{"overlaps": 42}` in a non-human-readable format whose `deserialize_struct` prints rejected
  // values must still go through our visitor and hide `42`.
  let overlaps_42 = Wire::Map(vec![(
    Wire::Str(String::from("overlaps")),
    Wire::Some(Box::new(Wire::I64(42))),
  )]);
  let err = Stretch::<i64>::deserialize(overlaps_42)
    .unwrap_err()
    .to_string();
  assert!(!err.contains("42"), "Stretch.overlaps leaked 42: {err}");

  // Same for top-level input, `Direction`, `Nulls`, and `Paging`.
  let dir_err = Direction::deserialize(Wire::I64(42))
    .unwrap_err()
    .to_string();
  assert!(!dir_err.contains("42"), "Direction leaked 42: {dir_err}");

  let nulls_err = Nulls::deserialize(Wire::I64(42)).unwrap_err().to_string();
  assert!(!nulls_err.contains("42"), "Nulls leaked 42: {nulls_err}");

  let paging_err = Paging::<String>::deserialize(Wire::I64(42))
    .unwrap_err()
    .to_string();
  assert!(!paging_err.contains("42"), "Paging leaked 42: {paging_err}");

  let eq_err = Equal::<i64>::deserialize(Wire::I64(42))
    .unwrap_err()
    .to_string();
  assert!(!eq_err.contains("42"), "Equal leaked 42: {eq_err}");

  // Non-human-readable `Paging`: null equals absent, and repeated field is refused as doubled.
  let wire_null_first = Wire::Map(vec![
    (Wire::Str(String::from("first")), Wire::None),
    (
      Wire::Str(String::from("last")),
      Wire::Some(Box::new(Wire::I32(10))),
    ),
  ]);
  let page = Paging::<String>::deserialize(wire_null_first).unwrap();
  assert_eq!(
    (page.first(), page.after(), page.last(), page.before()),
    (None, None, Some(10), None)
  );

  let wire_dup = Wire::Map(vec![
    (Wire::Str(String::from("first")), Wire::None),
    (
      Wire::Str(String::from("first")),
      Wire::Some(Box::new(Wire::I32(1))),
    ),
  ]);
  let dup_err = Paging::<String>::deserialize(wire_dup)
    .unwrap_err()
    .to_string();
  assert!(dup_err.contains("first"), "wire paging dup: {dup_err}");
}

#[test]
fn cbor_and_msgpack_read_keys_and_hide_wrong_key_values() {
  // CBOR indefinite-length text key split across segments: `{"eq": 1}`.
  let segmented_eq: &[u8] = &[0xa1, 0x7f, 0x61, 0x65, 0x61, 0x71, 0xff, 0x01];
  let eq: Equal<i64> = ciborium::from_reader(segmented_eq).expect("segmented CBOR key");
  assert_eq!(eq.eq(), &Presence::Value(1));

  // CBOR numeric key `{1234: 1}` must not print `1234`.
  let numeric_key: &[u8] = &[0xa1, 0x19, 0x04, 0xd2, 0x01];
  let eq_num_err = ciborium::from_reader::<Equal<i64>, _>(numeric_key)
    .unwrap_err()
    .to_string();
  assert!(
    !eq_num_err.contains("1234"),
    "CBOR numeric key leaked 1234 on Equal: {eq_num_err}"
  );
  let paging_num_err = ciborium::from_reader::<Paging<String>, _>(numeric_key)
    .unwrap_err()
    .to_string();
  assert!(
    !paging_num_err.contains("1234"),
    "CBOR numeric key leaked 1234 on Paging: {paging_num_err}"
  );

  // Legal `{"first": 1}` with a 4-byte scratch buffer (shorter than `"first"`).
  let mut first_cbor = Vec::new();
  ciborium::into_writer(
    &Paging::<String>::new().with_first(Some(1)),
    &mut first_cbor,
  )
  .unwrap();
  let mut scratch = [0u8; 4];
  let page: Paging<String> = ciborium::from_reader_with_buffer(first_cbor.as_slice(), &mut scratch)
    .expect("4-byte scratch reads five-byte key");
  assert_eq!(
    (page.first(), page.after(), page.last(), page.before()),
    (Some(1), None, None, None)
  );

  // CBOR wrong value kinds (`{"overlaps": 42}` and `Direction` `42`) hide `42`.
  let overlaps_42: &[u8] = &[
    0xa1, 0x68, b'o', b'v', b'e', b'r', b'l', b'a', b'p', b's', 0x18, 42,
  ];
  let overlaps_err = ciborium::from_reader::<Stretch<i64>, _>(overlaps_42)
    .unwrap_err()
    .to_string();
  assert!(
    !overlaps_err.contains("42"),
    "CBOR Stretch.overlaps leaked 42: {overlaps_err}"
  );
  let dir_42: &[u8] = &[0x18, 42];
  let dir_err = ciborium::from_reader::<Direction, _>(dir_42)
    .unwrap_err()
    .to_string();
  assert!(
    !dir_err.contains("42"),
    "CBOR Direction leaked 42: {dir_err}"
  );

  // CBOR unknown and duplicate field names still fail by name.
  let cbor_unknown: &[u8] = &[0xa1, 0x65, b'b', b'o', b'g', b'u', b's', 0x01];
  let err = ciborium::from_reader::<Equal<i64>, _>(cbor_unknown)
    .unwrap_err()
    .to_string();
  assert!(err.contains("bogus"), "CBOR unknown field: {err}");

  let cbor_dup: &[u8] = &[0xa2, 0x62, b'e', b'q', 0x01, 0x62, b'e', b'q', 0x02];
  let err = ciborium::from_reader::<Equal<i64>, _>(cbor_dup)
    .unwrap_err()
    .to_string();
  assert!(err.contains("eq"), "CBOR duplicate field: {err}");

  // Named MessagePack round-trips inputs, `Direction`, `Nulls`, and `Paging`, and names unknown
  // and duplicate fields.
  let stretch = Stretch::default().with_overlaps(Span::new(1i64, 5i64));
  let mp_stretch = rmp_serde::to_vec_named(&stretch).unwrap();
  assert_eq!(
    rmp_serde::from_slice::<Stretch<i64>>(&mp_stretch).unwrap(),
    stretch
  );

  let mp_dir = rmp_serde::to_vec_named(&Direction::Desc).unwrap();
  assert_eq!(
    rmp_serde::from_slice::<Direction>(&mp_dir).unwrap(),
    Direction::Desc
  );

  let mp_nulls = rmp_serde::to_vec_named(&Nulls::First).unwrap();
  assert_eq!(
    rmp_serde::from_slice::<Nulls>(&mp_nulls).unwrap(),
    Nulls::First
  );

  let paging = Paging::new()
    .with_first(Some(10))
    .with_after(Some(String::from("tok")));
  let mp_paging = rmp_serde::to_vec_named(&paging).unwrap();
  let mp_back: Paging<String> = rmp_serde::from_slice(&mp_paging).unwrap();
  assert_eq!(
    (
      mp_back.first(),
      mp_back.after(),
      mp_back.last(),
      mp_back.before(),
    ),
    (
      paging.first(),
      paging.after(),
      paging.last(),
      paging.before(),
    )
  );

  let mp_unknown: &[u8] = &[0x81, 0xa5, b'b', b'o', b'g', b'u', b's', 0x01];
  let err = rmp_serde::from_slice::<Equal<i64>>(mp_unknown)
    .unwrap_err()
    .to_string();
  assert!(err.contains("bogus"), "MessagePack unknown field: {err}");

  let mp_dup: &[u8] = &[0x82, 0xa2, b'e', b'q', 0x01, 0xa2, b'e', b'q', 0x02];
  let err = rmp_serde::from_slice::<Equal<i64>>(mp_dup)
    .unwrap_err()
    .to_string();
  assert!(err.contains("eq"), "MessagePack duplicate field: {err}");
}
