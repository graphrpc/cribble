//! Entities and composites by the derives, as another crate has them: each says what its words say,
//! and a row lends what its fields hold.
//!
//! case_a_map: E0277, "does not say how a row lends it", at "HashMap<String, i64>, // no word"
//! case_a_scalar_in_a_box: E0277, "does not say how a row lends it", at "Box<ProjectId>, // no word"
//! case_a_list_of_lists: E0277, "on a collection of collections", at "Vec<BTreeSet<i64>>, // a list of sets"
//! case_a_null_in_a_null: E0277, "on a null in a null", at "Option<Option<i64>>, // of nulls"
//! case_a_list_that_is_none: E0277, "the words say", at "Option<Vec<foreign::Code>>, // no list"
//! case_a_set_that_is_a_list: E0277, "the words say", at "Vec<foreign::Code>, // no set"
//! case_a_word_too_few: E0277, "the words say", at "Vec<foreign::Code>, // no value"
//! case_a_word_too_many: E0277, "the words say", at "Vec<foreign::Code>, // never null"
//! case_text_as_a_list: E0277, "the words say", at "String, // no list"
//! case_a_list_in_as: E0080, "A layer has a word of its own", at "List<i64>))] // a layer"
//! case_a_null_in_as: E0080, "A layer has a word of its own", at "Nullable<i64>)] // a layer"
//! case_a_path_that_hides_its_null: E0271, "<Nullable<i64> as Shape>::Core == Nullable<i64>", at "named("
//! case_bytes_of_a_null: E0277, "cannot be read as bytes", at "Option<Vec<u8>>, // a layer more"
//! case_a_reference_of_another_type: E0277, "is not the key that this reference names", at "Pair))] // by a text"
//! case_half_a_key: E0277, "is not the key that this reference names", at "Pair))] // by one member of two"
//! case_nulls_on_never: E0080, "a member that is never null sorts no nulls", at "i64, // never null"
//! case_max_on_a_number: E0080, "`max` is for text and bytes", at "i64, // no text"
//! case_all_bits_on_a_u32: E0080, "`all_bits` is for a `u64`", at "u32, // no u64"
//! case_all_bits_on_a_composite: E0080, "`all_bits` is for a `u64`", at "Tie, // no number"
//! case_a_key_that_may_be_null: E0277, "is no key of `Unit`", at "key)] // of a null"
//! case_a_key_of_a_list: E0277, "is no scalar", at "key)] // of a list"
//! case_guarded_without_a_guard: E0277, "has no guard", at "guarded)] // by nobody"
//! case_a_table_without_a_key: "an entity names its key", at "Unit"
//! case_a_reference_by_too_few: E0080, "a reference names every part of its target's key", at "Triple, by(a, b))"
//! case_a_reference_by_too_many: E0609, "no field `3`", at "Triple, by(a, b, c, d))"
//! case_a_way_back_of_nobody: E0599, "NOBODY", at "NOBODY"
//! case_a_way_back_to_one: E0080, "back to one: mark the reference `unique`", at "Triple::UP, one)"
//! case_one_that_is_said_twice: "`one` is said twice, around the relation and behind it", at "one)))] // twice"
//! case_a_join_of_nobody: E0599, "NOBODY", at "nobody))"
//! case_a_join_of_two_types: E0308, "mismatched types", at "e))"
//! case_a_composite_of_another_context: E0277, "a relation would reach rows that need a guard this side cannot give", at "Issue, by(project_id, no)))] // by whom?"
//! case_a_whole_with_a_list: E0080, "a composite is compared as a whole, and one of its members cannot be", at "ops = equal"
//! case_a_range_of_two_types: E0308, "mismatched types", at "String, // no number"
//! case_a_whole_that_is_not_compared: E0277, "this type's operators do not include equality"
//! case_entity_non_allocator: E0277, "Allocator", at "allocator = A)] // entity non-alloc"
//! case_composite_non_allocator: E0277, "Allocator", at "allocator = A)] // composite non-alloc"
//! case_unique_on_opaque_composite: E0080, "a `unique` member must support equality"
//! case_handwritten_unique_on_opaque_member: E0080, "a `unique` member must support equality"
//! case_handwritten_key_wrong_kind: E0080, "a key part is of another kind than its member"
//! case_entity_written_raw_name: "a name does not begin with `r#`", at ""r#Issue""
//! case_entity_written_raw_was: "a name does not begin with `r#`", at ""r#Ticket""
//! case_composite_written_raw_name: "a name does not begin with `r#`", at ""r#Place""
//! case_composite_written_raw_was: "a name does not begin with `r#`", at ""r#Spot""
//! case_member_written_raw_name: "a name does not begin with `r#`", at ""r#title""
//! case_member_written_raw_was: "a name does not begin with `r#`", at ""r#old""
//! case_duplicate_unique: "`unique(email)` is there twice", at "unique(email))] // dup"
//! case_model_field_type_mismatch: E0308, "mismatched types"
//! case_model_references_on_single_field: E0308, "mismatched types"
//! case_model_reference_on_list_field: E0308, "mismatched types"
#![allow(unexpected_cfgs, dead_code)]

use cribble::{
  BadValue, Blob, Cell, Filter, Gate, GuardIn, Guarded, HoldsForm, LiftIn, Link, List, ListKind,
  Many, MemberMeta, Members, Memory, Meta, Nullable, Number, One, Path, PolicyWord, RawLink,
  Rejection, Row, Scalar, Set, Settings, Steps, ValueRef, Whole, check_row, kind, ops,
  path::{Hop, Maybe},
};
use cribble_testkit::memory::Metered;
use packvec::{Bytes, Utf8Bytes};
use std::{
  alloc::{Allocator, Global},
  collections::{BTreeSet, HashMap, HashSet},
  rc::Rc,
  sync::Arc,
};

mod foreign {
  #[derive(Clone, Copy, PartialEq)]
  pub struct Code(pub u16);
}

/// A foreign type, by a codec.
struct Coded;

impl Scalar for Coded {
  type Value = foreign::Code;
  type Kind = kind::Number;
  type Ops = ops::Equal;

  fn lower(v: &foreign::Code) -> Number<'_> {
    Number::int(v.0.into())
  }
}

