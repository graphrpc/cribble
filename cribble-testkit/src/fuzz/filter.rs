//! Fuzz harness for JSON filter decoding, `Gate::read`, `Gate::check`, memory limits, and
//! matching against an independent second evaluator that does not go through `cribble`.
use super::Cursor;
use crate::memory::{Heap, Metered};
use cribble::{
  Borrows, FilterInput, Gate, Limit, Limits, Rejection, Scalar, Settings, Unstorable,
  input::{
    Each, EachOrNull, Equal, EqualOrNull, Flags, FlagsOrNull, Items, ItemsOrNull, Matching,
    MatchingOrNull, Ordered, OrderedOrNull, Presence, Stretch, StretchOrNull, Textual,
    TextualOrNull, To,
  },
  kind, ops,
  read::Reader,
};
use serde_1::{
  Deserialize, Deserializer,
  de::{self, MapAccess, Visitor},
};
use serde_json::{Map, Value};
use std::{alloc::Allocator, fmt};

// ---- schema covering all 18 shipped inputs

#[derive(Clone, Copy, Debug, PartialEq, Eq, cribble::Scalar)]
#[cribble(name = "state", store = name)]
enum State {
  Open,
  Closed,
  Pending,
}

impl State {
  fn from_wire(s: &str) -> Option<Self> {
    if s.eq_ignore_ascii_case("open") {
      Some(Self::Open)
    } else if s.eq_ignore_ascii_case("closed") {
      Some(Self::Closed)
    } else if s.eq_ignore_ascii_case("pending") {
      Some(Self::Pending)
    } else {
      None
    }
  }
}

impl<'de> Deserialize<'de> for State {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    struct StateVisitor;

    impl Visitor<'_> for StateVisitor {
      type Value = State;

      fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("state name")
      }

      fn visit_str<E: de::Error>(self, v: &str) -> Result<State, E> {
        State::from_wire(v).ok_or_else(|| de::Error::invalid_value(de::Unexpected::Str(v), &self))
      }
    }

    deserializer.deserialize_str(StateVisitor)
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, cribble::Scalar)]
#[cribble(flags(READ = 1, WRITE = 2, EXEC = 4, ADMIN = 8))]
struct Perms(u8);

const VALID_PERM_BITS: u8 = 0b1111;

impl<'de> Deserialize<'de> for Perms {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    u8::deserialize(deserializer).map(Perms)
  }
}

/// Text scalar supporting regular expressions (`Matching` / `MatchingOrNull`).
struct MatchText;

impl Scalar for MatchText {
  type Value = String;
  type Kind = kind::Text;
  type Ops = ops::Ops<true, true, true, false, true>;

  fn lower(v: &String) -> &str {
    v
  }
}

impl Borrows<String> for MatchText {
  fn lower_borrowed(v: &String) -> &str {
    v
  }

  fn storable_borrowed(_: &String) -> Result<(), Unstorable> {
    Ok(())
  }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, cribble::Composite)]
#[cribble(range(start, end))]
struct Window {
  start: i64,
  end: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, cribble::Composite)]
struct Part {
  weight: i64,
  tag: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, cribble::Entity)]
#[cribble(unguarded)]
struct Owner {
  #[cribble(key)]
  id: i64,
  name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, cribble::Entity)]
#[cribble(unguarded)]
struct Record {
  #[cribble(key)]
  no: i64,
  score: Option<i64>,
  state: State,
  opt_state: Option<State>,
  name: String,
  title: Option<String>,
  #[cribble(as = MatchText)]
  code: String,
  #[cribble(nullable(as = MatchText))]
  opt_code: Option<String>,
  perms: Perms,
  opt_perms: Option<Perms>,
  window: Window,
  opt_window: Option<Window>,
  tags: Vec<String>,
  opt_tags: Option<Vec<String>>,
  parts: Vec<Part>,
  opt_parts: Option<Vec<Part>>,
  #[cribble(ref(owner = Owner))]
  owner_id: i64,
}

// ---- filter structs (using all 18 shipped inputs)

macro_rules! filter_de {
  ($ty:ident { $($field:ident $wire:literal,)+ }) => {
    impl<'de> Deserialize<'de> for $ty {
      fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const FIELDS: &[&str] = &[$($wire),+];

        struct Key(&'static str);

        impl<'de> Deserialize<'de> for Key {
          fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct KeyVisitor;

            impl Visitor<'_> for KeyVisitor {
              type Value = Key;

              fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("filter field")
              }

              fn visit_str<E: de::Error>(self, v: &str) -> Result<Key, E> {
                FIELDS
                  .iter()
                  .copied()
                  .find(|&f| f == v)
                  .map(Key)
                  .ok_or_else(|| de::Error::unknown_field(v, FIELDS))
              }
            }

            deserializer.deserialize_identifier(KeyVisitor)
          }
        }

        struct StructVisitor;

        impl<'de> Visitor<'de> for StructVisitor {
          type Value = $ty;

          fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(concat!("struct ", stringify!($ty)))
          }

          fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<$ty, A::Error> {
            let mut out = $ty::default();
            while let Some(Key(name)) = map.next_key()? {
              match name {
                $(
                  $wire => {
                    if !out.$field.is_absent() {
                      return Err(de::Error::duplicate_field($wire));
                    }
                    out.$field = map.next_value()?;
                  }
                )+
                _ => unreachable!(),
              }
            }
            Ok(out)
          }
        }

        deserializer.deserialize_struct(stringify!($ty), FIELDS, StructVisitor)
      }
    }
  };
}

#[derive(Default)]
struct PartFilter {
  and: Presence<Vec<Presence<PartFilter>>>,
  or: Presence<Vec<Presence<PartFilter>>>,
  not: Presence<Box<Presence<PartFilter>>>,
  weight: Presence<Ordered<i64>>,
  tag: Presence<TextualOrNull<String>>,
}

filter_de!(PartFilter {
  and "and",
  or "or",
  not "not",
  weight "weight",
  tag "tag",
});

impl FilterInput for PartFilter {
  type Of = Part;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Part, A>) {
    r.and(&self.and);
    r.or(&self.or);
    r.not(&self.not);
    r.member(Part::WEIGHT, &self.weight);
    r.member(Part::TAG, &self.tag);
  }
}

#[derive(Default)]
struct OwnerFilter {
  name: Presence<Textual<String>>,
}

filter_de!(OwnerFilter {
  name "name",
});

impl FilterInput for OwnerFilter {
  type Of = Owner;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Owner, A>) {
    r.member(Owner::NAME, &self.name);
  }
}

