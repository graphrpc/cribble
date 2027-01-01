//! What is made on the program's heap, where that has no memory left: a filter, a request and a
//! value are whole, or have the word for it, and nothing ends the process. A filter, a request, a
//! guard and a context that are made in a caller's memory ask the heap for nothing.
//!
//! case_two_memories_in_one_filter: E0308
//! case_a_step_behind_the_memory: E0599
//! case_a_memory_that_is_not_shared: E0277
//! case_two_memories_in_one_request: E0308
//! case_two_guards_for_one_entity: E0119
#![allow(dead_code, unexpected_cfgs)]

use cribble::{enums::*, guard::*, ops, path::*, *};
use cribble_testkit::memory::{
  Heap, Metered, beside_the_heap as beside, whole_or_out_of_heap as whole, whole_or_out_of_memory,
};
use std::{
  alloc::{Allocator, Global},
  fmt::Debug,
};

#[global_allocator]
static HEAP: Heap = Heap;

/// Longer than the thirty bytes that lie in an operand.
const LONG: Text = Text("a text that does not lie in the operand");

// ---- values that own no memory, since a test may only take in what lies elsewhere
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

/// So many limbs.
#[derive(Clone, Copy)]
struct Wide(usize);

impl Limbs for Wide {
  fn negative(&self) -> bool {
    false
  }

  fn limbs(&self) -> usize {
    self.0
  }

  fn limb(&self, _: usize) -> u64 {
    7
  }
}

impl Scalar for Wide {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;

  fn lower(v: &Self) -> Number<'_> {
    Number::wide(v)
  }
}

#[derive(Clone, Copy)]
struct Rights(u32);

impl Scalar for Rights {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Flags;
  const HOLDS: Holds = Holds::flags(0b111);

  fn lower(v: &Self) -> Number<'_> {
    Number::int(i128::from(v.0))
  }
}

/// What it does not know has no name to be written by.
#[derive(Clone, Copy)]
struct State(u32);

static STATE: EnumMeta = EnumMeta::by_name("state", &[EnumValue::new("todo")]);

impl Scalar for State {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Equal;
  const ENUM: Option<&'static EnumMeta> = Some(&STATE);

  fn lower(v: &Self) -> &str {
    if v.0 == 0 { "todo" } else { NO_NAME }
  }

  fn storable(v: &Self) -> Result<(), Unstorable> {
    match v.0 {
      0 => Ok(()),
      n => Err(Unstorable::no_name("state", n)),
    }
  }
}

// ---- entities
#[derive(Clone, Copy)]
struct Shift {
  start: i64,
  end: Option<i64>,
  room: Text,
}

struct Span;

struct Project {
  id: i64,
}

struct Issue {
  id: i64,
  project_id: i64,
  state: State,
  project_ids: Vec<i64>,
}

/// Its key has two parts, and the first of them asks for memory. Its relation compares a whole
/// composite.
struct Seat {
  room: Text,
  no: i64,
  shift: Shift,
}

/// Its guard asks nothing of the heap. The last part of its key does.
struct Sprint {
  id: i64,
  team: Text,
}

/// Who asks, and for which team.
#[derive(Clone, Copy)]
struct Viewer {
  team: Text,
}

const DAY: Shift = Shift {
  start: 1,
  end: None,
  room: LONG,
};

impl Shift {
  const START: Path<Shift, i64> = Path::new(0);
  const END: Path<Shift, i64, Maybe> = Path::new(1);
  const ROOM: Path<Shift, Text> = Path::new(2);
}

impl Span {
  const START: Path<Span, i64> = Path::new(0);
  const END: Path<Span, i64> = Path::new(1);
}

impl Project {
  const ID: Path<Project, i64> = Path::new(0);
  const ISSUES: Link<Project, Issue, Many> = Issue::PROJECT.back(0, "issues");
  /// Its keys are found among the elements of a collection.
  const LISTED: Link<Project, Issue, Many> = Issue::PROJECTS.back(1, "listed");
}

impl Issue {
  const ID: Path<Issue, i64> = Path::new(0);
  const PROJECT_ID: Path<Issue, i64> = Path::new(1);
  const TITLE: Path<Issue, Text, Maybe> = Path::new(2);
  const WEIGHT: Path<Issue, Wide> = Path::new(3);
  const RIGHTS: Path<Issue, Rights> = Path::new(4);
  const STATE: Path<Issue, State> = Path::new(5);
  const SHIFT: Path<Issue, Whole<Shift>> = Path::new(6);
  const TAGS: Path<Issue, List<Text>> = Path::new(7);
  const PROJECT_IDS: Path<Issue, List<i64>> = Path::new(8);
  const SPAN: Path<Issue, Whole<Span>> = Path::new(9);

  const PROJECT: Link<Issue, Project, One> =
    Link::reference(0, "project", &[pair(Issue::PROJECT_ID, Project::KEY.0)]);
  const PROJECTS: Link<Issue, Project, Many> = Link::references(
    1,
    "projects",
    Issue::PROJECT_IDS,
    &[pair(Issue::PROJECT_IDS.item(), Project::KEY.0)],
  );
  const ALIKE: Link<Issue, Issue, Many> =
    Link::join(2, "alike", &[pair(Issue::STATE, Issue::STATE)]);
}

impl Seat {
  const ROOM: Path<Seat, Text> = Path::new(0);
  const NO: Path<Seat, i64> = Path::new(1);
  const SHIFT: Path<Seat, Whole<Shift>> = Path::new(2);

  const SAME: Link<Seat, Seat, Many> = Link::join(
    0,
    "same",
    &[pair(Seat::SHIFT, Seat::SHIFT), pair(Seat::NO, Seat::NO)],
  );
  /// The second part may be null, and the last asks for memory.
  const LATER: Link<Seat, Seat, Many> = Link::join(
    1,
    "later",
    &[
      pair(Seat::NO, Seat::NO),
      pair(Seat::SHIFT.then(Shift::END), Seat::SHIFT.then(Shift::END)),
      pair(Seat::ROOM, Seat::ROOM),
    ],
  );
}

impl Sprint {
  const ID: Path<Sprint, i64> = Path::new(0);
  const TEAM: Path<Sprint, Text> = Path::new(1);
}

fn cell<K: Scalar>(v: &K::Value) -> Cell<'_> {
  Cell::Value(K::lower(v).into())
}