impl<A> LiftIn<A> for Coded {
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<foreign::Code, BadValue> {
    u16::lift_in(v, alloc).map(foreign::Code)
  }
}

/// Whoever asks.
#[derive(Clone)]
struct Viewer {
  tenant: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct ProjectId(i64);

#[derive(cribble::Entity)]
#[cribble(guarded, was = "Board")]
#[cribble(backref(issues = Issue::PROJECT), backref(plan = Plan::PROJECT, one, restricted))]
struct Project {
  #[cribble(key)]
  id: ProjectId,
  /// What everybody calls it.
  name: String,
  #[cribble(restricted)]
  tenant: i64,
}

impl Guarded for Project {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Project::TENANT.eq(by.tenant)
  }
}

#[derive(cribble::Entity)]
#[cribble(guarded, closed)]
struct Plan {
  #[cribble(key, open)]
  id: i64,
  #[cribble(unique, ref(project = Project, open))]
  project_id: ProjectId,
}

/// A guard that asks the heap for nothing is one like any other.
impl GuardIn for Plan {
  type By = Viewer;

  fn guard_in<'m>(_: &Viewer, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    Plan::PROJECT.within(memory).is_found()
  }
}

#[expect(
  clippy::duplicated_attributes,
  reason = "two composite unique constraints share a member"
)]
#[derive(cribble::Entity)]
#[cribble(guarded, name = "issue", was = "ticket", was = "bug", revision = 3)]
#[cribble(
  key(project_id, no),
  unique(project_id, subject),
  unique(state, subject, no)
)]
#[cribble(ref(parent = Issue, by(project_id, parent_no)))]
#[cribble(backref(parts = Issue::PARENT), backref(tied = Issue::TIES.each(Tie::ISSUE)))]
#[cribble(join(plan = Plan, one, on(project_id = project_id)))]
#[cribble(join(beside = Issue, on(state = state, project_id = Issue::PROJECT_ID), open))]
struct Issue {
  #[cribble(ref(project = Project))]
  project_id: ProjectId,
  no: i64,
  parent_no: Option<i64>,
  #[cribble(name = "title", was = "name", was = "headline", open, max = 200)]
  #[cribble(nulls = last, client_nulls)]
  subject: Option<String>,
  state: String,
  ties: Vec<Tie>,
  #[cribble(ref(seen_in = Project))]
  seen: Vec<ProjectId>,
  #[cribble(skip)]
  is_open: bool,
}

impl Guarded for Issue {
  type By = Viewer;

  fn guard(_: &Viewer) -> Filter<Self> {
    Issue::PROJECT.is_found()
  }
}

// ---- composites

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = equal, context = Viewer, ref(issue = Issue, by(project_id, no)))]
#[cribble(join(plan = Plan, one, on(project_id = project_id)))]
struct Tie {
  project_id: ProjectId,
  no: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = ordered, range(start, end))]
struct Shift {
  start: i64,
  end: i64,
  #[cribble(derived(start, end))]
  hours: i64,
}

/// It holds itself, and nothing can be asked of it as a whole.
#[derive(Clone, Default, cribble::Composite)]
struct Deep {
  inner: Option<Box<Deep>>,
  notes: Vec<String>,
}

// ---- every layer

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Wide {
  #[cribble(key)]
  id: i64,
  text: Utf8Bytes,
  boxed: Box<str>,
  shared: Option<Rc<str>>,
  counted: Arc<i64>,
  list: Vec<Option<String>>,
  array: [i64; 2],
  slice: Box<[String]>,
  packed: packvec::VecN<i64, 32>,
  bytes: Bytes,
  set: BTreeSet<String>,
  hashed: Option<HashSet<i64>>,
  shift: Shift,
  shifts: Vec<Shift>,
  #[cribble(list(nullable(as = Whole<Shift>)))]
  gaps: Vec<Option<Shift>>,
  deep: Option<Box<Deep>>,
  #[cribble(bytes)]
  digest: [u8; 2],
  #[cribble(nullable(bytes))]
  seal: Option<Vec<u8>>,
  #[cribble(list(bytes))]
  seals: Vec<Box<[u8]>>,
  #[cribble(as = Coded)]
  code: foreign::Code,
  #[cribble(nullable(list(nullable(as = Coded))))]
  codes: Option<Vec<Option<foreign::Code>>>,
  #[cribble(as = Whole<Shift>)]
  named: Shift,
  #[cribble(skip)]
  cache: HashMap<String, i64>,
}

fn wide() -> Wide {
  let shift = Shift {
    start: 1,
    end: 3,
    hours: 2,
  };
  Wide {
    id: 7,
    text: "a".into(),
    boxed: "b".into(),
    shared: Some("c".into()),
    counted: Arc::new(8),
    list: vec![Some("d".into()), None],
    array: [1, 2],
    slice: Box::new(["e".into()]),
    packed: [3, 4, 5].into_iter().collect(),
    bytes: Bytes::from(&b"f"[..]),
    set: ["h".into(), "g".into()].into(),
    hashed: Some([9].into()),
    shift: shift.clone(),
    shifts: vec![shift.clone()],
    gaps: vec![Some(shift.clone()), None],
    deep: Some(Box::new(Deep {
      inner: Some(Box::default()),
      notes: vec!["i".into()],
    })),
    digest: *b"jk",
    seal: Some(b"l".to_vec()),
    seals: vec![(*b"m").into()],
    code: foreign::Code(10),
    codes: Some(vec![Some(foreign::Code(11)), None]),
    named: shift,
    cache: HashMap::new(),
  }
}

/// A cell, with all that is behind it.
fn shown(row: &dyn Row, n: u16, cell: Cell<'_>) -> String {
  match cell {
    Cell::Null => "null".into(),
    Cell::Value(ValueRef::Text(v)) => format!("{v:?}"),
    Cell::Value(ValueRef::Bytes(v)) => format!("b{:?}", v.escape_ascii().to_string()),
    Cell::Value(ValueRef::Number(v)) => v.integer().unwrap().to_string(),
    Cell::Value(v) => format!("{v:?}"),
    Cell::Row(inner) => {
      let members = (0..).map_while(|n| {
        let cell = inner.cell(n);
        let is_one = !matches!(cell, Cell::Null) || n < 2;
        is_one.then(|| shown(inner, n, cell))
      });
      format!("{{{}}}", members.collect::<Vec<_>>().join(", "))
    }
    Cell::List => {
      let mut all = vec![];
      let done = row.each(n, &mut |v| {
        all.push(shown(row, n, v));
        false
      });
      assert_eq!(done, Some(false));
      format!("[{}]", all.join(", "))
    }
    _ => "?".into(),
  }
}