#[derive(Default)]
struct RecordFilter {
  and: Presence<Vec<Presence<RecordFilter>>>,
  or: Presence<Vec<Presence<RecordFilter>>>,
  not: Presence<Box<Presence<RecordFilter>>>,
  no: Presence<Ordered<i64>>,
  score: Presence<OrderedOrNull<i64>>,
  state: Presence<Equal<State>>,
  opt_state: Presence<EqualOrNull<State>>,
  name: Presence<Textual<String>>,
  title: Presence<TextualOrNull<String>>,
  code: Presence<Matching<String>>,
  opt_code: Presence<MatchingOrNull<String>>,
  perms: Presence<Flags<Perms>>,
  opt_perms: Presence<FlagsOrNull<Perms>>,
  window: Presence<Stretch<i64>>,
  opt_window: Presence<StretchOrNull<i64>>,
  tags: Presence<Items<String, Textual<String>>>,
  opt_tags: Presence<ItemsOrNull<String, Textual<String>>>,
  parts: Presence<Each<PartFilter>>,
  opt_parts: Presence<EachOrNull<PartFilter>>,
  owner: Presence<To<OwnerFilter>>,
}

filter_de!(RecordFilter {
  and "and",
  or "or",
  not "not",
  no "no",
  score "score",
  state "state",
  opt_state "optState",
  name "name",
  title "title",
  code "code",
  opt_code "optCode",
  perms "perms",
  opt_perms "optPerms",
  window "window",
  opt_window "optWindow",
  tags "tags",
  opt_tags "optTags",
  parts "parts",
  opt_parts "optParts",
  owner "owner",
});

impl FilterInput for RecordFilter {
  type Of = Record;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Record, A>) {
    r.and(&self.and);
    r.or(&self.or);
    r.not(&self.not);
    r.member(Record::NO, &self.no);
    r.member(Record::SCORE, &self.score);
    r.member(Record::STATE, &self.state);
    r.member(Record::OPT_STATE, &self.opt_state);
    r.member(Record::NAME, &self.name);
    r.member(Record::TITLE, &self.title);
    r.member(Record::CODE, &self.code);
    r.member(Record::OPT_CODE, &self.opt_code);
    r.member(Record::PERMS, &self.perms);
    r.member(Record::OPT_PERMS, &self.opt_perms);
    r.member(Record::WINDOW, &self.window);
    r.member(Record::OPT_WINDOW, &self.opt_window);
    r.member(Record::TAGS, &self.tags);
    r.member(Record::OPT_TAGS, &self.opt_tags);
    r.member(Record::PARTS, &self.parts);
    r.member(Record::OPT_PARTS, &self.opt_parts);
    r.member(Record::OWNER, &self.owner);
  }
}

// ---- independent JSON second oracle (no cribble code)

#[derive(Default)]
struct ShapeAudit {
  must_refuse: bool,
  has_regex: bool,
  has_relation: bool,
}

fn audit_span(v: &Value, audit: &mut ShapeAudit) {
  let Some(obj) = v.as_object() else {
    audit.must_refuse = true;
    return;
  };
  let start = obj.get("start").and_then(Value::as_i64);
  let end = obj.get("end").and_then(Value::as_i64);
  match (start, end) {
    (Some(a), Some(b)) if a <= b => {}
    _ => audit.must_refuse = true,
  }
}

fn audit_text_obj(obj: &Map<String, Value>, audit: &mut ShapeAudit) {
  for v in obj.values() {
    if v.is_null() {
      audit.must_refuse = true;
    }
  }
  let folds = obj.get("asciiCi").and_then(Value::as_bool) == Some(true);
  let has_order = ["lt", "le", "gt", "ge"]
    .iter()
    .any(|k| obj.contains_key(*k));
  let has_pat = obj.contains_key("matches");
  if has_pat {
    audit.has_regex = true;
  }
  if folds && (has_order || has_pat) {
    audit.must_refuse = true;
  }
}

fn audit_flags_obj(obj: &Map<String, Value>, audit: &mut ShapeAudit) {
  let check_bits = |v: &Value, audit: &mut ShapeAudit| {
    if let Some(n) = v.as_u64()
      && ((n as u8) & !VALID_PERM_BITS) != 0
    {
      audit.must_refuse = true;
    }
  };
  for (k, v) in obj {
    if v.is_null() {
      audit.must_refuse = true;
      continue;
    }
    match k.as_str() {
      "eq" | "ne" | "differsFrom" | "hasAll" | "hasAny" | "hasNone" => check_bits(v, audit),
      "in" | "notIn" => {
        if let Some(arr) = v.as_array() {
          for item in arr {
            check_bits(item, audit);
          }
        }
      }
      _ => {}
    }
  }
}

fn audit_plain_obj(obj: &Map<String, Value>, audit: &mut ShapeAudit) {
  for v in obj.values() {
    if v.is_null() {
      audit.must_refuse = true;
    }
  }
}

fn audit_stretch_obj(obj: &Map<String, Value>, audit: &mut ShapeAudit) {
  for (k, v) in obj {
    if v.is_null() {
      audit.must_refuse = true;
      continue;
    }
    if matches!(k.as_str(), "overlaps" | "encloses" | "enclosedBy") {
      audit_span(v, audit);
    }
  }
}

fn audit_part_filter(v: &Value, audit: &mut ShapeAudit) {
  let Some(obj) = v.as_object() else {
    audit.must_refuse = true;
    return;
  };
  for (k, val) in obj {
    if val.is_null() {
      audit.must_refuse = true;
      continue;
    }
    match k.as_str() {
      "and" | "or" => {
        if let Some(arr) = val.as_array() {
          for item in arr {
            audit_part_filter(item, audit);
          }
        }
      }
      "not" => audit_part_filter(val, audit),
      "weight" => {
        if let Some(m) = val.as_object() {
          audit_plain_obj(m, audit);
        }
      }
      "tag" => {
        if let Some(m) = val.as_object() {
          audit_text_obj(m, audit);
        }
      }
      _ => {}
    }
  }
}

fn audit_items_obj(obj: &Map<String, Value>, audit: &mut ShapeAudit) {
  for (k, val) in obj {
    if val.is_null() {
      audit.must_refuse = true;
      continue;
    }
    match k.as_str() {
      "any" | "all" | "none" => {
        if let Some(m) = val.as_object() {
          audit_text_obj(m, audit);
        }
      }
      "count" => {
        if let Some(m) = val.as_object() {
          audit_plain_obj(m, audit);
        }
      }
      _ => {}
    }
  }
}

fn audit_each_obj(obj: &Map<String, Value>, audit: &mut ShapeAudit) {
  for (k, val) in obj {
    if val.is_null() {
      audit.must_refuse = true;
      continue;
    }
    match k.as_str() {
      "any" | "all" | "none" => audit_part_filter(val, audit),
      "count" => {
        if let Some(m) = val.as_object() {
          audit_plain_obj(m, audit);
        }
      }
      _ => {}
    }
  }
}

fn audit_owner_obj(obj: &Map<String, Value>, audit: &mut ShapeAudit) {
  for (k, val) in obj {
    if val.is_null() {
      audit.must_refuse = true;
      continue;
    }
    match k.as_str() {
      "isFound" => audit.has_relation = true,
      "is" => {
        audit.has_relation = true;
        if let Some(m) = val.as_object() {
          for (ok, ov) in m {
            if ov.is_null() {
              audit.must_refuse = true;
            } else if ok == "name"
              && let Some(nm) = ov.as_object()
            {
              audit_text_obj(nm, audit);
            }
          }
        }
      }
      _ => {}
    }
  }
}

