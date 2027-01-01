//! A server whose rows are all in memory: what its queries ask of the rows of other entities. What is
//! made for that is whole, or there is no matcher, and it lies in the caller's memory.
//!
//! case_a_matcher_that_outlives_its_rows: E0597, "does not live long enough"
//! case_rows_of_one_thread: E0277, "cannot be shared between threads safely"
//! case_rows_of_no_entity: E0277, "Entity"
//! case_no_guard: E0599, "no method named `matcher_with`"
#![allow(unexpected_cfgs)]

use cribble::{guard::*, ops, path::*, *};
use cribble_testkit::memory::{
  Arena, Heap, Metered, beside_the_heap as beside, whole_or_out_of_heap, whole_or_out_of_memory,
};
use std::{
  alloc::{Allocator, Global},
  fmt::Debug,
  thread,
};

#[global_allocator]
static HEAP: Heap = Heap;

/// Longer than what lies in an operand, so to keep one takes memory.
const NEWS: Text = Text("a topic whose name is longer than what lies in an operand");
const HELP: Text = Text("a topic of another name that is longer than what lies there");

#[derive(Clone, Copy)]
struct Text(&'static str);

impl Scalar for Text {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Textual;

  fn lower(v: &Self) -> &str {
    v.0
  }
}

/// Who asks, and for which team.
#[derive(Clone, Copy)]
struct Viewer {
  team: i64,
}

struct Topic {
  name: Text,
  team: i64,
}

struct Issue {
  id: i64,
  team: i64,
  topics: Vec<Text>,
}

impl Topic {
  const NAME: Path<Topic, Text> = Path::new(0);
  const TEAM: Path<Topic, i64> = Path::new(1);
  const ISSUES: Link<Topic, Issue, Many> = Issue::TOPICS.back(0, "issues");
}

impl Issue {
  const ID: Path<Issue, i64> = Path::new(0);
  const TEAM: Path<Issue, i64> = Path::new(1);
  const NAMES: Path<Issue, List<Text>> = Path::new(2);
  const TOPICS: Link<Issue, Topic, Many> = Link::references(
    0,
    "topics",
    Issue::NAMES,
    &[pair(Issue::NAMES.item(), Topic::NAME)],
  );
}

fn cell<K: Scalar>(v: &K::Value) -> Cell<'_> {
  Cell::Value(K::lower(v).into())
}

impl Row for Topic {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => cell::<Text>(&self.name),
      1 => cell::<i64>(&self.team),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Row for Issue {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => cell::<i64>(&self.id),
      1 => cell::<i64>(&self.team),
      2 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    (member == 2).then(|| self.topics.iter().any(|topic| f(cell::<Text>(topic))))
  }
}

impl Members for Topic {
  type Guarding = NeedsGuard<Viewer>;
  const PARTS: Parts = Parts::new(
    "Topic",
    &[Topic::NAME.named("name"), Topic::TEAM.named("team")],
    &[Topic::ISSUES.raw()],
  );
}

impl Members for Issue {
  type Guarding = NeedsGuard<Viewer>;
  const PARTS: Parts = Parts::new(
    "Issue",
    &[
      Issue::ID.named("id"),
      Issue::TEAM.named("team"),
      Issue::NAMES.named("names"),
    ],
    &[Issue::TOPICS.raw()],
  );
}

impl Entity for Topic {
  type Key = Text;
  type KeyPaths = (Path<Topic, Text>,);
  const KEY: Self::KeyPaths = (Topic::NAME,);
}

impl Entity for Issue {
  type Key = i64;
  type KeyPaths = (Path<Issue, i64>,);
  const KEY: Self::KeyPaths = (Issue::ID,);
}

impl GuardIn for Topic {
  type By = Viewer;

  fn guard_in<'m>(by: &Viewer, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    Topic::TEAM.within(memory).eq(by.team)
  }
}

impl GuardIn for Issue {
  type By = Viewer;

  fn guard_in<'m>(by: &Viewer, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    Issue::TEAM.within(memory).eq(by.team)
  }
}

/// The second topic is of another team, and so is the last issue.
fn rows() -> ([Topic; 2], [Issue; 3]) {
  let topic = |name, team| Topic { name, team };
  let issue = |id, team, topics: &[Text]| Issue {
    id,
    team,
    topics: topics.into(),
  };
  let issues = [
    issue(1, 7, &[NEWS, HELP, NEWS]),
    issue(2, 7, &[HELP]),
    issue(3, 8, &[NEWS]),
  ];
  ([topic(NEWS, 7), topic(HELP, 8)], issues)
}

/// The issues with a topic that has one issue which the viewer sees, or with no topic that they see.
fn asked<A: Allocator + Clone>(a: A) -> Filter<Issue, A> {
  let one = Topic::ISSUES.within(a.clone()).count().eq(1);
  let some = Issue::TOPICS.within(a.clone()).any(one);
  some.or(Issue::TOPICS.within(a).is_empty())
}