#[test]
fn a_row_lends_every_layer() {
  let mut row = wide();
  assert_eq!(check_row(&row), Ok(()));
  let meta = Meta::of::<Wide>();
  let all = |row: &Wide| {
    let of = meta.members().iter().zip(0..);
    let of = of.map(|(m, n)| format!("{} {}", m.name(), shown(row, n, row.cell(n))));
    of.collect::<Vec<_>>()
  };
  assert_eq!(
    all(&row),
    [
      "id 7",
      "text \"a\"",
      "boxed \"b\"",
      "shared \"c\"",
      "counted 8",
      "list [\"d\", null]",
      "array [1, 2]",
      "slice [\"e\"]",
      "packed [3, 4, 5]",
      "bytes b\"f\"",
      "set [\"g\", \"h\"]",
      "hashed [9]",
      "shift {1, 3, 2}",
      "shifts [{1, 3, 2}]",
      "gaps [{1, 3, 2}, null]",
      "deep {{null, []}, [\"i\"]}",
      "digest b\"jk\"",
      "seal b\"l\"",
      "seals [b\"m\"]",
      "code 10",
      "codes [11, null]",
      "named {1, 3, 2}",
    ]
  );
  (row.shared, row.hashed, row.deep, row.seal, row.codes) = (None, None, None, None, None);
  assert_eq!(check_row(&row), Ok(()));
  let nulls: Vec<_> = all(&row)
    .into_iter()
    .filter(|m| m.ends_with("null"))
    .collect();
  assert_eq!(
    nulls,
    [
      "shared null",
      "hashed null",
      "deep null",
      "seal null",
      "codes null"
    ]
  );
  // what no member has, and what is no list
  assert!(matches!(row.cell(22), Cell::Null));
  assert_eq!(row.each(0, &mut |_| true), None);
  assert_eq!(row.each(11, &mut |_| true), None);
}

/// A path is as its field says, so that whoever reads the documentation of a constant can write it.
#[test]
fn a_constant_has_the_type_that_a_hand_would_write() {
  let _: Path<Wide, Utf8Bytes> = Wide::TEXT;
  let _: Path<Wide, String> = Wide::BOXED;
  let _: Path<Wide, String, Maybe> = Wide::SHARED;
  let _: Path<Wide, i64> = Wide::COUNTED;
  let _: Path<Wide, List<Nullable<String>>> = Wide::LIST;
  let _: Path<Wide, List<i64>> = Wide::ARRAY;
  let _: Path<Wide, List<i64>> = Wide::PACKED;
  let _: Path<Wide, Blob> = Wide::BYTES;
  let _: Path<Wide, Set<String>> = Wide::SET;
  let _: Path<Wide, Set<i64>, Maybe> = Wide::HASHED;
  let _: Path<Wide, Whole<Shift>> = Wide::SHIFT;
  let _: Path<Wide, Whole<Deep>, Maybe> = Wide::DEEP;
  let _: Path<Wide, Blob<[u8; 2]>> = Wide::DIGEST;
  let _: Path<Wide, Blob<Vec<u8>>, Maybe> = Wide::SEAL;
  let _: Path<Wide, List<Blob<Box<[u8]>>>> = Wide::SEALS;
  let _: Path<Wide, Coded> = Wide::CODE;
  let _: Path<Wide, List<Nullable<Coded>>, Maybe> = Wide::CODES;
  let _: Link<Project, Issue, Many> = Project::ISSUES;
  let _: Link<Project, Plan, One> = Project::PLAN;
  let _: Link<Issue, Project, One> = Issue::PROJECT;
  let _: Link<Issue, Issue, One> = Issue::PARENT;
  let _: Link<Issue, Issue, Many> = Issue::TIED;
  let _: Link<Issue, Project, Many> = Issue::SEEN_IN;
  let _: Link<Tie, Issue, One> = Tie::ISSUE;
  let _: Link<Tie, Plan, One> = Tie::PLAN;
}

/// What a type says of itself, a line for each part.
fn said<T: Members>() -> Vec<String> {
  let of = Meta::of::<T>();
  let mut all = vec![format!(
    "{} was {:?}, revision {}, guarded {}, closed {}",
    of.name(),
    of.was(),
    of.revision(),
    of.is_guarded(),
    format!("{:?}", T::PARTS).contains("closed: true"),
  )];
  let steps = |of: &Steps| {
    let hops: Vec<String> = of.iter().map(shown_hop).collect();
    hops.join(".")
  };
  let sets = |of: &[Steps]| of.iter().map(steps).collect::<Vec<_>>().join(", ");
  all.push(format!("key {}", sets(of.key())));
  all.extend(of.unique().iter().map(|of| format!("unique {}", sets(of))));
  for m in of.members() {
    let mut line = m.name().to_owned();
    let mut say = |said: bool, what: &dyn Fn() -> String| {
      if said {
        line.push_str(&format!(", {}", what()));
      }
    };
    say(!m.was().is_empty(), &|| format!("was {:?}", m.was()));
    say(m.policy() != PolicyWord::Unsaid, &|| {
      format!("{:?}", m.policy())
    });
    say(m.length().most().is_some(), &|| {
      format!("max {:?}", m.length().most())
    });
    say(m.nulls().is_some(), &|| format!("nulls {:?}", m.nulls()));
    say(m.has_client_nulls(), &|| "client's nulls".into());
    say(!m.derived().is_empty(), &|| {
      format!("derived {:?}", m.derived())
    });
    say(m.is_nullable(), &|| "null".into());
    say(m.list() != ListKind::No, &|| "many".into());
    all.push(line);
  }
  for r in of.relations() {
    all.push(relation(r, &steps));
  }
  all
}

/// A member by its number, and a relation by its own behind an `r`.
fn shown_hop(hop: Hop) -> String {
  match hop {
    Hop::Member(n) => n.to_string(),
    Hop::Relation(n) => format!("r{n}"),
  }
}