impl Row for Shift {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match (member, &self.end) {
      (0, _) => cell::<i64>(&self.start),
      (1, Some(end)) => cell::<i64>(end),
      (2, _) => cell::<Text>(&self.room),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Row for Span {
  type Of = Self;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Null
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Row for Project {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => cell::<i64>(&self.id),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Row for Seat {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => cell::<Text>(&self.room),
      1 => cell::<i64>(&self.no),
      2 => Cell::Row(&self.shift),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Row for Sprint {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => cell::<i64>(&self.id),
      1 => cell::<Text>(&self.team),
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
      1 => cell::<i64>(&self.project_id),
      5 => cell::<State>(&self.state),
      8 => Cell::List,
      _ => Cell::Null,
    }
  }

  /// It gives every element, and does not look at the answer.
  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    if member != 8 {
      return None;
    }
    for id in &self.project_ids {
      f(cell::<i64>(id));
    }
    Some(false)
  }
}

impl Members for Shift {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "Shift",
    &[
      Shift::START.named("start"),
      Shift::END.named("end"),
      Shift::ROOM.named("room"),
    ],
    &[],
  );
}

impl Composite for Shift {
  type Ops = ops::Equal;
}

impl Members for Span {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "Span",
    &[Span::START.named("start"), Span::END.named("end")],
    &[],
  );
}

impl Composite for Span {
  type Ops = ops::Equal;
}

impl Ranged for Span {
  type Point = i64;
  const START: Path<Span, i64> = Span::START;
  const END: Path<Span, i64> = Span::END;
}

impl Members for Project {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "Project",
    &[Project::ID.named("id")],
    &[Project::ISSUES.raw(), Project::LISTED.raw()],
  );
}

impl Members for Seat {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "Seat",
    &[
      Seat::ROOM.named("room"),
      Seat::NO.named("no"),
      Seat::SHIFT.named("shift"),
    ],
    &[Seat::SAME.raw(), Seat::LATER.raw()],
  );
}

impl Members for Sprint {
  type Guarding = NeedsGuard<Viewer>;
  const PARTS: Parts = Parts::new(
    "Sprint",
    &[Sprint::ID.named("id"), Sprint::TEAM.named("team")],
    &[],
  );
}

impl GuardIn for Sprint {
  type By = Viewer;

  fn guard_in<'m>(by: &Viewer, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    Sprint::TEAM.within(memory).eq(by.team)
  }
}

#[cfg(case_two_guards_for_one_entity)]
impl Guarded for Sprint {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Sprint::TEAM.eq(by.team)
  }
}

impl Members for Issue {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "Issue",
    &[
      Issue::ID.named("id"),
      Issue::PROJECT_ID.named("project_id"),
      Issue::TITLE.named("title"),
      Issue::WEIGHT.named("weight"),
      Issue::RIGHTS.named("rights"),
      Issue::STATE.named("state"),
      Issue::SHIFT.named("shift"),
      Issue::TAGS.named("tags"),
      Issue::PROJECT_IDS.named("project_ids"),
      Issue::SPAN.named("span"),
    ],
    &[
      Issue::PROJECT.raw(),
      Issue::PROJECTS.raw(),
      Issue::ALIKE.raw(),
    ],
  );
}

impl Entity for Project {
  type Key = i64;
  type KeyPaths = (Path<Project, i64>,);
  const KEY: Self::KeyPaths = (Project::ID,);
}

impl Entity for Seat {
  type Key = (Text, i64);
  type KeyPaths = (Path<Seat, Text>, Path<Seat, i64>);
  const KEY: Self::KeyPaths = (Seat::ROOM, Seat::NO);
}

impl Entity for Sprint {
  type Key = (i64, Text);
  type KeyPaths = (Path<Sprint, i64>, Path<Sprint, Text>);
  const KEY: Self::KeyPaths = (Sprint::ID, Sprint::TEAM);
}

impl Entity for Issue {
  type Key = i64;
  type KeyPaths = (Path<Issue, i64>,);
  const KEY: Self::KeyPaths = (Issue::ID,);
}

// ---- whole, or the word
fn one() -> Filter<Issue> {
  Issue::TITLE.eq(LONG)
}

/// Three tests with an operand each, and four nodes more.
fn some() -> Filter<Issue> {
  let of = Issue::PROJECT.is(Project::ID.eq(7)).or(!one());
  Filter::all([of, Issue::ID.lt(9), Issue::TITLE.is_present()])
}

#[test]
fn a_test_is_whole_or_out_of_memory() {
  let asked = [
    whole(Filter::<Issue>::always),
    whole(Filter::<Issue>::never),
    whole(|| Issue::ID.eq(1)),
    whole(one),
    whole(|| Issue::TITLE.is_in([LONG; 9])),
    whole(|| Issue::TITLE.is_in((0..9).filter(|n| n % 2 == 0).map(|_| LONG))),
    whole(|| Issue::TITLE.is_null()),
    whole(|| Issue::TITLE.differs_from(LONG)),
    whole(|| Issue::TITLE.in_range(LONG..Text("b"))),
    whole(|| Issue::TITLE.starts_with(LONG.0)),
    whole(|| Issue::TITLE.ends_with(LONG.0)),
    whole(|| Issue::TITLE.ascii_ci().starts_with(LONG.0)),
    whole(|| Issue::TITLE.ascii_ci().not_in([LONG; 2])),
    whole(|| Issue::WEIGHT.ge(Wide(4))),
    whole(|| Issue::WEIGHT.ge(Wide(9))),
    whole(|| Issue::RIGHTS.has_none(Rights(5))),
    whole(|| Issue::STATE.is_in([State(0), State(7)])),
    whole(|| Issue::SHIFT.eq(DAY)),
    whole(|| Issue::SHIFT.then(Shift::ROOM).contains(LONG.0)),
  ];
  assert!(asked.iter().all(|n| *n > 0), "{asked:?}");
}

#[test]
fn a_filter_is_whole_or_out_of_memory() {
  let (made, long) = (some(), Filter::any((0..99).map(|_| some())));
  let asked = [
    whole(some),
    whole(|| !!some()),
    whole(|| one().and(one()).and(one()).or(one())),
    whole(|| one().and(one().and(one().and(one())))),
    whole(|| Filter::all([one(), Filter::never(), some(), Filter::always(), some()])),
    whole(|| Filter::any((0..9).map(|_| some()))),
    whole(|| {
      Issue::TAGS.any(
        Issue::TAGS
          .item()
          .eq(LONG)
          .or(Issue::TAGS.item().contains("a")),
      )
    }),
    whole(|| Issue::TAGS.has_all([LONG; 3])),
    whole(|| Issue::TAGS.within_set([LONG; 3])),
    whole(|| Issue::TAGS.is_empty()),
    whole(|| Issue::TAGS.count().ge(2)),
    whole(|| Issue::PROJECT.is_found()),
    whole(|| Project::ISSUES.none(some())),
    whole(|| made.clone()),
    whole(|| long.clone().and(made.clone())),
  ];
  assert!(asked.iter().all(|n| *n > 0), "{asked:?}");
}

