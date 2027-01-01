use super::*;
use crate::{Sqlite, Storage, Table, samples::*};
use cribble::{
  Gate, Holds, LiftIn, Number, Rejection, Request, Scalar, Settings, ValueRef, kind, ops,
};
use std::{
  alloc::Global,
  format,
  string::{String, ToString},
};

/// Flags for which an integer of SQLite's has no room.
struct Wide(u128);

impl Scalar for Wide {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Flags;

  const HOLDS: Holds = Holds::unsigned(128);

  fn lower(v: &Self) -> Number<'_> {
    Number::int(v.0 as i128)
  }
}

impl<A> LiftIn<A> for Wide {
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<Self, cribble::BadValue> {
    u128::lift_in(v, alloc).map(Self)
  }
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Door {
  #[cribble(key)]
  id: i64,
  keys: Wide,
}

const DOORS: Name<Door> = Name::new("door");

/// What a gate with the profile of that table refuses of a request, and why.
fn ask<E: Entity>(
  tables: &Tables<Sqlite>,
  table: Name<E>,
  asked: impl Into<Request<E>>,
) -> Option<(String, Reason)> {
  let (settings, profile) = (Settings::new(), tables.profile(table).unwrap());
  let gate = Gate::trusted(&settings).with_profile(&profile);
  match gate.check(asked) {
    Ok(_) => None,
    Err(Rejection::Unanswered(why)) => {
      Some((format!("{} on {}", why.usage(), why.field()), why.reason()))
    }
    Err(why) => panic!("{why}"),
  }
}

fn refused(asked: Option<(String, Reason)>, what: &str, why: Reason) {
  assert_eq!(asked, Some((what.to_string(), why)))
}

/// Every question on a row's own members, in each form that a type has by itself.
#[test]
fn what_a_row_tells() {
  let tables = all(Global).build().unwrap();
  let text = |text: &str| String::from(text);
  let (city, spot) = (Issue::HOME.then(Home::CITY), Issue::HOME.then(Home::SPOT));
  for question in [
    Issue::TITLE.eq(text("a")),
    Issue::TITLE.is_in([text("a"), text("b")]),
    Issue::TITLE.lt(text("a")),
    Issue::TITLE.starts_with("a"),
    Issue::TITLE.ends_with("a"),
    Issue::TITLE.contains("a"),
    Issue::TITLE.is_null(),
    Issue::TITLE.ascii_ci().eq(text("a")),
    Issue::TITLE.ascii_ci().starts_with("a"),
    Issue::TITLE.ascii_ci().ends_with("a"),
    Issue::TITLE.ascii_ci().contains("a"),
    Issue::NO.gt(1),
    Issue::STATE.eq(State::Done),
    Issue::BUDGET.ge(Cents(5)),
    Issue::HASH.lt(5),
    Issue::SEEN.gt(At(5)),
    Issue::PROJECT_ID.eq(ProjectId(1)),
    city.contains("a"),
    spot.then(Spot::X).lt(0.5),
    // a column tells the first, and the others are null where each of their columns is
    Issue::PHONES.is_null(),
    Issue::HOME.is_null(),
    spot.is_null(),
  ] {
    assert_eq!(ask(&tables, ISSUES, question.clone()), None);
    assert_eq!(ask(&tables, ISSUES, !question), None)
  }
  for question in [
    HTTPLogLine::OK.eq(true),
    HTTPLogLine::TOOK.lt(0.5),
    HTTPLogLine::LETTER.eq('a'),
    HTTPLogLine::RIGHTS.has_all(Rights(1)),
    HTTPLogLine::RIGHTS.has_any(Rights(3)),
    HTTPLogLine::SIZE.ge(-1),
    HTTPLogLine::BODY.is_null(),
    HTTPLogLine::SHIFT.then(Shift::HOURS).lt(8),
  ] {
    assert_eq!(ask(&tables, LOG, question.clone()), None);
    assert_eq!(ask(&tables, LOG, !question), None)
  }
  let list = Request::list().order([
    Issue::BUDGET.desc(),
    Issue::HASH.asc(),
    Issue::SEEN.asc(),
    city.asc(),
  ]);
  assert_eq!(ask(&tables, ISSUES, list), None);
  assert_eq!(
    ask(&tables, ISSUES, Request::by_id(&(ProjectId(1), 2))),
    None
  )
}

/// What a form does not answer, and what a mapping lacks.
#[test]
fn what_a_column_does_not_tell() {
  let doors = Table::new(DOORS);
  let log = Table::new(LOG)
    .stored(HTTPLogLine::SIZE, Storage::TextNumber)
    .lacks(HTTPLogLine::OK)
    .lacks(HTTPLogLine::SHIFT);
  let tables = Tables::builder(Sqlite).with(doors).with(log);
  let tables = tables.build().unwrap();

  // `&` takes an integer
  let keys = Door::KEYS;
  for question in [keys.has_all(Wide(1)), !keys.has_any(Wide(1))] {
    let asked = ask(&tables, DOORS, question);
    refused(asked, "a test on bits on Door.keys", Reason::Width)
  }
  assert_eq!(ask(&tables, DOORS, keys.eq(Wide(1))), None);
  let doors = Table::new(DOORS).stored(keys, Storage::I64);
  let narrow = Tables::builder(Sqlite).with(doors).build().unwrap();
  assert_eq!(ask(&narrow, DOORS, keys.has_all(Wide(1))), None);

  // the texts of numbers lie in no order of theirs
  let size = HTTPLogLine::SIZE;
  let some = size.is_in([5, 7]);
  for question in [size.eq(5), !size.eq(5), some.clone(), !some] {
    assert_eq!(ask(&tables, LOG, question), None)
  }
  for question in [size.lt(5), !size.ge(5)] {
    let asked = ask(&tables, LOG, question);
    refused(asked, "a range on HTTPLogLine.size", Reason::Order)
  }
  let asked = ask(&tables, LOG, Request::list().order([size.asc()]));
  refused(asked, "a sort on HTTPLogLine.size", Reason::Order);

  let (ok, shift) = (HTTPLogLine::OK, HTTPLogLine::SHIFT);
  let start = shift.then(Shift::START);
  for (question, what) in [
    (ok.eq(true), "equality on HTTPLogLine.ok"),
    (start.lt(5), "a range on HTTPLogLine.shift.start"),
  ] {
    refused(ask(&tables, LOG, question), what, Reason::Unmapped)
  }
}

/// What lies in the rows of another table, beside what the mapping lacks of that sort.
#[test]
fn what_another_table_tells() {
  let issues = Table::new(ISSUES)
    .null_when_empty(Issue::PHONES)
    .lacks(Issue::HOME)
    .lacks(Issue::PLAN)
    .lacks(Issue::WATCHES)
    .lacks(Issue::WATCHED);
  let tables = Tables::builder(Sqlite)
    .with_instants(Storage::UnixMs)
    .with(Table::new(PROJECTS).lacks(Project::PLAN))
    .with(issues)
    .with(Table::new(BOARDS));
  let tables = tables.build().unwrap_or_else(|faults| panic!("{faults}"));
  let name = Project::NAME;
  let (named, number) = (name.contains("a"), Phone::NUMBER.contains("1"));
  for (question, what) in [
    (Issue::PROJECT.is(named), "`is` on Issue.project"),
    (Issue::PARENT.is_found(), "`is_found` on Issue.parent"),
    (Issue::PARTS.any(Issue::NO.gt(1)), "`any` on Issue.parts"),
    (Issue::PARTS.count().ge(2), "`count` on Issue.parts"),
    (Issue::TIED.is_empty(), "`any` on Issue.tied"),
    (Issue::TAGS.has("a".into()), "`any` on Issue.tags"),
    (Issue::TAGS.count().ge(2), "`count` on Issue.tags"),
    (Issue::PHONES.all(number), "`all` on Issue.phones"),
    // it is null where it has no rows there
    (Issue::PHONES.is_null(), "a test for null on Issue.phones"),
  ] {
    refused(ask(&tables, ISSUES, question), what, Reason::Relation)
  }
  for (question, what) in [
    (Issue::PLAN.is_found(), "`is_found` on Issue.plan"),
    (Issue::WATCHES.is_empty(), "`any` on Issue.watches"),
    (Issue::WATCHED.is_empty(), "`any` on Issue.watched"),
    (Issue::HOME.is_null(), "a test for null on Issue.home"),
  ] {
    refused(ask(&tables, ISSUES, question), what, Reason::Unmapped)
  }
  let by_name = Request::list().order([Issue::PROJECT.then(name).asc()]);
  let asked = ask(&tables, ISSUES, by_name);
  refused(asked, "`is` on Issue.project", Reason::Relation)
}

/// Each list ends its order in the entity's key, and so does one of a single row.
#[test]
fn a_key_without_an_order() {
  const METERS: Name<Meter> = Name::new("meter");
  let table = Table::new(METERS)
    .stored(Meter::ID, Storage::TextNumber)
    .stored(Meter::VALUE, Storage::I64);
  let tables = Tables::builder(Sqlite).with(table).build().unwrap();
  let (list, one) = (Meter::VALUE.eq(Any(5)), Request::by_id(&5));
  for asked in [ask(&tables, METERS, list), ask(&tables, METERS, one)] {
    refused(asked, "a sort on Meter.id", Reason::Order)
  }
}

/// What no gate asks of a table's own profile is refused as well, and never answered of another
/// member that has the same place.
#[test]
fn what_no_gate_asks() {
  let tables = all(Global).build().unwrap();
  let profile = tables.profile(ISSUES).unwrap();
  let is = |via: &[FieldPath], field, why| {
    let answer = profile.answers(via, field, Use::Order);
    assert_eq!(answer, Answer::Refused(why), "{field}")
  };
  let of_issue = |at| FieldPath::new(Meta::of::<Issue>(), at);
  let id = FieldPath::new(Meta::of::<Project>(), Project::ID.steps());
  is(&[], id, Reason::Unknown);
  let project = of_issue(Issue::PROJECT.steps());
  is(&[project], id, Reason::Relation);
  is(&[], project, Reason::Relation);
  is(&[], of_issue(Issue::TAGS.steps()), Reason::Relation);
  is(&[], of_issue(Issue::HOME.steps()), Reason::Unmapped)
}

/// A table is found by its name with its entity. In names SQLite reads `A` to `Z` as `a` to `z`.
#[test]
fn no_such_table() {
  let tables = all(Global).build().unwrap();
  assert!(tables.profile(Name::<Issue>::new("ISSUE")).is_ok());
  let why = tables.profile(Name::<Comment>::new("issue")).unwrap_err();
  assert_eq!(why.table(), ISSUES.raw());
  assert!(why.reason().is_no_table());
  let said = "no mapping of the set has Comment in issue";
  assert_eq!(why.to_string(), said);
  let why = tables.profile(Name::<Issue>::new("isue")).unwrap_err();
  assert_eq!(why.to_string(), "no mapping of the set has Issue in isue")
}