fn relation(r: &RawLink, steps: &dyn Fn(&Steps) -> String) -> String {
  let pairs = r.pairs().iter();
  let pairs = pairs.map(|p| format!("{} = {}", steps(&p.mine()), steps(&p.its())));
  format!(
    "{}: {}{}{}, {}{}",
    r.name(),
    if r.is_one() { "" } else { "many " },
    r.far().name(),
    if r.is_back() { " back" } else { "" },
    pairs.collect::<Vec<_>>().join(", "),
    if r.is_restricted() {
      ", restricted"
    } else {
      ""
    }
  )
}

/// One word on a member speaks for its value through every layer, and on a type for each member of
/// it.
#[test]
fn all_bits_are_said_through_every_layer() {
  #[derive(Clone, Copy, cribble::Scalar)]
  #[cribble(all_bits)]
  struct ContentHash(u64);

  #[derive(Clone, Copy, cribble::Scalar)]
  struct FileHash(ContentHash);

  #[derive(cribble::Composite)]
  struct Piece {
    #[cribble(all_bits)]
    hash: u64,
    size: u64,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct File {
    #[cribble(key)]
    id: u64,
    #[cribble(all_bits)]
    alone: u64,
    #[cribble(all_bits)]
    or_null: Option<Arc<u64>>,
    #[cribble(all_bits)]
    many: Vec<Option<u64>>,
    #[cribble(all_bits, nullable(as = u64))]
    by_a_word: Option<u64>,
    of_a_type: ContentHash,
    over_that_type: Option<Vec<FileHash>>,
    piece: Piece,
  }

  let said = |of: &Meta| -> Vec<&str> {
    let is_said = |m: &&MemberMeta| match m.holds().form() {
      HoldsForm::Integer(of) => of.uses_all_bits(),
      _ => false,
    };
    of.members()
      .iter()
      .filter(is_said)
      .map(MemberMeta::name)
      .collect()
  };
  let all = [
    "alone",
    "or_null",
    "many",
    "by_a_word",
    "of_a_type",
    "over_that_type",
  ];
  assert_eq!(said(Meta::of::<File>()), all);
  assert_eq!(said(Meta::of::<Piece>()), ["hash"]);
}

#[test]
fn a_type_says_what_its_words_say() {
  assert_eq!(
    said::<Project>(),
    [
      "Project was [\"Board\"], revision 0, guarded true, closed false",
      "key 0",
      "id",
      "name",
      "tenant, Restricted",
      "issues: many issue back, 0 = 0",
      "plan: Plan back, 1 = 0, restricted",
    ]
  );
  assert_eq!(
    said::<Plan>(),
    [
      "Plan was [], revision 0, guarded true, closed true",
      "key 0",
      "unique 1",
      "id, Open",
      "project_id",
      "project: Project, 1 = 0",
    ]
  );
  assert_eq!(
    said::<Issue>(),
    [
      "issue was [\"ticket\", \"bug\"], revision 3, guarded true, closed false",
      "key 0, 1",
      "unique 0, 3",
      "unique 4, 3, 1",
      "project_id",
      "no",
      "parent_no, null",
      "title, was [\"name\", \"headline\"], Open, max Some(200), nulls Some(Last), client's nulls, null",
      "state",
      "ties, many",
      "seen, many",
      "project: Project, 0 = 0",
      "seen_in: many Project,  = 0",
      "parent: issue, 0 = 0, 2 = 1",
      "parts: many issue back, 0 = 0, 2 = 1",
      "tied: many issue back, 0 = 0, 1 = 1",
      "plan: Plan, 0 = 1, restricted",
      "beside: many issue, 4 = 4, 0 = 0",
    ]
  );
  assert_eq!(
    said::<Tie>(),
    [
      "Tie was [], revision 0, guarded false, closed false",
      "key ",
      "project_id",
      "no, null",
      "issue: issue, 0 = 0, 1 = 1",
      "plan: Plan, 0 = 1, restricted",
    ]
  );
  assert_eq!(
    said::<Shift>(),
    [
      "Shift was [], revision 0, guarded false, closed false",
      "key ",
      "start",
      "end",
      "hours, derived [0, 1]",
    ]
  );
}

#[test]
fn a_filter_goes_through_what_was_derived() {
  let by = Viewer { tenant: 1 };
  let guard = Project::guard(&by);
  let all = [
    Issue::PROJECT.is(Project::NAME.starts_with("a").and(guard)),
    Issue::PARENT.then(Issue::SUBJECT).is_null(),
    Issue::PARTS.any(Issue::NO.gt(3)),
    Issue::TIES.any(Tie::ISSUE.is(Issue::STATE.eq("open".into()))),
    Issue::TIES.any(Tie::PLAN.is_found()),
    Issue::TIED.is_empty(),
    Issue::SEEN_IN.count().ge(2),
    Issue::SEEN.has(ProjectId(3)),
    Issue::PLAN.is(Plan::ID.eq(1)),
  ];
  let always = Filter::<Issue>::always();
  assert!(
    all
      .iter()
      .all(|f| format!("{f:?}") != format!("{always:?}"))
  );
  let during = Wide::SHIFT
    .overlaps(1..3)
    .and(Wide::SHIFT.then(Shift::HOURS).lt(4));
  let notes = Wide::DEEP.then(Deep::INNER).then(Deep::NOTES);
  let _ = during.and(notes.any(notes.item().contains("a")));
}

// ---- a key that is a composite

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, cribble::Composite)]
#[cribble(ops = ordered)]
struct Place {
  site: i64,
  no: i64,
}

/// Its members are called like constants of cribble's own traits, and each shape that can hold a key
/// holds one.
#[derive(cribble::Entity)]
#[cribble(unguarded, backref(one(last = Room::NEXT)))]
struct Room {
  #[cribble(key)]
  key: Place,
  unique: i64,
  parts: String,
  #[cribble(unique, ref(next = Room))]
  next_key: Option<Place>,
  #[cribble(ref(near = Room))]
  near_keys: Option<Vec<Place>>,
  #[cribble(ref(far = Room))]
  far_keys: BTreeSet<Place>,
}