/// Makes a filter in that memory.
type Make<A> = fn(A) -> Filter<Issue, A>;

/// Each operator there is.
fn each<A: Allocator + Clone>() -> Vec<Make<A>> {
  let all: [Make<A>; _] = [
    |a| Filter::always_in(a),
    |a| Filter::never_in(a),
    |a| Issue::TITLE.within(a).eq(LONG),
    |a| Issue::TITLE.within(a).ne(LONG),
    |a| Issue::TITLE.within(a).is_in([LONG; 9]),
    |a| {
      let some = (0..9).filter(|n| n % 2 == 0).map(|_| LONG);
      Issue::TITLE.within(a).not_in(some)
    },
    |a| Issue::TITLE.within(a).is_null(),
    |a| Issue::TITLE.within(a).is_present(),
    |a| Issue::TITLE.within(a).differs_from(LONG),
    |a| Issue::STATE.within(a).is_in([State(0), State(7)]),
    |a| Issue::SHIFT.within(a).eq(DAY),
    |a| Issue::WEIGHT.within(a).lt(Wide(9)),
    |a| Issue::WEIGHT.within(a).le(Wide(9)),
    |a| Issue::WEIGHT.within(a).gt(Wide(9)),
    |a| Issue::WEIGHT.within(a).ge(Wide(9)),
    |a| Issue::TITLE.within(a).in_range(LONG..Text("b")),
    |a| Issue::RIGHTS.within(a).has_all(Rights(5)),
    |a| Issue::RIGHTS.within(a).has_any(Rights(5)),
    |a| Issue::RIGHTS.within(a).has_none(Rights(5)),
    |a| Issue::TITLE.within(a).starts_with(LONG.0),
    |a| Issue::TITLE.within(a).ends_with(LONG.0),
    |a| Issue::TITLE.within(a).contains(LONG.0),
    |a| Issue::TITLE.within(a).ascii_ci().eq(LONG),
    |a| Issue::TITLE.within(a).ascii_ci().ne(LONG),
    |a| Issue::TITLE.within(a).ascii_ci().is_in([LONG; 2]),
    |a| Issue::TITLE.within(a).ascii_ci().not_in([LONG; 2]),
    |a| Issue::TITLE.within(a).ascii_ci().starts_with(LONG.0),
    |a| Issue::TITLE.within(a).ascii_ci().ends_with(LONG.0),
    |a| Issue::TITLE.within(a).ascii_ci().contains(LONG.0),
    // a stretch, and one that is an instant
    |a| Issue::SPAN.within(a).overlaps(1..9),
    |a| Issue::SPAN.within(a).overlaps(9..9),
    |a| Issue::SPAN.within(a).encloses(1..9),
    |a| Issue::SPAN.within(a).encloses(9..9),
    |a| Issue::SPAN.within(a).enclosed_by(1..9),
    |a| Issue::SPAN.within(a).enclosed_by(9..9),
    // a collection
    |a| Issue::TAGS.any(Issue::TAGS.item().within(a).eq(LONG)),
    |a| Issue::TAGS.all(Issue::TAGS.item().within(a).eq(LONG)),
    |a| Issue::TAGS.none(Issue::TAGS.item().within(a).eq(LONG)),
    |a| Issue::TAGS.within(a).is_empty(),
    |a| Issue::TAGS.within(a).has(LONG),
    |a| Issue::TAGS.within(a).has_all([LONG; 3]),
    |a| Issue::TAGS.within(a).has_any([LONG; 3]),
    |a| Issue::TAGS.within(a).within_set([LONG; 3]),
    |a| Issue::TAGS.within(a).count().eq(2),
    |a| Issue::TAGS.within(a).count().ne(2),
    |a| Issue::TAGS.within(a).count().is_in(0..9),
    |a| Issue::TAGS.within(a).count().not_in(0..9),
    |a| Issue::TAGS.within(a).count().lt(2),
    |a| Issue::TAGS.within(a).count().le(2),
    |a| Issue::TAGS.within(a).count().gt(2),
    |a| Issue::TAGS.within(a).count().ge(2),
    // a relation
    |a| Issue::PROJECT.within(a).is_found(),
    |a| Issue::PROJECT.is(Project::ID.within(a).eq(7)),
    |a| Issue::PROJECTS.any(Project::ID.within(a).eq(7)),
    |a| Issue::PROJECTS.all(Project::ID.within(a).eq(7)),
    |a| Issue::PROJECTS.none(Project::ID.within(a).eq(7)),
    |a| Issue::PROJECTS.within(a).is_empty(),
    |a| Issue::PROJECTS.within(a).count().ge(2),
    // several
    |a| {
      let one = Issue::PROJECT.then(Project::ID).within(a.clone()).lt(9);
      let two = !Issue::TITLE.within(a.clone()).eq(LONG);
      let all = [
        one.clone().or(two.clone()),
        Filter::always_in(a.clone()),
        two,
      ];
      Filter::any_in(
        [Filter::all_in(all, a.clone()), one.clone().and(one).not()],
        a,
      )
    },
  ];
  all.into()
}

#[test]
fn a_filter_beside_the_heap_asks_it_for_nothing() {
  let none = Metered::granting(0);
  for (n, on_heap) in each().into_iter().enumerate() {
    let said = format!("{:?}", on_heap(Global));
    let asked = whole_or_out_of_memory(|memory| {
      let make = each()[n];
      let made = Heap::metered(&none, || make(memory));
      let there = format!("{made:?}");
      Heap::metered(&none, || drop(made));
      assert!(memory.refused() > 0 || there == said, "{there}, and {said}");
      there
    });
    // it asks there as often as it does on the heap
    assert!(asked > 0 && asked == whole(|| on_heap(Global)), "{said}");
  }
  assert_eq!(none.asked(), 0);
}

#[test]
fn a_filter_is_copied_from_one_memory_into_another() {
  let (none, from) = (Metered::granting(0), Metered::granting_all());
  for make in each() {
    let (made, before) = (make(&from), from.asked());
    let asked = whole_or_out_of_memory(|memory| {
      let copy = Heap::metered(&none, || made.copy_in(memory));
      let there = format!("{copy:?}");
      Heap::metered(&none, || drop(copy));
      assert!(memory.refused() > 0 || there == format!("{made:?}"));
      there
    });
    assert!(asked > 0 && from.asked() == before, "{made:?}")
  }
  assert_eq!((none.asked(), from.held()), (0, 0));
}