/// All of it, from the filter to the answer of each row.
fn answers<A: Allocator + Clone + Debug>(
  a: A,
  (topics, issues): &([Topic; 2], [Issue; 3]),
) -> Result<impl Debug, Rejection> {
  let settings = Settings::new();
  let query = Gate::trusted(&settings).check(asked(a.clone()))?;
  let query = query.guard(&Viewer { team: 7 })?;
  let loaded = Loaded::new_in(a.clone()).with(topics).with(issues);
  let of = query.matcher_with(&loaded)?;
  Ok(issues.each_ref().map(|row| of.matches(row)))
}

#[test]
fn a_matcher_beside_the_heap_asks_it_for_nothing() {
  let rows = rows();
  let want = "Ok([true, true, false])";
  let arena = Arena::new(1 << 16);
  assert_eq!(beside(|| answers(&arena, &rows)), want);
  assert!(arena.used() > 0);
  assert_eq!(format!("{:?}", answers(Global, &rows)), want)
}

#[test]
fn a_matcher_is_whole_or_out_of_memory() {
  let rows = rows();
  let there = whole_or_out_of_memory(|memory| beside(|| answers(memory, &rows)));
  let heap = whole_or_out_of_heap(|| answers(Global, &rows));
  assert!(there > 20 && heap > 20, "{there} {heap}")
}

/// It keeps that until a matcher is asked for. One that knew fewer rows would say that nothing stands
/// behind a relation where something does.
#[test]
fn rows_that_found_no_room_are_not_left_out() {
  let ((topics, issues), settings) = (rows(), Settings::new());
  let query = Gate::trusted(&settings).check(Issue::TOPICS.is_empty());
  let query = query.unwrap().guard(&Viewer { team: 7 }).unwrap();
  let matched = |memory: &Metered| {
    let loaded = Loaded::new_in(memory).with(&topics).with::<Topic>(&[]);
    let of = query.matcher_with(&loaded)?;
    Ok::<_, Rejection>(of.matches(&issues[0]))
  };
  let all = Metered::granting_all();
  assert_eq!(matched(&all), Ok(false));
  assert!(all.asked() > 0);
  for granted in 0..all.asked() {
    let said = matched(&Metered::granting(granted));
    assert_eq!(said, Err(Rejection::OutOfMemory), "{granted}")
  }
}

/// Neither does the row that is asked about, nor any that is found behind it.
#[test]
fn a_matched_row_asks_for_no_memory() {
  let ((topics, issues), settings) = (rows(), Settings::new());
  let memory = Metered::granting_all();
  let query = Gate::trusted(&settings).check(asked(&memory)).unwrap();
  let query = query.guard(&Viewer { team: 7 }).unwrap();
  let loaded = Loaded::new_in(&memory).with(&topics).with(&issues);
  let of = query.matcher_with(&loaded).unwrap();
  let before = memory.asked();
  let said = beside(|| issues.each_ref().map(|row| of.matches(row)));
  assert_eq!(said, "[true, true, false]");
  assert_eq!(memory.asked(), before)
}

/// The list of the rows may go, and the rows may not. It is read from any thread.
#[test]
fn a_matcher_needs_the_rows_and_not_their_list() {
  let ((topics, issues), settings) = (rows(), Settings::new());
  let query = Gate::trusted(&settings).check(asked(Global)).unwrap();
  let query = query.guard(&Viewer { team: 7 }).unwrap();
  let of = {
    let loaded = Loaded::new().with(&topics).with(&issues);
    query.matcher_with(&loaded).unwrap()
  };
  let count = || issues.iter().filter(|row| of.matches(*row)).count();
  let there = thread::scope(|on| on.spawn(count).join());
  assert_eq!(there.unwrap(), 2)
}

#[cfg(case_a_matcher_that_outlives_its_rows)]
fn wrong(query: &Checked<Issue>) -> bool {
  let of = {
    let (topics, issues) = rows();
    query
      .matcher_with(&Loaded::new().with(&topics).with(&issues))
      .unwrap()
  };
  of.matches(&rows().1[0])
}

/// A topic that counts who has read it.
#[cfg(case_rows_of_one_thread)]
struct Read(Topic, std::cell::Cell<u32>);

#[cfg(case_rows_of_one_thread)]
impl Row for Read {
  type Of = Topic;

  fn cell(&self, member: u16) -> Cell<'_> {
    self.0.cell(member)
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

#[cfg(case_rows_of_one_thread)]
fn wrong(rows: &[Read]) -> Loaded<'_> {
  Loaded::new().with(rows)
}

#[cfg(case_rows_of_no_entity)]
struct Part;

#[cfg(case_rows_of_no_entity)]
impl Row for Part {
  type Of = Self;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Null
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

#[cfg(case_rows_of_no_entity)]
fn wrong(rows: &[Part]) -> Loaded<'_> {
  Loaded::new().with(rows)
}

#[cfg(case_no_guard)]
fn wrong(query: Checked<Issue, NeedsGuard<Viewer>>) -> bool {
  query.matcher_with(&Loaded::new()).is_ok()
}