#[test]
fn a_key_may_be_a_composite() {
  let at = Place { site: 1, no: 2 };
  let room = Room {
    key: at,
    unique: 3,
    parts: "a".into(),
    next_key: Some(at),
    near_keys: Some(vec![at]),
    far_keys: [at].into(),
  };
  assert_eq!(check_row(&room), Ok(()));
  assert_eq!(
    said::<Room>()[1..],
    [
      "key 0",
      "unique 3",
      "key",
      "unique",
      "parts",
      "next_key, null",
      "near_keys, null, many",
      "far_keys, many",
      "next: Room, 3 = 0",
      "near: many Room,  = 0",
      "far: many Room,  = 0",
      "last: Room back, 3 = 0",
    ]
  );
  let far = Room::FAR.any(Room::KEY.then(Place::SITE).eq(1));
  let near = Room::NEAR.any(Room::UNIQUE.gt(1).and(far));
  let _: Filter<Room> = Room::KEY.eq(at).or(near.and(Room::PARTS.contains("a")));
  let _: Link<Room, Room, One> = Room::LAST;
}

// ---- a row in the memory of its caller

/// Its constants stand once, at the default.
#[derive(cribble::Entity)]
#[cribble(unguarded, allocator = A, unique(label))]
struct Lane<A: Allocator + 'static = Global> {
  #[cribble(key)]
  id: i64,
  label: Utf8Bytes<A>,
  #[cribble(nullable(bytes))]
  seal: Option<Vec<u8, A>>,
  codes: packvec::VecN<i64, 32, A>,
  mark: Mark<A>,
  marks: Vec<Mark<A>, A>,
}

#[derive(cribble::Composite)]
#[cribble(allocator = A)]
struct Mark<A: Allocator + 'static = Global> {
  text: Utf8Bytes<A>,
}

#[test]
fn a_row_over_an_allocator_is_lent_from_its_memory() {
  let memory: &'static Metered = Box::leak(Box::new(Metered::granting_all()));
  let long = "a label that does not lie in the handle";
  let text = || <Utf8Bytes<&Metered>>::lift_in(ValueRef::Text(long), &memory).unwrap();
  let mut marks = Vec::new_in(memory);
  marks.push(Mark { text: text() });
  let codes = packvec::Vec::try_copy_from_slice_in(&[1, 2, 3], memory).unwrap();
  let mut seal = Vec::new_in(memory);
  seal.push(b's');
  let row = Lane {
    id: 1,
    label: text(),
    seal: Some(seal),
    codes,
    mark: Mark { text: text() },
    marks,
  };
  assert_eq!(check_row(&row), Ok(()));
  assert!(matches!(row.cell(1), Cell::Value(ValueRef::Text(v)) if v == long));
  let _: Path<Lane, Utf8Bytes> = Lane::LABEL;
  let _: Path<Lane, List<Whole<Mark>>> = Lane::MARKS;
  let _ = Lane::LABEL.borrowed().eq(long);
}

// ---- a context that stays on its thread

/// Every query of a request shares the list.
#[derive(Clone)]
struct Local {
  teams: Rc<[i64]>,
}

#[derive(cribble::Entity)]
#[cribble(guarded)]
struct Team {
  #[cribble(key)]
  id: i64,
}

impl Guarded for Team {
  type By = Local;

  fn guard(by: &Local) -> Filter<Self> {
    Team::ID.is_in(by.teams.iter().copied())
  }
}

#[derive(cribble::Composite)]
#[cribble(context = Local)]
struct Owner {
  #[cribble(ref(team = Team))]
  team_id: i64,
}

#[derive(cribble::Entity)]
#[cribble(guarded)]
struct Task {
  #[cribble(key)]
  id: i64,
  owner: Owner,
}

impl Guarded for Task {
  type By = Local;

  fn guard(by: &Local) -> Filter<Self> {
    let team = Task::OWNER.then(Owner::TEAM_ID);
    team.is_in(by.teams.iter().copied())
  }
}

#[test]
fn a_context_may_hold_what_stays_on_its_thread() -> Result<(), Rejection> {
  let by = Local {
    teams: [3, 5].into(),
  };
  let settings = Settings::new();
  let asked = Task::OWNER.to(Owner::TEAM).is(Team::ID.gt(1));
  let query = Gate::untrusted(&settings).check(asked)?.guard(&by)?;
  assert!(query.entities().map(Meta::name).eq(["Task", "Team"]));
  assert_eq!(Rc::strong_count(&by.teams), 2);
  Ok(())
}

// ---- how a type may stand in its crate

mod kept {
  pub use cribble as inner;
}

/// Constants of a type of their own, cribble under another name, and names that Rust keeps.
#[derive(kept::inner::Entity)]
#[cribble(unguarded, fields, crate = crate::kept::inner)]
#[cribble(backref(all = Leaf, by(LeafFields::BRANCH)), join(near = Leaf, on(r#type = LeafFields::NAME)))]
pub struct Branch {
  #[cribble(key)]
  id: i64,
  r#type: String,
  /// The path is no old one, though the field is.
  #[deprecated]
  old: Option<i64>,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, fields, backref(twins = Self, by(LeafFields::TWIN)))]
struct Leaf {
  #[cribble(key)]
  id: i64,
  #[cribble(ref(branch = Branch))]
  branch_id: i64,
  #[cribble(ref(twin = Self))]
  twin_id: i64,
  name: String,
}

/// Its fields name it too, and its constants stand on another type.
#[derive(Clone, cribble::Composite)]
#[cribble(fields)]
struct Tree {
  name: String,
  parts: Vec<Self>,
  next: Option<Box<Self>>,
}

macro_rules! entity {
  ($name:ident { $($field:ident: $of:ty),* }) => {
    #[derive(cribble::Entity)]
    #[cribble(unguarded, key(id))]
    struct $name { id: i64, $($field: $of),* }
  };
}

entity!(Made { title: Option<String>, shift: Shift });