fn audit_record_filter(v: &Value, audit: &mut ShapeAudit) {
  let Some(obj) = v.as_object() else {
    audit.must_refuse = true;
    return;
  };
  for (k, val) in obj {
    if val.is_null() {
      audit.must_refuse = true;
      continue;
    }
    match k.as_str() {
      "and" | "or" => {
        if let Some(arr) = val.as_array() {
          for item in arr {
            audit_record_filter(item, audit);
          }
        }
      }
      "not" => audit_record_filter(val, audit),
      "no" | "score" | "state" | "optState" => {
        if let Some(m) = val.as_object() {
          audit_plain_obj(m, audit);
        }
      }
      "name" | "title" | "code" | "optCode" => {
        if let Some(m) = val.as_object() {
          audit_text_obj(m, audit);
        }
      }
      "perms" | "optPerms" => {
        if let Some(m) = val.as_object() {
          audit_flags_obj(m, audit);
        }
      }
      "window" | "optWindow" => {
        if let Some(m) = val.as_object() {
          audit_stretch_obj(m, audit);
        }
      }
      "tags" | "optTags" => {
        if let Some(m) = val.as_object() {
          audit_items_obj(m, audit);
        }
      }
      "parts" | "optParts" => {
        if let Some(m) = val.as_object() {
          audit_each_obj(m, audit);
        }
      }
      "owner" => {
        if let Some(m) = val.as_object() {
          audit_owner_obj(m, audit);
        }
      }
      _ => {}
    }
  }
}

// SQL 3-valued logic helpers (`None` = unknown).
fn t_not(a: Option<bool>) -> Option<bool> {
  a.map(|b| !b)
}

fn t_and(a: Option<bool>, b: Option<bool>) -> Option<bool> {
  match (a, b) {
    (Some(false), _) | (_, Some(false)) => Some(false),
    (Some(true), Some(true)) => Some(true),
    _ => None,
  }
}

fn t_or(a: Option<bool>, b: Option<bool>) -> Option<bool> {
  match (a, b) {
    (Some(true), _) | (_, Some(true)) => Some(true),
    (Some(false), Some(false)) => Some(false),
    _ => None,
  }
}

fn fold_and(iter: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
  iter.into_iter().fold(Some(true), t_and)
}

fn fold_or(iter: impl IntoIterator<Item = Option<bool>>) -> Option<bool> {
  iter.into_iter().fold(Some(false), t_or)
}

fn eval_ordered_i64(obj: &Map<String, Value>, val: Option<i64>) -> Option<bool> {
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "isNull" => Some(val.is_none() == v.as_bool().unwrap()),
      "differsFrom" => Some(val != Some(v.as_i64().unwrap())),
      "eq" => val.map(|x| x == v.as_i64().unwrap()),
      "ne" => val.map(|x| x != v.as_i64().unwrap()),
      "in" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(false)
        } else {
          val.map(|x| arr.iter().any(|e| e.as_i64().unwrap() == x))
        }
      }
      "notIn" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(true)
        } else {
          val.map(|x| arr.iter().all(|e| e.as_i64().unwrap() != x))
        }
      }
      "lt" => val.map(|x| x < v.as_i64().unwrap()),
      "le" => val.map(|x| x <= v.as_i64().unwrap()),
      "gt" => val.map(|x| x > v.as_i64().unwrap()),
      "ge" => val.map(|x| x >= v.as_i64().unwrap()),
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn eval_state(obj: &Map<String, Value>, val: Option<State>) -> Option<bool> {
  let mut acc = Some(true);
  let parse = |v: &Value| State::from_wire(v.as_str().unwrap()).unwrap();
  for (k, v) in obj {
    let one = match k.as_str() {
      "isNull" => Some(val.is_none() == v.as_bool().unwrap()),
      "differsFrom" => Some(val != Some(parse(v))),
      "eq" => val.map(|x| x == parse(v)),
      "ne" => val.map(|x| x != parse(v)),
      "in" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(false)
        } else {
          val.map(|x| arr.iter().any(|e| parse(e) == x))
        }
      }
      "notIn" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(true)
        } else {
          val.map(|x| arr.iter().all(|e| parse(e) != x))
        }
      }
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn text_eq(a: &str, b: &str, ci: bool) -> bool {
  if ci {
    a.eq_ignore_ascii_case(b)
  } else {
    a == b
  }
}

fn text_starts(v: &str, p: &str, ci: bool) -> bool {
  if ci {
    v.len() >= p.len() && v.as_bytes()[..p.len()].eq_ignore_ascii_case(p.as_bytes())
  } else {
    v.starts_with(p)
  }
}

fn text_ends(v: &str, s: &str, ci: bool) -> bool {
  if ci {
    v.len() >= s.len() && v.as_bytes()[v.len() - s.len()..].eq_ignore_ascii_case(s.as_bytes())
  } else {
    v.ends_with(s)
  }
}

fn text_contains(v: &str, n: &str, ci: bool) -> bool {
  if n.is_empty() {
    return true;
  }
  if ci {
    v.as_bytes()
      .windows(n.len())
      .any(|w| w.eq_ignore_ascii_case(n.as_bytes()))
  } else {
    v.contains(n)
  }
}