/// The two are of one type. What is joined asks either for more room, and no third one.
#[test]
fn a_filter_can_lie_in_two_memories() {
  let asked = whole_or_out_of_memory(|memory| {
    let (other, third) = (Metered::granting_all(), Metered::granting(0));
    let few = || Issue::TITLE.within(memory).eq(LONG);
    let more = || Issue::ID.within(&other).is_in(0..9);
    let joined = Filter::all_in([few(), more(), few()], &third).or(more());
    let said = format!("{joined:?}");
    drop(joined);
    assert_eq!((other.held(), third.asked()), (0, 0));
    #[cfg(case_two_memories_in_one_filter)]
    let _ = few().and(one());
    #[cfg(case_a_step_behind_the_memory)]
    let _ = Issue::PROJECT.within(memory).then(Project::ID).eq(1);
    #[cfg(case_a_memory_that_is_not_shared)]
    let _ = Issue::ID.within(Metered::granting_all());
    said
  });
  assert!(asked > 0)
}

#[test]
fn a_request_is_whole_or_out_of_memory() {
  let rows: Vec<_> = (0..300).map(|n| Project { id: n % 150 }).collect();
  let issue = Issue {
    id: 1,
    project_id: 2,
    state: State(0),
    project_ids: (0..300).map(|n| n % 150).collect(),
  };
  let shift = Shift {
    end: Some(5),
    ..DAY
  };
  let room = LONG;
  let seats = [1, 2, 1].map(|no| Seat { room, no, shift });
  let keys = [1, 2, 1].map(|no| (LONG, no));
  let page = Take::first(20).after(LONG.0);
  let full = || {
    let sorted = Request::list().order([Issue::ID.asc(), Issue::TITLE.desc()]);
    let sorted = sorted.order([Issue::PROJECT.then(Project::ID).asc()]);
    let filtered = sorted.filter(one()).filter(some());
    let with = filtered.with(Issue::PROJECT.then(Project::ID)).take(page);
    with.with(Issue::PROJECT.then(Project::ID))
  };
  let made = full();
  let asked = [
    whole(Request::<Issue>::list),
    whole(|| Request::from(some())),
    whole(full),
    whole(|| made.clone()),
    whole(|| Request::<Issue>::by_id(&7)),
    whole(|| Request::<Issue>::by_ids(&[7, 8, 7]).filter(some())),
    whole(|| Request::<Issue>::by_ids([7, 8, 7].iter().filter(|n| **n > 7))),
    whole(|| Request::targets(Project::ISSUES, &rows).take(page)),
    whole(|| Request::targets(Project::ISSUES, &rows).clone()),
    whole(|| Request::targets(Issue::PROJECTS, [&issue])),
    whole(|| Request::<Seat>::by_ids(&keys)),
    whole(|| Request::targets(Seat::SAME, &seats)),
  ];
  assert!(asked.iter().all(|n| *n > 0), "{asked:?}");
}

/// `there` asks in a caller's memory for what `here` asks for on the heap. It is copied from there
/// into another.
fn asks<E>(there: impl Fn(&Metered) -> Request<E, &Metered>, here: impl Fn() -> Request<E>) {
  let said = format!("{:?}", here());
  let same = |memory: &Metered, words: String| {
    assert!(memory.refused() > 0 || words == said, "{words}, and {said}");
    words
  };
  let asked = whole_or_out_of_memory(|memory| same(memory, beside(|| there(memory))));
  // it asks there as often as it does on the heap
  assert!(asked > 0 && asked == whole(&here), "{said}");
  let from = Metered::granting_all();
  let (made, before) = (there(&from), from.asked());
  let copied = whole_or_out_of_memory(|memory| same(memory, beside(|| made.copy_in(memory))));
  assert!(copied > 0 && from.asked() == before, "{said}");
}

macro_rules! asks {
  ($($memory:ident: $ask:expr;)+) => {
    $(asks(|$memory| $ask, || {
      let $memory = Global;
      $ask
    });)+
  };
}

#[test]
fn a_request_beside_the_heap_asks_it_for_nothing() {
  let projects: Vec<_> = (0..300).map(|n| Project { id: n % 150 }).collect();
  let issue = Issue {
    id: 1,
    project_id: 2,
    state: State(0),
    project_ids: vec![1, 2, 1],
  };
  let shift = Shift {
    end: Some(5),
    ..DAY
  };
  let room = LONG;
  let seats = [1, 2, 1].map(|no| Seat { room, no, shift });
  let name = Issue::PROJECT.then(Project::ID);
  let page = Take::last(20).before(LONG.0);
  asks! {
    a: Request::<Issue, _>::list_in(a);
    a: Request::from(Issue::TITLE.within(a).eq(LONG)).order([name.asc()]).with(name).take(page);
    a: Request::list_in(a).filter(Issue::ID.within(a).lt(9)).take(page).clone();
    a: Request::<Issue, _>::by_id_in(&7, a).filter(Issue::TITLE.within(a).eq(LONG));
    a: Request::<Seat, _>::by_ids_in(&[(LONG, 1), (LONG, 2)], a).clone();
    a: Request::targets_in(Project::ISSUES, &projects, a);
    a: Request::targets_in(Issue::PROJECTS, [&issue], a);
    a: Request::targets_in(Seat::SAME, &seats, a);
  }
}

/// A condition that is joined to it may stay where it was made. What is said later is kept where
/// the request was begun, and all of a copy is.
#[test]
fn a_request_stays_in_the_memory_in_which_it_was_begun() {
  let (own, other) = (Metered::granting_all(), Metered::granting_all());
  let larger = (0..9).map(|n| Issue::ID.within(&other).is_in([n, n + 9]));
  let asked = Request::list_in(&own).filter(Filter::any_in(larger, &other));
  assert!(own.held() == 0 && other.held() > 0);
  let before = (own.asked(), other.asked());
  let asked = asked
    .order([Issue::ID.asc()])
    .with(Issue::PROJECT.then(Project::ID))
    .take(Take::first(20).after(LONG.0));
  let copy = asked.clone();
  // three things were said later, and the copy has these and the two lists of its condition
  assert!(own.asked() >= before.0 + 8);
  assert_eq!(other.asked(), before.1);
  #[cfg(case_two_memories_in_one_request)]
  let _ = asked.filter(one());
  drop(asked);
  assert_eq!(other.held(), 0);
  drop(copy);
  assert_eq!(own.held(), 0);
}

#[test]
fn a_guard_beside_the_heap_asks_it_for_nothing() {
  let by = Viewer { team: LONG };
  let said = format!("{:?}", Sprint::guard(&by));
  let asked = whole_or_out_of_memory(|memory| {
    let there = beside(|| Sprint::guard_in(&by, memory));
    assert!(memory.refused() > 0 || there == said, "{there}, and {said}");
    there
  });
  // the one on the heap is made there, and copied
  assert!(asked > 0 && 2 * asked == whole(|| Sprint::guard(&by)));
}