#[test]
fn a_type_may_stand_anywhere() {
  assert_eq!(Meta::of::<Branch>().members()[1].name(), "type");
  let _ = BranchFields::ALL.any(LeafFields::NAME.eq("a".into()));
  let _ = BranchFields::TYPE.contains("a");
  let _ = LeafFields::TWIN.is(LeafFields::TWINS.any(LeafFields::ID.eq(1)));
  let tree = |parts, next| Tree {
    name: "a".into(),
    parts,
    next,
  };
  let next = Some(Box::new(tree(vec![], None)));
  assert_eq!(check_row(&tree(vec![tree(vec![], None)], next)), Ok(()));
  let _ = TreeFields::PARTS.any(TreeFields::NEXT.then(TreeFields::NAME).contains("a"));
  assert_eq!(Meta::of::<Made>().members().len(), 3);
  let _ = Made::TITLE
    .is_null()
    .and(Made::SHIFT.then(Shift::START).eq(1));

  /// Inside a function, over a type that stands there too.
  #[derive(cribble::Composite)]
  struct Inner {
    at: Here,
  }

  #[derive(cribble::Scalar)]
  struct Here(i64);

  assert_eq!(check_row(&Inner { at: Here(1) }), Ok(()));
}

// ---- what must not compile

#[cfg(not(any(
  case_a_key_that_may_be_null,
  case_a_key_of_a_list,
  case_guarded_without_a_guard,
  case_a_table_without_a_key
)))]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Unit {
  #[cribble(key)]
  id: i64,
  #[cfg(case_a_map)]
  x: HashMap<String, i64>, // no word
  #[cfg(case_a_scalar_in_a_box)]
  x: Box<ProjectId>, // no word
  #[cfg(case_a_list_of_lists)]
  x: Vec<BTreeSet<i64>>, // a list of sets
  #[cfg(case_a_null_in_a_null)]
  x: Option<Option<i64>>, // of nulls
  #[cfg(case_a_list_that_is_none)]
  #[cribble(list(as = Coded))]
  x: Option<Vec<foreign::Code>>, // no list
  #[cfg(case_a_set_that_is_a_list)]
  #[cribble(set(as = Coded))]
  x: Vec<foreign::Code>, // no set
  #[cfg(case_a_word_too_few)]
  #[cribble(as = Coded)]
  x: Vec<foreign::Code>, // no value
  #[cfg(case_a_word_too_many)]
  #[cribble(list(nullable(as = Coded)))]
  x: Vec<foreign::Code>, // never null
  #[cfg(case_text_as_a_list)]
  #[cribble(list(as = u8))]
  x: String, // no list
  #[cfg(case_a_list_in_as)]
  #[cribble(nullable(as = List<i64>))] // a layer
  x: Option<Vec<i64>>,
  #[cfg(case_a_null_in_as)]
  #[cribble(as = Nullable<i64>)] // a layer
  x: Option<i64>,
  #[cfg(case_bytes_of_a_null)]
  #[cribble(bytes)]
  x: Option<Vec<u8>>, // a layer more
  #[cfg(case_a_reference_of_another_type)]
  #[cribble(ref(pair = Pair))] // by a text
  x: String,
  #[cfg(case_half_a_key)]
  #[cribble(ref(pair = Pair))] // by one member of two
  x: i64,
  #[cfg(case_nulls_on_never)]
  #[cribble(nulls = last)]
  x: i64, // never null
  #[cfg(case_max_on_a_number)]
  #[cribble(max = 3)]
  x: i64, // no text
  #[cfg(case_all_bits_on_a_u32)]
  #[cribble(all_bits)]
  x: u32, // no u64
  #[cfg(case_all_bits_on_a_composite)]
  #[cribble(all_bits)]
  x: Tie, // no number
}

/// The same by hand: a path to a member that may be null says so in its third place.
const _: MemberMeta = {
  let of: Path<Unit, i64, Maybe> = Path::new(1);
  #[cfg(case_a_path_that_hides_its_null)]
  let of: Path<Unit, Nullable<i64>> = Path::new(1);
  of.named("x")
};

#[derive(cribble::Entity)]
#[cribble(unguarded, key(a, b))]
struct Pair {
  a: i64,
  b: i64,
}

#[cfg(any(case_a_key_that_may_be_null, case_a_key_of_a_list))]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Unit {
  #[cfg(case_a_key_that_may_be_null)]
  #[cribble(key)] // of a null
  id: Option<i64>,
  #[cfg(case_a_key_of_a_list)]
  #[cribble(key)] // of a list
  id: Vec<i64>,
}

#[cfg(case_guarded_without_a_guard)]
#[derive(cribble::Entity)]
#[cribble(guarded)] // by nobody
struct Unit {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_a_table_without_a_key)]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Unit {
  id: i64,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, key(a, b, c))]
#[cfg_attr(case_a_reference_by_too_few, cribble(ref(x = Triple, by(a, b))))] // of three
#[cfg_attr(case_a_reference_by_too_many, cribble(ref(x = Triple, by(a, b, c, d))))] // of three
#[cfg_attr(case_a_way_back_of_nobody, cribble(backref(x = Triple::NOBODY)))]
#[cfg_attr(case_a_way_back_to_one, cribble(ref(up = Triple, by(a, b, d)), backref(x = Triple::UP, one)))]
#[cfg_attr(case_one_that_is_said_twice, cribble(backref(one(x = Triple::UP), one)))] // twice
#[cfg_attr(case_a_join_of_nobody, cribble(join(x = Triple, on(a = nobody))))]
#[cfg_attr(case_a_join_of_two_types, cribble(join(x = Triple, on(a = e))))]
struct Triple {
  a: i64,
  b: i64,
  c: i64,
  d: i64,
  e: String,
}

#[cfg(case_a_composite_of_another_context)]
#[derive(cribble::Composite)]
#[cribble(ref(issue = Issue, by(project_id, no)))] // by whom?
struct Elsewhere {
  project_id: ProjectId,
  no: i64,
}

#[cfg(case_a_whole_with_a_list)]
#[derive(cribble::Composite)]
#[cribble(ops = equal)]
struct Elsewhere {
  many: Vec<i64>,
}

#[cfg(case_a_range_of_two_types)]
#[derive(cribble::Composite)]
#[cribble(range(start, end))]
struct Elsewhere {
  start: i64,
  end: String, // no number
}

#[cfg(case_a_whole_that_is_not_compared)]
fn of_a_whole() -> Filter<Wide> {
  Wide::DEEP.eq(Deep::default())
}