fn eval_text(obj: &Map<String, Value>, val: Option<&str>) -> Option<bool> {
  let ci = obj.get("asciiCi").and_then(Value::as_bool) == Some(true);
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "isNull" => Some(val.is_none() == v.as_bool().unwrap()),
      "differsFrom" => {
        let needle = v.as_str().unwrap();
        Some(match val {
          None => true,
          Some(x) => !text_eq(x, needle, ci),
        })
      }
      "eq" => val.map(|x| text_eq(x, v.as_str().unwrap(), ci)),
      "ne" => val.map(|x| !text_eq(x, v.as_str().unwrap(), ci)),
      "in" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(false)
        } else {
          val.map(|x| arr.iter().any(|e| text_eq(x, e.as_str().unwrap(), ci)))
        }
      }
      "notIn" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(true)
        } else {
          val.map(|x| arr.iter().all(|e| !text_eq(x, e.as_str().unwrap(), ci)))
        }
      }
      "lt" => val.map(|x| x.as_bytes() < v.as_str().unwrap().as_bytes()),
      "le" => val.map(|x| x.as_bytes() <= v.as_str().unwrap().as_bytes()),
      "gt" => val.map(|x| x.as_bytes() > v.as_str().unwrap().as_bytes()),
      "ge" => val.map(|x| x.as_bytes() >= v.as_str().unwrap().as_bytes()),
      "startsWith" => val.map(|x| text_starts(x, v.as_str().unwrap(), ci)),
      "endsWith" => val.map(|x| text_ends(x, v.as_str().unwrap(), ci)),
      "contains" => val.map(|x| text_contains(x, v.as_str().unwrap(), ci)),
      "asciiCi" => Some(true),
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn eval_flags(obj: &Map<String, Value>, val: Option<Perms>) -> Option<bool> {
  let raw = val.map(|p| p.0);
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "isNull" => Some(raw.is_none() == v.as_bool().unwrap()),
      "differsFrom" => Some(raw != Some(v.as_u64().unwrap() as u8)),
      "eq" => raw.map(|x| x == v.as_u64().unwrap() as u8),
      "ne" => raw.map(|x| x != v.as_u64().unwrap() as u8),
      "in" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(false)
        } else {
          raw.map(|x| arr.iter().any(|e| e.as_u64().unwrap() as u8 == x))
        }
      }
      "notIn" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(true)
        } else {
          raw.map(|x| arr.iter().all(|e| e.as_u64().unwrap() as u8 != x))
        }
      }
      "hasAll" => {
        let m = v.as_u64().unwrap() as u8;
        raw.map(|x| x & m == m)
      }
      "hasAny" => {
        let m = v.as_u64().unwrap() as u8;
        raw.map(|x| x & m != 0)
      }
      "hasNone" => {
        let m = v.as_u64().unwrap() as u8;
        raw.map(|x| x & m == 0)
      }
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn eval_stretch(obj: &Map<String, Value>, val: Option<Window>) -> Option<bool> {
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "isNull" => Some(val.is_none() == v.as_bool().unwrap()),
      "overlaps" => {
        let span = v.as_object().unwrap();
        let a = span["start"].as_i64().unwrap();
        let b = span["end"].as_i64().unwrap();
        val.map(|w| {
          let left_ok = if a == b { w.start <= b } else { w.start < b };
          left_ok && (w.end > a || w.start >= a)
        })
      }
      "encloses" => {
        let span = v.as_object().unwrap();
        let a = span["start"].as_i64().unwrap();
        let b = span["end"].as_i64().unwrap();
        val.map(|w| {
          if a == b {
            w.start <= a && (w.end > a || w.start >= a)
          } else {
            w.start <= a && w.end >= b
          }
        })
      }
      "enclosedBy" => {
        let span = v.as_object().unwrap();
        let a = span["start"].as_i64().unwrap();
        let b = span["end"].as_i64().unwrap();
        val.map(|w| {
          if a == b {
            w.start >= a && w.end <= b
          } else {
            w.start >= a && w.start < b && w.end <= b
          }
        })
      }
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn eval_items_text(obj: &Map<String, Value>, col: Option<&[String]>) -> Option<bool> {
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "isNull" => Some(col.is_none() == v.as_bool().unwrap()),
      "has" => {
        let needle = v.as_str().unwrap();
        col.map(|items| items.iter().any(|s| s == needle))
      }
      "hasAll" => {
        let arr = v.as_array().unwrap();
        if arr.is_empty() {
          Some(true)
        } else {
          col.map(|items| {
            arr
              .iter()
              .all(|e| items.iter().any(|s| s == e.as_str().unwrap()))
          })
        }
      }
      "hasAny" => {
        let arr = v.as_array().unwrap();
        col.map(|items| {
          items
            .iter()
            .any(|s| arr.iter().any(|e| s == e.as_str().unwrap()))
        })
      }
      "withinSet" => {
        let arr = v.as_array().unwrap();
        col.map(|items| {
          items
            .iter()
            .all(|s| arr.iter().any(|e| s == e.as_str().unwrap()))
        })
      }
      "any" => {
        let inner = v.as_object().unwrap();
        col.map(|items| {
          items
            .iter()
            .any(|s| eval_text(inner, Some(s.as_str())) == Some(true))
        })
      }
      "all" => {
        let inner = v.as_object().unwrap();
        col.map(|items| {
          items
            .iter()
            .all(|s| eval_text(inner, Some(s.as_str())) == Some(true))
        })
      }
      "none" => {
        let inner = v.as_object().unwrap();
        col.map(|items| {
          !items
            .iter()
            .any(|s| eval_text(inner, Some(s.as_str())) == Some(true))
        })
      }
      "isEmpty" => {
        let want_empty = v.as_bool().unwrap();
        col.map(|items| items.is_empty() == want_empty)
      }
      "count" => {
        let inner = v.as_object().unwrap();
        if inner.is_empty() {
          Some(true)
        } else {
          col.map(|items| eval_ordered_i64(inner, Some(items.len() as i64)) == Some(true))
        }
      }
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn eval_part(obj: &Map<String, Value>, part: &Part) -> Option<bool> {
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "and" => fold_and(
        v.as_array()
          .unwrap()
          .iter()
          .map(|e| eval_part(e.as_object().unwrap(), part)),
      ),
      "or" => fold_or(
        v.as_array()
          .unwrap()
          .iter()
          .map(|e| eval_part(e.as_object().unwrap(), part)),
      ),
      "not" => t_not(eval_part(v.as_object().unwrap(), part)),
      "weight" => eval_ordered_i64(v.as_object().unwrap(), Some(part.weight)),
      "tag" => eval_text(v.as_object().unwrap(), part.tag.as_deref()),
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn eval_each_parts(obj: &Map<String, Value>, col: Option<&[Part]>) -> Option<bool> {
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "isNull" => Some(col.is_none() == v.as_bool().unwrap()),
      "any" => {
        let inner = v.as_object().unwrap();
        col.map(|items| items.iter().any(|p| eval_part(inner, p) == Some(true)))
      }
      "all" => {
        let inner = v.as_object().unwrap();
        col.map(|items| items.iter().all(|p| eval_part(inner, p) == Some(true)))
      }
      "none" => {
        let inner = v.as_object().unwrap();
        col.map(|items| !items.iter().any(|p| eval_part(inner, p) == Some(true)))
      }
      "isEmpty" => {
        let want_empty = v.as_bool().unwrap();
        col.map(|items| items.is_empty() == want_empty)
      }
      "count" => {
        let inner = v.as_object().unwrap();
        if inner.is_empty() {
          Some(true)
        } else {
          col.map(|items| eval_ordered_i64(inner, Some(items.len() as i64)) == Some(true))
        }
      }
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn eval_owner(obj: &Map<String, Value>, opaque: Option<bool>) -> Option<bool> {
  if obj.contains_key("isFound") || obj.contains_key("is") {
    opaque
  } else {
    Some(true)
  }
}

fn eval_record(obj: &Map<String, Value>, row: &Record, opaque: Option<bool>) -> Option<bool> {
  let mut acc = Some(true);
  for (k, v) in obj {
    let one = match k.as_str() {
      "and" => fold_and(
        v.as_array()
          .unwrap()
          .iter()
          .map(|e| eval_record(e.as_object().unwrap(), row, opaque)),
      ),
      "or" => fold_or(
        v.as_array()
          .unwrap()
          .iter()
          .map(|e| eval_record(e.as_object().unwrap(), row, opaque)),
      ),
      "not" => t_not(eval_record(v.as_object().unwrap(), row, opaque)),
      "no" => eval_ordered_i64(v.as_object().unwrap(), Some(row.no)),
      "score" => eval_ordered_i64(v.as_object().unwrap(), row.score),
      "state" => eval_state(v.as_object().unwrap(), Some(row.state)),
      "optState" => eval_state(v.as_object().unwrap(), row.opt_state),
      "name" => eval_text(v.as_object().unwrap(), Some(row.name.as_str())),
      "title" => eval_text(v.as_object().unwrap(), row.title.as_deref()),
      "code" => eval_text(v.as_object().unwrap(), Some(row.code.as_str())),
      "optCode" => eval_text(v.as_object().unwrap(), row.opt_code.as_deref()),
      "perms" => eval_flags(v.as_object().unwrap(), Some(row.perms)),
      "optPerms" => eval_flags(v.as_object().unwrap(), row.opt_perms),
      "window" => eval_stretch(v.as_object().unwrap(), Some(row.window)),
      "optWindow" => eval_stretch(v.as_object().unwrap(), row.opt_window),
      "tags" => eval_items_text(v.as_object().unwrap(), Some(row.tags.as_slice())),
      "optTags" => eval_items_text(v.as_object().unwrap(), row.opt_tags.as_deref()),
      "parts" => eval_each_parts(v.as_object().unwrap(), Some(row.parts.as_slice())),
      "optParts" => eval_each_parts(v.as_object().unwrap(), row.opt_parts.as_deref()),
      "owner" => eval_owner(v.as_object().unwrap(), opaque),
      _ => Some(true),
    };
    acc = t_and(acc, one);
  }
  acc
}

fn dataset() -> Vec<Record> {
  vec![
    Record {
      no: 0,
      score: None,
      state: State::Open,
      opt_state: None,
      name: String::new(),
      title: None,
      code: String::from("@A"),
      opt_code: None,
      perms: Perms(0),
      opt_perms: None,
      window: Window { start: 0, end: 0 },
      opt_window: None,
      tags: vec![],
      opt_tags: None,
      parts: vec![],
      opt_parts: None,
      owner_id: 1,
    },
    Record {
      no: 1,
      score: Some(1),
      state: State::Open,
      opt_state: Some(State::Open),
      name: String::from("Alpha"),
      title: Some(String::from("alpha")),
      code: String::from("a\0b"),
      opt_code: Some(String::from("AB")),
      perms: Perms(0b0011),
      opt_perms: Some(Perms(0b0001)),
      window: Window { start: 1, end: 5 },
      opt_window: Some(Window { start: 2, end: 2 }),
      tags: vec![String::from("a"), String::from("Ab")],
      opt_tags: Some(vec![]),
      parts: vec![
        Part {
          weight: 1,
          tag: None,
        },
        Part {
          weight: 3,
          tag: Some(String::from("Ab")),
        },
      ],
      opt_parts: Some(vec![]),
      owner_id: 1,
    },
    Record {
      no: -2,
      score: Some(-2),
      state: State::Closed,
      opt_state: Some(State::Pending),
      name: String::from("alpha"),
      title: Some(String::from("ZETA")),
      code: String::from("a\u{10FFFF}"),
      opt_code: Some(String::from("\u{10FFFF}")),
      perms: Perms(0b1111),
      opt_perms: Some(Perms(0b0100)),
      window: Window { start: 5, end: 10 },
      opt_window: Some(Window { start: 0, end: 10 }),
      tags: vec![String::from("a")],
      opt_tags: Some(vec![String::from("a"), String::from("zZ@")]),
      parts: vec![Part {
        weight: -1,
        tag: Some(String::from("a")),
      }],
      opt_parts: Some(vec![Part {
        weight: 2,
        tag: None,
      }]),
      owner_id: 2,
    },
    Record {
      no: 5,
      score: Some(0),
      state: State::Pending,
      opt_state: Some(State::Closed),
      name: String::from("zZ@"),
      title: Some(String::from("abAB")),
      code: String::from("prefix_mid_suffix"),
      opt_code: Some(String::from("")),
      perms: Perms(0b1010),
      opt_perms: Some(Perms(0)),
      window: Window { start: -5, end: 2 },
      opt_window: Some(Window { start: 3, end: 7 }),
      tags: vec![String::from("x"), String::from("y")],
      opt_tags: Some(vec![String::from("Ab")]),
      parts: vec![
        Part {
          weight: 5,
          tag: Some(String::from("zZ@")),
        },
        Part {
          weight: 5,
          tag: Some(String::from("ZZ@")),
        },
      ],
      opt_parts: Some(vec![Part {
        weight: 0,
        tag: Some(String::from("")),
      }]),
      owner_id: 3,
    },
    Record {
      no: 10,
      score: None,
      state: State::Closed,
      opt_state: None,
      name: String::from("A\u{7F}\u{10FFFF}"),
      title: Some(String::from("éÉ")),
      code: String::from("ZZ"),
      opt_code: Some(String::from("zz")),
      perms: Perms(0b0101),
      opt_perms: Some(Perms(0b1000)),
      window: Window { start: 3, end: 3 },
      opt_window: Some(Window { start: 5, end: 5 }),
      tags: vec![String::from("a"), String::from("a")],
      opt_tags: Some(vec![String::from("")]),
      parts: vec![Part {
        weight: 10,
        tag: None,
      }],
      opt_parts: None,
      owner_id: 4,
    },
  ]
}

/// Memory ceiling strictly derived from `Limits`, independent of input JSON size.
fn memory_ceilings(limits: &Limits) -> (usize, usize) {
  let nodes = limits.get(Limit::Nodes) as usize;
  let operands = limits.get(Limit::Operands) as usize;
  let bytes = limits.get(Limit::Bytes) as usize;
  let op_bytes = limits.get(Limit::OperandBytes) as usize;
  let items = limits.get(Limit::Items) as usize;
  // Single allocation bound and peak held bound scale only with configured limits.
  let max_single = 8192 + nodes * 128 + operands * 96 + items * 64 + bytes * 4 + op_bytes * 4;
  let max_held = 16384 + nodes * 384 + operands * 256 + items * 128 + bytes * 8 + op_bytes * 8;
  (max_single, max_held)
}

fn check_json_filter(json: &str, limits: Limits, rows: &[Record], oom_probe: usize) {
  let Ok(val) = serde_json::from_str::<Value>(json) else {
    return;
  };
  let Ok(input) = serde_json::from_str::<RecordFilter>(json) else {
    return;
  };

  let mut audit = ShapeAudit::default();
  audit_record_filter(&val, &mut audit);

  let settings = Settings::new().with_limits(limits);
  let gate = Gate::untrusted(&settings);
  let (max_single, max_held) = memory_ceilings(&limits);

  // 1. Custom metered allocator path: verify zero hidden global-heap escapes (when `Heap` is
  //    installed), single-allocation bound, peak held bound, zero leaks, gate safety, and
  //    independent oracle agreement.
  let meter = Metered::up_to(max_single);
  let no_global = Metered::granting(0);
  let (gate_ok, matched_bits, matcher_err) = Heap::metered(&no_global, || {
    let req = gate.read_in(&input, &meter);
    let read_held = meter.held();
    assert!(
      read_held <= max_held,
      "read_in held {read_held} > ceiling {max_held} for limits {limits:?}"
    );
    match gate.check(req) {
      Ok(checked) => {
        let check_held = meter.held();
        assert!(
          check_held <= max_held,
          "check held {check_held} > ceiling {max_held} for limits {limits:?}"
        );
        let (bits, m_err) = match checked.matcher() {
          Ok(matcher) => {
            let match_held = meter.held();
            assert!(
              match_held <= max_held,
              "matcher held {match_held} > ceiling {max_held}"
            );
            let mut bits = 0u64;
            for (i, row) in rows.iter().enumerate() {
              if matcher.matches(row) {
                bits |= 1u64 << i;
              }
            }
            drop(matcher);
            (Some(bits), None)
          }
          Err(why) => {
            let kind = match why {
              Rejection::NotYet(_) => 1u8,
              Rejection::NeedsRows(_) => 2u8,
              Rejection::OutOfMemory => 3u8,
              _ => 4u8,
            };
            (None, Some(kind))
          }
        };
        drop(checked);
        (true, bits, m_err)
      }
      Err(Rejection::OutOfMemory) => (false, None, Some(3u8)),
      Err(_) => (false, None, None),
    }
  });
  assert_eq!(
    no_global.asked(),
    0,
    "read_in/check/matcher escaped to global heap"
  );
  assert_eq!(
    meter.refused(),
    0,
    "request exceeded single-alloc limit {max_single} under {limits:?}"
  );
  assert_eq!(meter.held(), 0, "filter leaked bytes in metered allocator");
  assert_ne!(
    matcher_err,
    Some(3u8),
    "unexpected OutOfMemory under ceiling"
  );

  if gate_ok {
    assert!(
      !audit.must_refuse,
      "forbidden filter (null/incomplete-span/reversed-span/unfolded/undeclared-bits) passed gate: {json}"
    );
    match (matched_bits, matcher_err) {
      (Some(bits), None) => {
        assert!(
          !audit.has_regex,
          "regex filter built matcher without NotYet: {json}"
        );
        let obj = val.as_object().expect("valid filter is JSON object");
        for (i, row) in rows.iter().enumerate() {
          let got = (bits >> i) & 1 == 1;
          if audit.has_relation {
            let v_t = eval_record(obj, row, Some(true)) == Some(true);
            let v_f = eval_record(obj, row, Some(false)) == Some(true);
            let v_n = eval_record(obj, row, None) == Some(true);
            assert!(
              v_t == v_f && v_f == v_n,
              "live relation filter built matcher without NeedsRows on row {} (no={}): {json}",
              i,
              row.no
            );
            assert_eq!(
              got, v_t,
              "oracle mismatch on simplified relation filter row {} (no={}): {json}",
              i, row.no
            );
          } else {
            let want = eval_record(obj, row, None) == Some(true);
            assert_eq!(
              got, want,
              "oracle mismatch on row {} (no={}) for filter {json}",
              i, row.no
            );
          }
        }
      }
      (None, Some(1)) => {
        assert!(audit.has_regex, "unexpected NotYet without matches: {json}");
      }
      (None, Some(2)) => {
        assert!(
          audit.has_relation,
          "unexpected NeedsRows without relation: {json}"
        );
      }
      other => panic!("unexpected matcher outcome {other:?} for {json}"),
    }
  }

  // 2. Default global-heap path (`Gate::read`): metered directly via `Heap::metered` (active under
  //    testkit's `#[global_allocator] static HEAP: Heap`).
  let heap_meter = Metered::up_to(max_single);
  let global_ok = Heap::metered(&heap_meter, || {
    let req = gate.read(&input);
    assert!(heap_meter.held() <= max_held);
    let checked = gate.check(req);
    let ok = checked.is_ok();
    drop(checked);
    ok
  });
  assert_eq!(
    heap_meter.refused(),
    0,
    "global Gate::read exceeded ceiling"
  );
  assert_eq!(heap_meter.held(), 0, "global Gate::read leaked bytes");
  assert_eq!(global_ok, gate_ok, "Gate::read vs Gate::read_in disagreed");

  // 3. Partial OOM safety: refusing allocation `oom_probe` must NEVER let a truncated filter pass.
  let tight = Metered::granting(oom_probe);
  let oom_res = gate.check(gate.read_in(&input, &tight));
  if tight.refused() > 0 {
    assert!(
      oom_res.is_err(),
      "refused allocation let a filter pass the gate: {json}"
    );
    if gate_ok {
      assert!(
        matches!(oom_res, Err(Rejection::OutOfMemory)),
        "valid filter under OOM did not produce OutOfMemory: {oom_res:?}"
      );
    }
  } else {
    assert_eq!(oom_res.is_ok(), gate_ok);
  }
  drop(oom_res);
  assert_eq!(tight.held(), 0, "OOM path leaked bytes");
}

// ---- structured JSON generator targeting high-value edge shapes

const SAMPLE_TEXTS: &[&str] = &[
  "",
  "a",
  "A",
  "Ab",
  "alpha",
  "Alpha",
  "zZ@",
  "@A",
  "ZZ",
  "é",
  "a\0b",
  "\u{10FFFF}",
  "a\u{10FFFF}",
  "a text long enough to exceed the inline operand buffer and hit byte limits",
];

fn draw_text(c: &mut Cursor<'_>) -> Value {
  Value::String(String::from(SAMPLE_TEXTS[c.below(SAMPLE_TEXTS.len())]))
}

fn draw_i64(c: &mut Cursor<'_>) -> Value {
  let pool = [-5, -2, -1, 0, 1, 2, 3, 5, 10];
  Value::from(pool[c.below(pool.len())])
}

fn draw_state(c: &mut Cursor<'_>) -> Value {
  let pool = ["open", "OPEN", "closed", "pending"];
  Value::String(String::from(pool[c.below(pool.len())]))
}

fn draw_perm(c: &mut Cursor<'_>) -> Value {
  // Occasionally draw undeclared bit 16 to exercise UndeclaredBits refusal.
  let v = if c.below(12) == 0 {
    16u8
  } else {
    c.byte() & VALID_PERM_BITS
  };
  Value::from(v)
}

fn maybe_null_or<F>(c: &mut Cursor<'_>, null_chance: usize, make: F) -> Value
where
  F: FnOnce(&mut Cursor<'_>) -> Value,
{
  if c.below(null_chance) == 0 {
    Value::Null
  } else {
    make(c)
  }
}

fn draw_list<F>(c: &mut Cursor<'_>, max_len: usize, mut elem: F) -> Value
where
  F: FnMut(&mut Cursor<'_>) -> Value,
{
  // Bias toward empty lists and long lists (to hit Limit::Items / Limit::Operands mid-list).
  let len = match c.below(6) {
    0 => 0,
    1 => 1,
    2 => max_len,
    _ => c.below(max_len + 1),
  };
  Value::Array((0..len).map(|_| elem(c)).collect())
}

fn draw_ordered_i64(c: &mut Cursor<'_>, nullable: bool, list_max: usize) -> Value {
  let mut m = Map::new();
  if nullable && c.below(4) == 0 {
    m.insert(
      String::from("isNull"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if nullable && c.below(4) == 0 {
    m.insert(String::from("differsFrom"), maybe_null_or(c, 8, draw_i64));
  }
  for key in ["eq", "ne", "lt", "le", "gt", "ge"] {
    if c.below(5) == 0 {
      m.insert(String::from(key), maybe_null_or(c, 8, draw_i64));
    }
  }
  for key in ["in", "notIn"] {
    if c.below(5) == 0 {
      m.insert(
        String::from(key),
        maybe_null_or(c, 8, |c| draw_list(c, list_max, draw_i64)),
      );
    }
  }
  Value::Object(m)
}

fn draw_equal_state(c: &mut Cursor<'_>, nullable: bool, list_max: usize) -> Value {
  let mut m = Map::new();
  if nullable && c.below(4) == 0 {
    m.insert(
      String::from("isNull"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if nullable && c.below(4) == 0 {
    m.insert(String::from("differsFrom"), maybe_null_or(c, 8, draw_state));
  }
  for key in ["eq", "ne"] {
    if c.below(4) == 0 {
      m.insert(String::from(key), maybe_null_or(c, 8, draw_state));
    }
  }
  for key in ["in", "notIn"] {
    if c.below(4) == 0 {
      m.insert(
        String::from(key),
        maybe_null_or(c, 8, |c| draw_list(c, list_max, draw_state)),
      );
    }
  }
  Value::Object(m)
}

fn draw_text_input(c: &mut Cursor<'_>, nullable: bool, matching: bool, list_max: usize) -> Value {
  let mut m = Map::new();
  let ci_choice = c.below(4);
  if ci_choice == 0 {
    m.insert(String::from("asciiCi"), Value::Bool(true));
  } else if ci_choice == 1 {
    m.insert(String::from("asciiCi"), Value::Bool(false));
  } else if ci_choice == 2 && c.below(8) == 0 {
    m.insert(String::from("asciiCi"), Value::Null);
  }
  if nullable && c.below(4) == 0 {
    m.insert(
      String::from("isNull"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if nullable && c.below(4) == 0 {
    m.insert(String::from("differsFrom"), maybe_null_or(c, 8, draw_text));
  }
  for key in ["eq", "ne", "startsWith", "endsWith", "contains"] {
    if c.below(5) == 0 {
      m.insert(String::from(key), maybe_null_or(c, 8, draw_text));
    }
  }
  for key in ["lt", "le", "gt", "ge"] {
    if c.below(7) == 0 {
      m.insert(String::from(key), maybe_null_or(c, 8, draw_text));
    }
  }
  for key in ["in", "notIn"] {
    if c.below(5) == 0 {
      m.insert(
        String::from(key),
        maybe_null_or(c, 8, |c| draw_list(c, list_max, draw_text)),
      );
    }
  }
  if matching && c.below(10) == 0 {
    m.insert(String::from("matches"), maybe_null_or(c, 8, draw_text));
  }
  Value::Object(m)
}

fn draw_flags(c: &mut Cursor<'_>, nullable: bool, list_max: usize) -> Value {
  let mut m = Map::new();
  if nullable && c.below(4) == 0 {
    m.insert(
      String::from("isNull"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if nullable && c.below(4) == 0 {
    m.insert(String::from("differsFrom"), maybe_null_or(c, 8, draw_perm));
  }
  for key in ["eq", "ne", "hasAll", "hasAny", "hasNone"] {
    if c.below(5) == 0 {
      m.insert(String::from(key), maybe_null_or(c, 8, draw_perm));
    }
  }
  for key in ["in", "notIn"] {
    if c.below(5) == 0 {
      m.insert(
        String::from(key),
        maybe_null_or(c, 8, |c| draw_list(c, list_max, draw_perm)),
      );
    }
  }
  Value::Object(m)
}

fn draw_span(c: &mut Cursor<'_>) -> Value {
  let mut m = Map::new();
  if c.below(8) != 0 {
    m.insert(String::from("start"), maybe_null_or(c, 10, draw_i64));
  }
  if c.below(8) != 0 {
    m.insert(String::from("end"), maybe_null_or(c, 10, draw_i64));
  }
  Value::Object(m)
}

fn draw_stretch(c: &mut Cursor<'_>, nullable: bool) -> Value {
  let mut m = Map::new();
  if nullable && c.below(4) == 0 {
    m.insert(
      String::from("isNull"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  for key in ["overlaps", "encloses", "enclosedBy"] {
    if c.below(4) == 0 {
      m.insert(String::from(key), maybe_null_or(c, 8, draw_span));
    }
  }
  Value::Object(m)
}

fn draw_part_filter(c: &mut Cursor<'_>, depth: usize, list_max: usize) -> Value {
  let mut m = Map::new();
  if c.below(3) == 0 {
    m.insert(
      String::from("weight"),
      maybe_null_or(c, 10, |c| draw_ordered_i64(c, false, list_max)),
    );
  }
  if c.below(3) == 0 {
    m.insert(
      String::from("tag"),
      maybe_null_or(c, 10, |c| draw_text_input(c, true, false, list_max)),
    );
  }
  if depth > 0 {
    if c.below(5) == 0 {
      let n = c.below(3);
      m.insert(
        String::from("or"),
        Value::Array(
          (0..n)
            .map(|_| maybe_null_or(c, 10, |c| draw_part_filter(c, depth - 1, list_max)))
            .collect(),
        ),
      );
    }
    if c.below(5) == 0 {
      m.insert(
        String::from("not"),
        maybe_null_or(c, 10, |c| draw_part_filter(c, depth - 1, list_max)),
      );
    }
  }
  Value::Object(m)
}

fn draw_items(c: &mut Cursor<'_>, nullable: bool, list_max: usize) -> Value {
  let mut m = Map::new();
  if nullable && c.below(4) == 0 {
    m.insert(
      String::from("isNull"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if c.below(4) == 0 {
    m.insert(String::from("has"), maybe_null_or(c, 8, draw_text));
  }
  for key in ["hasAll", "hasAny", "withinSet"] {
    if c.below(4) == 0 {
      m.insert(
        String::from(key),
        maybe_null_or(c, 8, |c| draw_list(c, list_max, draw_text)),
      );
    }
  }
  for key in ["any", "all", "none"] {
    if c.below(4) == 0 {
      // Bias toward empty inner `{}` as well as populated inner filters.
      let inner = if c.below(3) == 0 {
        Value::Object(Map::new())
      } else {
        draw_text_input(c, false, false, list_max)
      };
      m.insert(String::from(key), maybe_null_or(c, 8, |_| inner));
    }
  }
  if c.below(4) == 0 {
    m.insert(
      String::from("isEmpty"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if c.below(4) == 0 {
    m.insert(
      String::from("count"),
      maybe_null_or(c, 8, |c| draw_ordered_i64(c, false, list_max)),
    );
  }
  Value::Object(m)
}

fn draw_each(c: &mut Cursor<'_>, nullable: bool, depth: usize, list_max: usize) -> Value {
  let mut m = Map::new();
  if nullable && c.below(4) == 0 {
    m.insert(
      String::from("isNull"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  for key in ["any", "all", "none"] {
    if c.below(4) == 0 {
      let inner = if c.below(3) == 0 || depth == 0 {
        Value::Object(Map::new())
      } else {
        draw_part_filter(c, depth - 1, list_max)
      };
      m.insert(String::from(key), maybe_null_or(c, 8, |_| inner));
    }
  }
  if c.below(4) == 0 {
    m.insert(
      String::from("isEmpty"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if c.below(4) == 0 {
    m.insert(
      String::from("count"),
      maybe_null_or(c, 8, |c| draw_ordered_i64(c, false, list_max)),
    );
  }
  Value::Object(m)
}

fn draw_owner(c: &mut Cursor<'_>, list_max: usize) -> Value {
  let mut m = Map::new();
  if c.below(3) == 0 {
    m.insert(
      String::from("isFound"),
      maybe_null_or(c, 8, |c| Value::Bool(c.flag())),
    );
  }
  if c.below(3) == 0 {
    let mut om = Map::new();
    if c.flag() {
      om.insert(
        String::from("name"),
        maybe_null_or(c, 8, |c| draw_text_input(c, false, false, list_max)),
      );
    }
    m.insert(
      String::from("is"),
      maybe_null_or(c, 8, |_| Value::Object(om)),
    );
  }
  Value::Object(m)
}

fn draw_record_filter(c: &mut Cursor<'_>, depth: usize, list_max: usize) -> Value {
  let mut m = Map::new();
  let picks = 1 + c.below(4);
  for _ in 0..picks {
    if c.is_empty() {
      break;
    }
    match c.below(20) {
      0 if depth > 0 => {
        let len = c.below(4);
        m.insert(
          String::from("and"),
          maybe_null_or(c, 10, |c| {
            Value::Array(
              (0..len)
                .map(|_| maybe_null_or(c, 10, |c| draw_record_filter(c, depth - 1, list_max)))
                .collect(),
            )
          }),
        );
      }
      1 if depth > 0 => {
        let len = c.below(4);
        m.insert(
          String::from("or"),
          maybe_null_or(c, 10, |c| {
            Value::Array(
              (0..len)
                .map(|_| maybe_null_or(c, 10, |c| draw_record_filter(c, depth - 1, list_max)))
                .collect(),
            )
          }),
        );
      }
      2 if depth > 0 => {
        m.insert(
          String::from("not"),
          maybe_null_or(c, 10, |c| {
            if c.below(3) == 0 {
              Value::Object(Map::new())
            } else {
              draw_record_filter(c, depth - 1, list_max)
            }
          }),
        );
      }
      3 => {
        m.insert(
          String::from("no"),
          maybe_null_or(c, 10, |c| draw_ordered_i64(c, false, list_max)),
        );
      }
      4 => {
        m.insert(
          String::from("score"),
          maybe_null_or(c, 10, |c| draw_ordered_i64(c, true, list_max)),
        );
      }
      5 => {
        m.insert(
          String::from("state"),
          maybe_null_or(c, 10, |c| draw_equal_state(c, false, list_max)),
        );
      }
      6 => {
        m.insert(
          String::from("optState"),
          maybe_null_or(c, 10, |c| draw_equal_state(c, true, list_max)),
        );
      }
      7 => {
        m.insert(
          String::from("name"),
          maybe_null_or(c, 10, |c| draw_text_input(c, false, false, list_max)),
        );
      }
      8 => {
        m.insert(
          String::from("title"),
          maybe_null_or(c, 10, |c| draw_text_input(c, true, false, list_max)),
        );
      }
      9 => {
        m.insert(
          String::from("code"),
          maybe_null_or(c, 10, |c| draw_text_input(c, false, true, list_max)),
        );
      }
      10 => {
        m.insert(
          String::from("optCode"),
          maybe_null_or(c, 10, |c| draw_text_input(c, true, true, list_max)),
        );
      }
      11 => {
        m.insert(
          String::from("perms"),
          maybe_null_or(c, 10, |c| draw_flags(c, false, list_max)),
        );
      }
      12 => {
        m.insert(
          String::from("optPerms"),
          maybe_null_or(c, 10, |c| draw_flags(c, true, list_max)),
        );
      }
      13 => {
        m.insert(
          String::from("window"),
          maybe_null_or(c, 10, |c| draw_stretch(c, false)),
        );
      }
      14 => {
        m.insert(
          String::from("optWindow"),
          maybe_null_or(c, 10, |c| draw_stretch(c, true)),
        );
      }
      15 => {
        m.insert(
          String::from("tags"),
          maybe_null_or(c, 10, |c| draw_items(c, false, list_max)),
        );
      }
      16 => {
        m.insert(
          String::from("optTags"),
          maybe_null_or(c, 10, |c| draw_items(c, true, list_max)),
        );
      }
      17 => {
        m.insert(
          String::from("parts"),
          maybe_null_or(c, 10, |c| draw_each(c, false, depth, list_max)),
        );
      }
      18 => {
        m.insert(
          String::from("optParts"),
          maybe_null_or(c, 10, |c| draw_each(c, true, depth, list_max)),
        );
      }
      _ => {
        m.insert(
          String::from("owner"),
          maybe_null_or(c, 10, |c| draw_owner(c, list_max)),
        );
      }
    }
  }
  Value::Object(m)
}

fn draw_limits(c: &mut Cursor<'_>) -> Limits {
  let small = [
    (Limit::Nodes, 32u32),
    (Limit::Depth, 6),
    (Limit::Scopes, 4),
    (Limit::Items, 5),
    (Limit::Operands, 16),
    (Limit::OperandBytes, 32),
    (Limit::Bytes, 128),
  ];
  small
    .into_iter()
    .fold(Limits::untrusted(), |limits, (which, most)| {
      if c.below(3) == 0 {
        limits.with(which, c.below(most as usize) as u32)
      } else {
        limits
      }
    })
}

/// Fuzzes JSON filter deserialization, `Gate::read`, `Gate::check`, memory limits, and row
/// matching against an independent second evaluator over all eighteen shipped inputs.
pub fn filter(data: &[u8]) {
  let rows = dataset();

  // 1. Raw bytes directly as JSON into `RecordFilter`.
  if let Ok(raw) = std::str::from_utf8(data) {
    let oom_probe = data.first().copied().unwrap_or(0) as usize % 16;
    check_json_filter(raw, Limits::untrusted(), &rows, oom_probe);
  }

  // 2. Structured JSON covering all 18 inputs, null beside absent, empty groups/quantifiers,
  //    mid-list limit hits, and case-folding beside non-folding.
  let mut c = Cursor::new(data);
  let limits = draw_limits(&mut c);
  let list_max = 1 + c.below(12);
  let oom_probe = c.below(16);
  let tree = draw_record_filter(&mut c, 3, list_max);
  let json = serde_json::to_string(&tree).expect("generated Value serializes");
  check_json_filter(&json, limits, &rows, oom_probe);
}