#[test]
fn a_value_is_whole_or_out_of_memory() {
  let (text, bytes) = (ValueRef::Text(LONG.0), ValueRef::Bytes(LONG.0.as_bytes()));
  let weight = Wide(9);
  let asked = [
    whole(|| String::lift(text)),
    whole(|| packvec::Utf8Bytes::lift(text)),
    whole(|| <Blob>::lift(bytes)),
    whole(|| NumberBuf::try_from(Number::wide(&weight))),
    whole(|| NumberBuf::parse("12345678901234567890123456789012345678901234567890", 99)),
  ];
  assert!(asked.iter().all(|n| *n > 0), "{asked:?}");
}

// ---- what has nothing to do with memory is said before the lack of it
/// What is made where nothing is left says that limit. Gives how many requests there were.
fn over<T: Debug>(limit: Limit, make: impl FnOnce() -> T) -> usize {
  let none = Metered::granting(0);
  let said = format!("{:?}", Heap::metered(&none, make));
  // in the words of a filter, and in those of a request
  let words = [format!("[too many {limit}]"), format!("which: {limit:?},")];
  assert!(words.iter().any(|w| said.contains(w)), "{limit:?}: {said}");
  none.asked()
}

/// It says so before it asks for any memory.
fn refused<T: Debug>(limit: Limit, make: impl FnOnce() -> T) {
  assert_eq!(over(limit, make), 0, "{limit:?}")
}

#[test]
fn a_key_without_a_stored_form_is_said_before_the_memory() {
  let issue = Issue {
    id: 1,
    project_id: 2,
    state: State(7),
    project_ids: vec![],
  };
  let said = [0, 1, 9].map(|n| {
    let few = Metered::granting(n);
    let made = Heap::metered(&few, || Request::targets(Issue::ALIKE, [&issue]));
    (few.refused() > 0, format!("{made:?}"))
  });
  // the members are asked for first, and for a key that is refused nothing is
  assert_eq!(said[0], (true, "Request(OutOfMemory)".into()));
  assert!(!said[1].0 && said[1] == said[2], "{said:?}");
  assert!(said[1].1.contains("Issue.state"), "{said:?}");
}

/// Neither that part nor one after it is copied.
#[test]
fn a_key_that_is_too_long_is_said_before_the_memory() {
  let room = Text("t".repeat(Limit::OperandBytes.cap() as usize + 1).leak());
  let seat = Seat {
    room,
    no: 1,
    shift: DAY,
  };
  let makes: [&dyn Fn() -> Request<Seat>; 2] = [&|| Request::by_id(&(room, 1)), &|| {
    Request::by_rows([&seat])
  }];
  for make in makes {
    let small = Metered::up_to(1 << 10);
    let said = format!("{:?}", Heap::metered(&small, make));
    assert!(said.contains("which: OperandBytes,"), "{said}");
    assert_eq!(small.refused(), 0)
  }
}

#[test]
fn a_limit_is_said_before_the_memory() {
  let title = Issue::TITLE;
  let of = |limit: Limit, more: usize| limit.cap() as usize + more;
  let long = &*"t".repeat(of(Limit::OperandBytes, 1)).leak();
  // it is no longer than it may be, and the end of the texts that begin with it is
  let end = "t".repeat(of(Limit::OperandBytes, 0) - 1) + "\u{7f}";
  let token = "t".repeat(of(Limit::Token, 1));
  refused(Limit::OperandBytes, || title.eq(Text(long)));
  refused(Limit::OperandBytes, || title.ends_with(long));
  refused(Limit::OperandBytes, || title.starts_with(long));
  refused(Limit::OperandBytes, || title.ascii_ci().starts_with(&end));
  refused(Limit::NumberBytes, || {
    Issue::WEIGHT.eq(Wide(of(Limit::NumberBytes, 1) / 8 + 1))
  });
  refused(Limit::Items, || Issue::ID.is_in(0..));
  refused(Limit::Items, || {
    Request::<Issue>::by_ids(std::iter::repeat(&7))
  });
  let keys = [Issue::ID.asc(); 9];
  let made = Request::<Issue>::list();
  let copy = made.clone();
  refused(Limit::SortKeys, || copy.order(keys));
  let copy = made.clone();
  refused(Limit::Token, || copy.take(Take::first(1).after(&token)));

  // whichever comes first, and also where the other one had no room
  let many = || Issue::ID.is_in(0..);
  over(Limit::Items, || one().and(many()));
  over(Limit::Items, || many().or(one()));
  over(Limit::Items, || !Filter::all([one(), one(), many(), one()]));
  over(Limit::Items, || Request::from(one()).filter(many()));
  over(Limit::Items, || Request::from(many()).filter(one()));
  over(Limit::SortKeys, || Request::<Issue>::list().order(keys));
  over(Limit::Token, || {
    Request::<Issue>::list().take(Take::last(1).before(&token))
  });
}

/// A filter is closed by a node of its own, which is counted with those inside.
#[test]
fn the_last_node_is_counted_before_the_memory() {
  let half = Limit::Nodes.cap() as i64 / 2;
  let group = || Filter::all((0..half).map(|n| Issue::ID.eq(n)));
  let (one, two) = (group(), group());
  refused(Limit::Nodes, || one.and(two));
}

/// A gate says that it is more than a client may ask, before it asks for any memory.
fn gated<E: Entity>(limit: Limit, request: impl Into<Request<E>>) {
  let (settings, none, request) = (Settings::new(), Metered::granting(0), request.into());
  let gate = Gate::untrusted(&settings);
  let said = Heap::metered(&none, || gate.check(request).map(drop));
  let said = format!("{said:?}");
  assert!(
    said.contains(&format!("which: {limit:?},")),
    "{limit:?}: {said}"
  );
  assert_eq!(none.asked(), 0, "{limit:?}")
}