#[test]
fn self_bounded_composite_works_inside_box() {
  trait Tagged {}

  #[derive(cribble::Composite)]
  struct SelfPoint
  where
    Self: Tagged,
  {
    x: i64,
  }

  impl Tagged for SelfPoint {}

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct PointHolder {
    #[cribble(key)]
    id: i64,
    point: Box<SelfPoint>,
  }

  let row = PointHolder {
    id: 1,
    point: Box::new(SelfPoint { x: 42 }),
  };
  assert_eq!(check_row(&row), Ok(()));
}

#[test]
fn model_codegen_checks_field_types_and_relation_cardinality() {
  use cribble_codegen::members;
  use cribble_model::{
    Guarding, Member, Model, Options, ReferenceTie, ReferencesTie, Relation, Tie,
  };
  use proc_macro2::TokenStream;

  let book = Model::entity("Book", "rows", &["id"], Guarding::Unguarded)
    .with_members(vec![Member::new("id", "i64")]);
  let emitted = TokenStream::from(members(&book, &Options::new()).unwrap()).to_string();
  assert!(
    emitted.contains("natural :: < i64 > (& self . id)"),
    "{emitted}"
  );
  assert!(
    emitted.contains("natural_each :: < i64 > (& self . id , __f)"),
    "{emitted}"
  );

  let rel_many = Model::entity("Order", "rows", &["id"], Guarding::Unguarded)
    .with_members(vec![
      Member::new("id", "i64"),
      Member::new("owner_id", "i64"),
    ])
    .with_relations(vec![Relation::new(
      "owners",
      "User",
      "rows::User",
      Tie::References(ReferencesTie::new("owner_id")),
    )]);
  let emitted_many = TokenStream::from(members(&rel_many, &Options::new()).unwrap()).to_string();
  assert!(
    emitted_many
      .contains("Link < rows :: Order , rows :: User , :: cribble :: __private :: Many >"),
    "{emitted_many}"
  );

  let rel_one = Model::entity("Order", "rows", &["id"], Guarding::Unguarded)
    .with_members(vec![
      Member::new("id", "i64"),
      Member::new("owner_ids", "Vec<i64>"),
    ])
    .with_relations(vec![Relation::new(
      "owner",
      "User",
      "rows::User",
      Tie::Reference(ReferenceTie::new(vec!["owner_ids".into()])),
    )]);
  let emitted_one = TokenStream::from(members(&rel_one, &Options::new()).unwrap()).to_string();
  assert!(
    emitted_one.contains("Link < rows :: Order , rows :: User , :: cribble :: __private :: One >"),
    "{emitted_one}"
  );
}

#[cfg(case_entity_non_allocator)]
#[derive(cribble::Entity)]
#[cribble(unguarded, allocator = A)] // entity non-alloc
struct BadEntityAlloc<A = Global> {
  #[cribble(key)]
  id: i64,
  #[cribble(skip)]
  _alloc: std::marker::PhantomData<A>,
}

#[cfg(case_composite_non_allocator)]
#[derive(cribble::Composite)]
#[cribble(allocator = A)] // composite non-alloc
struct BadCompositeAlloc<A = Global> {
  x: i64,
  #[cribble(skip)]
  _alloc: std::marker::PhantomData<A>,
}

#[cfg(case_unique_on_opaque_composite)]
mod opaque_unique {
  #[derive(cribble::Composite)]
  struct OpaqueAddress {
    postcode: i64,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct House {
    #[cribble(key)]
    id: i64,
    #[cribble(unique)]
    address: OpaqueAddress,
  }
}

#[cfg(case_handwritten_unique_on_opaque_member)]
mod handwritten_opaque_unique {
  use cribble::{
    Cell, Composite, Entity, Members, Meta, Number, Parts, Path, Row, Steps, Whole,
    guard::{Anywhere, Ready},
    ops,
  };

  struct OpaqueBlob {
    n: i64,
  }

  impl OpaqueBlob {
    const N: Path<Self, i64> = Path::new(0);
  }

  impl Row for OpaqueBlob {
    type Of = Self;

    fn cell(&self, member: u16) -> Cell<'_> {
      match member {
        0 => Cell::Value(Number::int(self.n.into()).into()),
        _ => Cell::Null,
      }
    }

    fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
      None
    }
  }

  impl Members for OpaqueBlob {
    type Guarding = Anywhere;
    const PARTS: Parts = Parts::new("OpaqueBlob", &[Self::N.named("n")], &[]);
  }

  impl Composite for OpaqueBlob {
    type Ops = ops::Opaque;
  }

  struct ManualHouse {
    id: i64,
    blob: OpaqueBlob,
  }

  impl ManualHouse {
    const ID: Path<Self, i64> = Path::new(0);
    const BLOB: Path<Self, Whole<OpaqueBlob>> = Path::new(1);
  }

  impl Row for ManualHouse {
    type Of = Self;

    fn cell(&self, member: u16) -> Cell<'_> {
      match member {
        0 => Cell::Value(Number::int(self.id.into()).into()),
        1 => Cell::Row(&self.blob),
        _ => Cell::Null,
      }
    }

    fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
      None
    }
  }

  impl Members for ManualHouse {
    type Guarding = Ready;
    const PARTS: Parts = Parts::new(
      "ManualHouse",
      &[Self::ID.named("id"), Self::BLOB.named("blob")],
      &[],
    );
  }

  impl Entity for ManualHouse {
    type Key = i64;
    type KeyPaths = (Path<Self, i64>,);
    const KEY: Self::KeyPaths = (Self::ID,);
    const UNIQUE: &'static [&'static [Steps]] = &[&[Self::BLOB.steps()]];
  }

  const _: &'static Meta = Meta::of::<ManualHouse>();
}

#[cfg(case_handwritten_key_wrong_kind)]
mod handwritten_key_wrong_kind {
  use cribble::{Cell, Entity, Members, Meta, Number, Parts, Path, Row, guard::Ready};

  struct MismatchedKey {
    id: i64,
  }

  impl Row for MismatchedKey {
    type Of = Self;

    fn cell(&self, member: u16) -> Cell<'_> {
      match member {
        0 => Cell::Value(Number::int(self.id.into()).into()),
        _ => Cell::Null,
      }
    }

    fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
      None
    }
  }

  impl Members for MismatchedKey {
    type Guarding = Ready;
    const PARTS: Parts = Parts::new(
      "MismatchedKey",
      &[Path::<Self, i64>::new(0).named("id")],
      &[],
    );
  }

  impl Entity for MismatchedKey {
    type Key = String;
    type KeyPaths = (Path<Self, String>,);
    const KEY: Self::KeyPaths = (Path::<Self, String>::new(0),);
  }

  const _: &'static Meta = Meta::of::<MismatchedKey>();
}