/// How much was said is known before anything is written, wherever in a filter it stands.
#[test]
fn what_a_gate_is_given_is_counted_before_the_memory() {
  let text = |n: usize| Text("t".repeat(n).leak());
  let (full, long) = (text(1 << 10), text((1 << 10) + 1));
  let ids = |n: i64| Issue::ID.is_in(0..n);
  let many = || Filter::all((0..128).map(|_| ids(1)));
  gated(Limit::Nodes, many());
  gated(Limit::Operands, Filter::all((0..6).map(|_| ids(100))));
  gated(Limit::Bytes, one().or(Issue::TITLE.is_in([full; 16])));
  gated(Limit::OperandBytes, one().or(Issue::TITLE.eq(long)));
  gated(Limit::NumberBytes, one().or(Issue::WEIGHT.eq(Wide(129))));
  gated(Limit::Items, one().or(ids(101)));
  gated(Limit::Items, one().or(!Issue::SHIFT.is_in([DAY; 101])));
  gated(Limit::Items, Request::<Issue>::by_ids(&[7; 101]));
  gated(Limit::KeyBytes, Request::<Seat>::by_ids(&[(full, 1); 16]));
  gated(Limit::OperandBytes, Request::<Seat>::by_id(&(long, 1)));
  gated(
    Limit::PageSize,
    Request::<Issue>::list().take(Take::first(101)),
  );
  let keys = [Issue::ID, Issue::PROJECT_ID, Issue::ID, Issue::PROJECT_ID].map(|key| key.asc());
  gated(Limit::SortKeys, Request::list().order(keys));
  // where it names a key in a collection, that alone takes memory
  let listed = || Request::targets(Project::LISTED, [&Project { id: 1 }]);
  gated(Limit::Nodes, listed().filter(many()));
  gated(Limit::PageSize, listed().take(Take::first(101)));
}

/// What the server adds is counted with all that it has added, and grows after that.
#[test]
fn a_scope_that_is_too_long_is_said_before_the_memory() {
  let settings = Settings::new();
  let made = |parts: Vec<Filter<Issue>>| {
    let query = Gate::trusted(&settings).check(Filter::always()).unwrap();
    let query = parts.into_iter().try_fold(query, Checked::narrow).unwrap();
    // a copy has room for itself and for nothing more
    query.copy_in(Global).unwrap()
  };
  let (most, each) = (Limit::TreeNodes.cap(), i64::from(Limit::Nodes.cap()));
  let group = || Filter::all((1..each).map(|n| Issue::ID.eq(n)));
  let nodes = made((0..i64::from(most) / each).map(|_| group()).collect());
  let most = i64::from(Limit::Operands.cap());
  let half = || Issue::ID.is_in(0..most / 2);
  let operands = made(vec![half(), half()]);
  let most = Limit::OperandBytes.cap();
  let long = Text("t".repeat(most as usize).leak());
  let texts = (0..Limit::Bytes.cap() / most).map(|_| Issue::TITLE.eq(long));
  let bytes = made(vec![Filter::all(texts)]);
  let full = [
    (Limit::TreeNodes, nodes),
    (Limit::Operands, operands),
    (Limit::Bytes, bytes),
  ];
  for (limit, query) in full {
    let one = Issue::ID.eq(1);
    let small = Metered::up_to(1 << 10);
    let said = Heap::metered(&small, || query.narrow(one).map(drop));
    let said = format!("{said:?}");
    assert!(said.contains(&format!("which: {limit:?},")), "{said}");
    assert_eq!(small.refused(), 0)
  }
}

#[test]
fn a_page_that_is_too_long_is_said_before_the_memory() {
  let token = "t".repeat(1 << 10);
  let most = Limit::PageSize.cap();
  let made = Request::<Issue>::list();
  let first = Take::first(most + 1).after(&token);
  let last = Take::last(most + 1).before(&token);
  for page in [Take::from(first), last.into()] {
    let copy = made.clone();
    refused(Limit::PageSize, || copy.take(page));
  }
  let fits = format!("{:?}", made.take(Take::first(most)));
  assert!(fits.contains("size: Some(10000)"), "{fits}");
}

/// A value of several parts is one value: each part is measured, wherever the memory ends.
#[test]
fn each_part_of_a_value_is_measured_whatever_the_memory() {
  let long = Text("t".repeat(Limit::OperandBytes.cap() as usize + 1).leak());
  let of = |room| Shift {
    start: 1,
    end: None,
    room,
  };
  over(Limit::OperandBytes, || Seat::SHIFT.eq(of(long)));
  over(Limit::OperandBytes, || Issue::TITLE.in_range(LONG..long));
}

/// The members of the key are asked for, and nothing else before it is measured.
#[test]
fn a_single_key_is_measured_before_its_room() {
  let long = Text("t".repeat(Limit::OperandBytes.cap() as usize + 1).leak());
  let seat = |room| Seat {
    room,
    no: 1,
    shift: DAY,
  };
  let makes: [&dyn Fn() -> Request<Seat>; 2] = [&|| Request::by_id(&(long, 1)), &|| {
    Request::by_rows([&seat(long)])
  }];
  for make in makes {
    let few = Metered::granting(1);
    let said = format!("{:?}", Heap::metered(&few, make));
    assert!(said.contains("which: OperandBytes,"), "{said}");
    assert_eq!(few.refused(), 0)
  }
}

/// With memory it says that, and where the members of its key have room and the first part has none,
/// it says no more than this.
fn ended<T: Debug>(with_room: &str, make: impl Fn() -> T) {
  let said = |memory: &Metered| format!("{:?}", Heap::metered(memory, &make));
  let all = said(&Metered::granting_all());
  assert!(all.contains(with_room), "{all}");
  assert_eq!(said(&Metered::granting(1)), "Request(OutOfMemory)")
}

/// Once the memory has ended, what is given is counted and no longer measured. So nothing is said of
/// a part that a null before it would leave unread.
#[test]
fn nothing_is_measured_after_the_memory_has_ended() {
  let room = Text("t".repeat(Limit::OperandBytes.cap() as usize + 1).leak());
  let seat = |end| Seat {
    room,
    no: 1,
    shift: Shift { end, room, ..DAY },
  };
  let (null, long, too_long) = (seat(None), seat(Some(2)), "which: OperandBytes,");
  // its parts are three members, or those of a whole composite
  for relation in [Seat::LATER, Seat::SAME] {
    ended("len: 0", || Request::targets(relation, [&null]));
    ended(too_long, || Request::targets(relation, [&long]))
  }
  ended(too_long, || Request::<Sprint>::by_id(&(7, room)));
  ended(too_long, || {
    Request::by_rows([&Sprint { id: 7, team: room }])
  });
  // and no key after it
  ended(too_long, || {
    Request::<Seat>::by_ids(&[(LONG, 1), (room, 1)])
  });
  let none = Metered::granting(0);
  let list = Heap::metered(&none, || Issue::TITLE.is_in([LONG, room]));
  assert_eq!(format!("{list:?}"), "[no memory was left]")
}