#[cfg(case_duplicate_unique)]
#[derive(cribble::Entity)]
#[cribble(unguarded, unique(email), unique(email))] // dup
struct DupUnique {
  #[cribble(key)]
  id: i64,
  email: String,
}

#[cfg(case_model_field_type_mismatch)]
mod model_field_mismatch {
  struct Book {
    id: String,
  }

  const _: () = {
    impl ::cribble::Row for Book {
      type Of = Book;

      fn cell(&self, __member: u16) -> ::cribble::Cell<'_> {
        match __member {
          0 => ::cribble::layers::natural::<i64>(&self.id),
          _ => ::cribble::Cell::Null,
        }
      }

      fn each(
        &self,
        __member: u16,
        __f: &mut dyn ::core::ops::FnMut(::cribble::Cell<'_>) -> bool,
      ) -> ::core::option::Option<bool> {
        match __member {
          0 => ::cribble::layers::natural_each::<i64>(&self.id, __f),
          _ => ::core::option::Option::None,
        }
      }
    }
  };
}

#[cfg(case_model_references_on_single_field)]
mod model_references_single {
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct User {
    #[cribble(key)]
    id: i64,
  }

  struct Order {
    id: i64,
    owner_id: i64,
  }

  impl Order {
    const OWNER_ID: ::cribble::PathTo<Order, i64> = ::cribble::Path::new(1);
    const OWNERS: ::cribble::Link<Order, User, ::cribble::Many> =
      ::cribble::layers::held(0, "owners", Self::OWNER_ID);
  }
}

#[cfg(case_model_reference_on_list_field)]
mod model_reference_list {
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct User {
    #[cribble(key)]
    id: i64,
  }

  struct Order {
    id: i64,
    owner_ids: Vec<i64>,
  }

  impl Order {
    const OWNER_IDS: ::cribble::PathTo<Order, Vec<i64>> = ::cribble::Path::new(1);
    const OWNER: ::cribble::Link<Order, User, ::cribble::One> =
      ::cribble::layers::held(0, "owner", Self::OWNER_IDS);
  }
}

#[test]
fn self_in_const_args_array_lengths_fn_ptrs_and_unsized_allocator() {
  use std::marker::PhantomData;

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  struct Digest<const N: usize>(#[cribble(bytes)] [u8; N]);

  #[derive(cribble::Entity)]
  #[cribble(unguarded, fields)]
  struct Packet
  where
    fn(&Self): Copy,
  {
    #[cribble(key)]
    id: i64,
    #[cribble(bytes)]
    payload: [u8; Self::WIDTH],
    digest: Digest<{ Self::WIDTH }>,
  }

  impl Packet {
    const WIDTH: usize = 4;
  }

  let packet = Packet {
    id: 1,
    payload: [1, 2, 3, 4],
    digest: Digest([5, 6, 7, 8]),
  };
  assert_eq!(check_row(&packet), Ok(()));
  let _ = PacketFields::PAYLOAD;
  let _ = PacketFields::DIGEST;

  trait Accept<F> {}
  impl<T, F> Accept<F> for T {}

  #[derive(cribble::Entity)]
  #[cribble(unguarded, fields, allocator = A)]
  struct GenericPacket<A = Global>
  where
    fn(&Self): Copy,
    A: Allocator + Accept<fn(&A) -> &A>,
  {
    #[cribble(key)]
    id: i64,
    #[cribble(skip)]
    alloc: PhantomData<A>,
  }

  let gpacket = GenericPacket::<Global> {
    id: 2,
    alloc: PhantomData,
  };
  assert_eq!(check_row(&gpacket), Ok(()));
  let _ = GenericPacketFields::ID;

  #[derive(cribble::Entity)]
  #[cribble(unguarded, allocator = A)]
  struct UnsizedAllocRecord<A: Allocator + ?Sized = Global> {
    #[cribble(key)]
    id: i64,
    #[cribble(skip)]
    alloc: PhantomData<A>,
  }

  let rec = UnsizedAllocRecord::<Global> {
    id: 7,
    alloc: PhantomData,
  };
  assert_eq!(check_row(&rec), Ok(()));
  let dyn_rec: UnsizedAllocRecord<dyn Allocator> = UnsizedAllocRecord {
    id: 8,
    alloc: PhantomData,
  };
  assert_eq!(check_row(&dyn_rec), Ok(()));

  #[derive(cribble::Composite)]
  #[cribble(allocator = A)]
  struct UnsizedAllocPart<A: Allocator + ?Sized = Global>
  where
    fn(&Self): Copy,
  {
    x: i64,
    #[cribble(skip)]
    alloc: PhantomData<A>,
  }

  let part = UnsizedAllocPart::<Global> {
    x: 3,
    alloc: PhantomData,
  };
  assert_eq!(check_row(&part), Ok(()));
  let dyn_part: UnsizedAllocPart<dyn Allocator> = UnsizedAllocPart {
    x: 4,
    alloc: PhantomData,
  };
  assert_eq!(check_row(&dyn_part), Ok(()));
}

#[cfg(case_entity_written_raw_name)]
#[derive(cribble::Entity)]
#[cribble(unguarded, name = "r#Issue")]
struct RawNamedEntity {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_entity_written_raw_was)]
#[derive(cribble::Entity)]
#[cribble(unguarded, was = "r#Ticket")]
struct RawWasEntity {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_composite_written_raw_name)]
#[derive(cribble::Composite)]
#[cribble(name = "r#Place")]
struct RawNamedComposite {
  x: i64,
}

#[cfg(case_composite_written_raw_was)]
#[derive(cribble::Composite)]
#[cribble(was = "r#Spot")]
struct RawWasComposite {
  x: i64,
}

#[cfg(case_member_written_raw_name)]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct RawNamedMember {
  #[cribble(key, name = "r#title")]
  id: i64,
}

#[cfg(case_member_written_raw_was)]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct RawWasMember {
  #[cribble(key)]
  id: i64,
  #[cribble(was = "r#old")]
  title: String,
}