/// Limbs on top that only repeat the sign ask for no room.
#[test]
fn a_number_takes_room_for_its_value_alone() {
  struct Low;

  impl Limbs for Low {
    fn negative(&self) -> bool {
      false
    }

    fn limbs(&self) -> usize {
      1 << 20
    }

    fn limb(&self, i: usize) -> u64 {
      if i < 3 { 7 } else { 0 }
    }
  }

  let small = Metered::up_to(1 << 10);
  let made = Heap::metered(&small, || {
    let n = Number::wide(&Low);
    let cut = n.over(9).fit(Holds::signed(256));
    (NumberBuf::try_from(n), cut)
  });
  assert!(matches!(made, (Ok(_), Ok(Fit::Between(_)))), "{made:?}");
  assert_eq!(small.refused(), 0);
}

/// Says the limit where the memory ends at the first of too many, which do not say how many they
/// are, and reads one past the cap.
fn counted_on<T: Debug, V>(
  limit: Limit,
  one: impl Fn() -> V,
  make: impl FnOnce(&mut dyn Iterator<Item = V>) -> T,
) {
  let mut read = 0;
  let mut each = std::iter::from_fn(|| {
    read += 1;
    Some(one())
  });
  assert!(over(limit, || make(&mut each)) > 0);
  assert_eq!(read, limit.cap() + 1, "{limit:?}");
}

#[test]
fn too_many_filters_are_counted_where_the_memory_ends() {
  counted_on(Limit::Nodes, one, |each| Filter::all(each));
  counted_on(Limit::Nodes, one, |each| Filter::any(each));
  // so many without room are not too many
  let none = Metered::granting(0);
  let most = Limit::Nodes.cap() as usize;
  let made = Heap::metered(&none, || {
    Filter::all(std::iter::repeat_with(one).take(most))
  });
  assert_eq!(format!("{made:?}"), "[no memory was left]");
}

#[test]
fn too_many_items_are_counted_where_the_memory_ends() {
  counted_on(Limit::Items, || LONG, |each| Issue::TITLE.is_in(each));
  counted_on(
    Limit::Items,
    || LONG,
    |each| Issue::TITLE.ascii_ci().not_in(each),
  );
  // two that it says, for which there is no room, and more that it does not
  counted_on(
    Limit::Items,
    || LONG,
    |each| Issue::TITLE.is_in([LONG, LONG].into_iter().chain(each.skip(2))),
  );
}

#[test]
fn too_many_keys_are_counted_where_the_memory_ends() {
  let seat = Seat {
    room: LONG,
    no: 1,
    shift: DAY,
  };
  let key = (LONG, 1);
  counted_on(Limit::Items, || &key, |each| Request::<Seat>::by_ids(each));
  counted_on(
    Limit::Items,
    || &seat,
    |each| Request::<Seat>::by_rows(each),
  );
}

/// It shows that it was here, and hides nothing.
struct Named;

impl Seal for Named {
  fn hides(&self) -> bool {
    false
  }

  fn overhead(&self) -> usize {
    4
  }

  fn seal(&self, _: &[u8], token: &mut [u8], len: usize) -> Result<usize, SealError> {
    token[len..][..4].copy_from_slice(b"seal");
    Ok(len + 4)
  }

  fn open(&self, _: &[u8], token: &mut [u8]) -> Result<usize, SealError> {
    token
      .strip_suffix(b"seal")
      .map(<[u8]>::len)
      .ok_or(SealError)
  }
}

/// An issue whose title and weight do not lie in an operand.
#[derive(Debug)]
struct Heavy(NumberBuf);

impl Row for Heavy {
  type Of = Issue;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 | 1 => cell::<i64>(&5),
      2 => cell::<Text>(&LONG),
      3 => Cell::Value(ValueRef::Number(self.0.as_number())),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

/// An issue that borrows its weight, as a row out of a store's buffer does.
struct Lent<'r>(&'r NumberBuf);

impl Row for Lent<'_> {
  type Of = Issue;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      3 => Cell::Value(ValueRef::Number(self.0.as_number())),
      _ => cell::<i64>(&5),
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

/// Neither the rows of a page nor what they borrow has to live for ever.
#[test]
fn pages_of_rows_that_borrow_are_kept_and_joined() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let query = gate.check(Request::<Issue>::list().order([Issue::WEIGHT.asc()]));
  let query = query.unwrap();
  let weights = ["2", "1"].map(|text| NumberBuf::parse(text, 9).unwrap());
  let rows = weights.each_ref().map(Lent);
  let of = query.matcher().unwrap();
  let pages: Vec<Page<&Lent<'_>>> = [&rows[..1], &rows[1..], &rows]
    .into_iter()
    .map(|rows| of.page(&gate, rows).unwrap())
    .collect();
  let all: Vec<_> = pages.iter().flat_map(Page::items).collect();
  let want = [&rows[0], &rows[1], &rows[1], &rows[0]];
  assert_eq!(all.len(), 4);
  assert!(
    all
      .iter()
      .zip(want)
      .all(|(row, want)| std::ptr::eq(**row, want))
  )
}

/// A query with an order, its page, the tokens of that and the pages beside it: all of it is in the
/// caller's memory.
#[test]
fn a_page_beside_the_heap_asks_it_for_nothing() {
  // it ends in zeros, and has too many bytes to lie in an operand
  let weight = NumberBuf::parse(&format!("1{:080}.000", 0), 99).unwrap();
  let rows = [Heavy(weight)];
  fn page<A: Allocator + Clone + Debug>(rows: &[Heavy], a: A) -> Result<impl Debug, Rejection> {
    let settings = Settings::new();
    let gate = Gate::trusted(&settings).with_seal(&Named, LONG.0.as_bytes());
    let list = || {
      let keys = [Issue::TITLE.asc(), Issue::WEIGHT.asc()];
      Request::<Issue, A>::list_in(a.clone()).order(keys)
    };
    let first = gate.check(list())?;
    let of = first.matcher()?;
    let page = of.page(&gate, rows)?;
    let token = of.token(&gate, page.items()[0])?;
    let next = gate.check(list().take(Take::first(9).after(token.as_str())))?;
    let back = gate.check(list().take(Take::last(9).before(token.as_str())))?;
    // nothing lies beyond the only row
    let none = [&next, &back].map(|query| {
      let page = query.matcher()?.page(&gate, rows)?;
      Ok::<_, Rejection>(page.items().len())
    });
    let [after, before] = none;
    Ok((page, token.into_text(), next, back, after?, before?))
  }
  let said = format!("{:?}", page(&rows, Global));
  assert!(
    said.starts_with("Ok(") && said.contains("Position(3 values)") && said.ends_with("0, 0))"),
    "{said}"
  );
  let asked = whole_or_out_of_memory(|memory| {
    let there = beside(|| page(&rows, memory));
    assert!(memory.refused() > 0 || there == said, "{there}, and {said}");
    there
  });
  assert!(asked > 20, "{asked}");
  assert!(whole(|| page(&rows, Global)) > 20)
}

/// Paging many rows allocates one candidate buffer beside its tokens, regardless of how many rows
/// match.
#[test]
fn a_page_of_many_rows_allocates_one_candidate_buffer() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let rows: Vec<Project> = (0..100).rev().map(|id| Project { id }).collect();
  let memory = Metered::granting_all();
  let none = Metered::granting(0);
  let query = gate
    .check(Request::<Project, _>::list_in(&memory).take(Take::first(20)))
    .unwrap();
  let of = query.matcher().unwrap();

  let before_token = memory.asked();
  let token = Heap::metered(&none, || of.token(&gate, &rows[0]).unwrap());
  let token_asks = memory.asked() - before_token;
  Heap::metered(&none, || drop(token));

  let before_page = memory.asked();
  let page = Heap::metered(&none, || of.page(&gate, &rows).unwrap());
  let page_asks = memory.asked() - before_page;
  let ids: Vec<i64> = page.items().iter().map(|r| r.id).collect();
  Heap::metered(&none, || drop(page));
  assert_eq!(none.asked(), 0);
  assert_eq!(ids, (0..20).collect::<Vec<_>>());
  assert_eq!(page_asks, 1 + 2 * token_asks);
}

/// Multi-row paging surfaces every allocation refusal as `OutOfMemory` without aborting.
#[test]
fn a_multi_row_page_is_whole_or_out_of_memory() {
  let rows: Vec<Project> = (0..16).rev().map(|id| Project { id }).collect();
  fn page<A: Allocator + Clone + Debug>(rows: &[Project], a: A) -> Result<impl Debug, Rejection> {
    let settings = Settings::new();
    let gate = Gate::trusted(&settings);
    let query = gate.check(Request::<Project, A>::list_in(a).take(Take::first(10)))?;
    let of = query.matcher()?;
    let page = of.page(&gate, rows)?;
    let ids: [i64; 10] = core::array::from_fn(|i| page.items()[i].id);
    Ok((
      page.items().len(),
      page.before(),
      page.after(),
      page.start().is_some(),
      page.end().is_some(),
      ids,
    ))
  }
  let said = format!("{:?}", page(&rows, Global));
  assert!(
    said.starts_with("Ok((10, ") && said.contains("[0, 1, 2, 3, 4, 5, 6, 7, 8, 9]"),
    "{said}"
  );
  let asked = whole_or_out_of_memory(|memory| {
    let there = beside(|| page(&rows, memory));
    assert!(memory.refused() > 0 || there == said, "{there}, and {said}");
    there
  });
  assert!(asked > 5, "{asked}");
  assert!(whole(|| page(&rows, Global)) > 5);
}

/// Its note is longer than its type says.
struct Memo;

impl Memo {
  const ID: Path<Memo, i64> = Path::new(0);
  const NAME: Path<Memo, Text> = Path::new(1);
  const NOTE: Path<Memo, Text> = Path::new(2);
}

impl Row for Memo {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => cell::<i64>(&5),
      1 => cell::<Text>(&Text("not in the handle, and no longer")),
      _ => cell::<Text>(&LONG),
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for Memo {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "Memo",
    &[
      Memo::ID.named("id"),
      Memo::NAME.named("name").with_max(32),
      Memo::NOTE.named("note").with_max(32),
    ],
    &[],
  );
}

impl Entity for Memo {
  type Key = i64;
  type KeyPaths = (Path<Memo, i64>,);
  const KEY: Self::KeyPaths = (Memo::ID,);
}

/// What is wrong with a token is said before its values are kept, and a length that it claims asks for
/// nothing.
#[test]
fn a_token_that_is_none_takes_no_memory_for_its_values() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let weight = NumberBuf::parse(&format!("1{:080}", 0), 99).unwrap();
  let list = || Request::<Issue>::list().order([Issue::TITLE.asc(), Issue::WEIGHT.asc()]);
  let query = gate.check(list()).unwrap();
  let token = query.matcher().unwrap().token(&gate, &Heavy(weight));
  let token = token.unwrap().to_string();
  let ask = |request: Request<Issue>| {
    let own = Metered::granting_all();
    let said = Heap::metered(&own, || gate.check(request).map(drop));
    (format!("{said:?}"), own.asked())
  };
  let with = |token: &str| ask(list().take(Take::first(1).after(token)));
  // what it takes to unpack a text of so many letters: one buffer, which is a block for its count and
  // one for its bytes if they do not lie in the handle
  let unpacked = |letters: usize| {
    let own = Metered::granting_all();
    let bytes = Heap::metered(&own, || {
      packvec::BytesMut::try_zeroed_in(letters * 3 / 4, Global).map(|bytes| bytes.len())
    });
    assert_eq!(bytes.ok(), Some(letters * 3 / 4));
    own.asked()
  };
  // no token at all is not even unpacked, and what is not a token has room for its own bytes alone
  let (said, none) = with("!");
  assert_eq!(said, "Err(Token(Text))");
  let cut = &token[..token.len() - 4];
  assert!(unpacked(cut.len()) > 0);
  let room = none + unpacked(cut.len());
  assert_eq!(with(cut), ("Err(Token(Cut))".into(), room));
  // behind the fingerprint, the tag of a text and a length of four gigabytes
  let claims = format!("{}Bf____8P", &token[..12]);
  let room = none + unpacked(claims.len());
  assert_eq!(with(&claims), ("Err(Token(Cut))".into(), room));
  let (said, whole) = with(&token);
  assert_eq!(said, "Ok(())");
  assert!(whole > none + unpacked(token.len()), "{whole} {none}");
  // nor is there any for a value that is longer than a client's may be, or for the one before it
  let settings = Settings::new().with_limits(Limits::untrusted().with(Limit::OperandBytes, 32));
  let (client, server) = (Gate::untrusted(&settings), Gate::trusted(&settings));
  let list = Request::<Memo>::list().order([Memo::NAME.asc(), Memo::NOTE.asc()]);
  let query = server.check(list.clone()).unwrap();
  let token = query.matcher().unwrap().token(&server, &Memo).unwrap();
  let with = |token: &str| {
    let own = Metered::granting_all();
    let list = list.clone().take(Take::first(1).after(token));
    let said = Heap::metered(&own, || client.check(list).map(drop));
    (said.unwrap_err().to_string(), own.asked())
  };
  let room = with("!").1 + unpacked(token.as_str().len());
  let over = "more than 32 bytes in an operand";
  assert_eq!(with(token.as_str()), (over.into(), room))
}
