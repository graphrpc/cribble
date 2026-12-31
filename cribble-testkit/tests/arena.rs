//! A program that takes all its memory at the start. What it reads, asks and keeps lies in an
//! arena; the heap grants nothing any more, and is not asked. Texts that come from outside are only
//! borrowed.
//!
//! case_a_number_for_a_text: E0277, "this operand cannot be borrowed for `Utf8Vec`"
//! case_a_text_for_a_number: E0271, "expected `&i64`, found `&str`"
//! case_a_text_for_an_enum: E0308, "expected `&Kind<_>`, found `&str`"
//! case_a_text_for_one_that_folds: E0277, "this operand cannot be borrowed for `Email`"
//! case_a_value_of_another_newtype: E0277, "this operand cannot be borrowed for `Email`"
//! case_a_row_of_another_composite: E0271, "`<Span as Row>::Of == Place`"
//! case_ends_of_another_type: E0277, "this operand cannot be borrowed for `Utf8Vec`"
//! case_rows_of_another_entity: E0271, "`<Project as Row>::Of == Issue`"
//! case_no_guard: E0308, "expected `Checked<Issue>`, found `Checked<Issue, NeedsGuard<Viewer>>`"
//! case_no_guard_matcher: E0599, "no method named `matcher`"
//! case_guard_twice: E0599, "no method named `guard`"
//! case_guard_from_another_type: E0308, "expected `&Viewer`, found `&i64`"
//! case_more_of_another_entity: E0308, "expected `Filter<Issue>`, found `Filter<Project>`"
//! case_a_matcher_of_another_entity: E0271, "`<Project as Row>::Of == Issue`"
#![allow(dead_code, unexpected_cfgs)]

use cribble::{enums::*, guard::*, input::*, ops, path::*, read::Reader, *};
use cribble_testkit::memory::{
  Arena, Heap, Metered, beside_the_heap as beside, whole_or_out_of_heap, whole_or_out_of_memory,
};
use packvec::Utf8Bytes;
use std::{
  alloc::{Allocator, Global},
  fmt::Debug,
};

#[global_allocator]
static HEAP: Heap = Heap;

// ---- what comes from outside: longer than what lies in a handle, so it takes memory to be kept
const ID: &str = "0198f3c2-7d0a-7c31-9a41-5b1c2f0e6d77";
const OTHER: &str = "0198f3c2-7d0a-7c31-9a41-5b1c2f0e6d78";
const LONG: &str = "a text that is longer than what lies in the handle";
const DAYS: [&str; 2] = [
  "2026-12-26T00:00:00.000000000+00:00",
  "2026-12-27T00:00:00.000000000+00:00",
];

// ---- values
/// One that it does not know is kept by its name.
#[derive(Debug)]
enum Kind<A: Allocator = Global> {
  Bug,
  Other(Utf8Bytes<A>),
}

static KIND: EnumMeta =
  EnumMeta::by_name("kind", &[EnumValue::new("bug")]).with_unknown::<Utf8Bytes>();

impl<A: Allocator> Scalar for Kind<A> {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Equal;
  const ENUM: Option<&'static EnumMeta> = Some(&KIND);

  fn lower(v: &Self) -> &str {
    match v {
      Self::Bug => "bug",
      Self::Other(name) => name.as_str(),
    }
  }
}

impl<A: Allocator + Clone> LiftIn<A> for Kind<A> {
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<Self, BadValue> {
    match KIND.lift(v)? {
      Meant::Unknown(Held::Name(name)) => Utf8Bytes::from_name_in(name, alloc)?
        .map(Self::Other)
        .ok_or(BadValue::Unknown(&KIND)),
      _ => Ok(Self::Bug),
    }
  }
}

/// Its own values from any memory.
impl<A: Allocator, B: Allocator> Borrows<Kind<B>> for Kind<A> {
  fn lower_borrowed(v: &Kind<B>) -> &str {
    Kind::lower(v)
  }

  fn storable_borrowed(v: &Kind<B>) -> Result<(), Unstorable> {
    Kind::storable(v)
  }
}

/// Every text is one, so it borrows what a text does; and its own values from any memory.
#[derive(Debug)]
struct UserId<A: Allocator = Global>(Utf8Bytes<A>);

impl<A: Allocator> Scalar for UserId<A> {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Equal;

  fn lower(v: &Self) -> &str {
    v.0.as_str()
  }
}

impl<A: Allocator, V: ?Sized> Borrows<V> for UserId<A>
where
  Utf8Bytes<A>: Borrows<V, Kind = kind::Text>,
{
  fn lower_borrowed(v: &V) -> &str {
    Utf8Bytes::<A>::lower_borrowed(v)
  }

  fn storable_borrowed(v: &V) -> Result<(), Unstorable> {
    Utf8Bytes::<A>::storable_borrowed(v)
  }
}

impl<A: Allocator, B: Allocator> Borrows<UserId<B>> for UserId<A> {
  fn lower_borrowed(v: &UserId<B>) -> &str {
    UserId::lower(v)
  }

  fn storable_borrowed(v: &UserId<B>) -> Result<(), Unstorable> {
    UserId::storable(v)
  }
}

/// Its constructor folds the case, so a bare text stands for none.
#[derive(Debug)]
struct Email<A: Allocator = Global>(Utf8Bytes<A>);

impl<A: Allocator> Scalar for Email<A> {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Equal;

  fn lower(v: &Self) -> &str {
    v.0.as_str()
  }
}

// ---- rows in any memory, and two that only borrow
#[derive(Debug)]
struct Place<A: Allocator = Global> {
  city: Utf8Bytes<A>,
  floor: Option<i64>,
}

/// From an instant up to another, each by its text.
#[derive(Debug)]
struct Span<A: Allocator = Global> {
  start: Utf8Bytes<A>,
  end: Utf8Bytes<A>,
}

#[derive(Debug)]
struct Issue<A: Allocator = Global> {
  id: Utf8Bytes<A>,
  title: Option<Utf8Bytes<A>>,
  kind: Kind<A>,
  author: UserId<A>,
  email: Email<A>,
  tenant: i64,
  place: Place<A>,
  open: Span<A>,
  tags: Vec<Utf8Bytes<A>, A>,
}

struct Project {
  id: i64,
}

/// An issue of which its key alone is known.
struct IssueKey<'a>(&'a str);

struct PlaceRef<'a> {
  city: &'a str,
  floor: Option<i64>,
}

/// The context of a guard.
#[derive(Clone, Copy)]
struct Viewer {
  tenant: i64,
}

impl Place {
  const CITY: Path<Place, Utf8Bytes> = Path::new(0);
  const FLOOR: Path<Place, i64, Maybe> = Path::new(1);
}

impl Span {
  const FROM: Path<Span, Utf8Bytes> = Path::new(0);
  const TO: Path<Span, Utf8Bytes> = Path::new(1);
}

impl Project {
  const ID: Path<Project, i64> = Path::new(0);
}

impl Issue {
  const ID: Path<Issue, Utf8Bytes> = Path::new(0);
  const TITLE: Path<Issue, Utf8Bytes, Maybe> = Path::new(1);
  const KIND: Path<Issue, Kind> = Path::new(2);
  const AUTHOR: Path<Issue, UserId> = Path::new(3);
  const EMAIL: Path<Issue, Email> = Path::new(4);
  const TENANT: Path<Issue, i64> = Path::new(5);
  const PLACE: Path<Issue, Whole<Place>> = Path::new(6);
  const OPEN: Path<Issue, Whole<Span>> = Path::new(7);
  const TAGS: Path<Issue, List<Utf8Bytes>> = Path::new(8);
}

fn cell<K: Scalar>(v: &K::Value) -> Cell<'_> {
  Cell::Value(K::lower(v).into())
}

fn text(v: &str) -> Cell<'_> {
  Cell::Value(ValueRef::Text(v))
}

/// A row without a collection.
macro_rules! rows {
  ($([$($of:tt)*] $row:ty as $entity:ty, $me:ident: $($n:literal => $cell:expr),+;)*) => { $(
    impl<$($of)*> Row for $row {
      type Of = $entity;

      fn cell(&self, member: u16) -> Cell<'_> {
        let $me = self;
        match member {
          $($n => $cell,)+
          _ => Cell::Null,
        }
      }

      fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        None
      }
    }
  )* };
}

rows! {
  [A: Allocator] Place<A> as Place, v:
    0 => text(&v.city),
    1 => v.floor.as_ref().map_or(Cell::Null, cell::<i64>);
  [] PlaceRef<'_> as Place, v:
    0 => text(v.city),
    1 => v.floor.as_ref().map_or(Cell::Null, cell::<i64>);
  [A: Allocator] Span<A> as Span, v: 0 => text(&v.start), 1 => text(&v.end);
  [] Project as Project, v: 0 => cell::<i64>(&v.id);
  [] IssueKey<'_> as Issue, v: 0 => text(v.0);
}

impl<A: Allocator> Row for Issue<A> {
  type Of = Issue;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => text(&self.id),
      1 => self.title.as_ref().map_or(Cell::Null, |v| text(v)),
      2 => cell::<Kind<A>>(&self.kind),
      3 => cell::<UserId<A>>(&self.author),
      4 => cell::<Email<A>>(&self.email),
      5 => cell::<i64>(&self.tenant),
      6 => Cell::Row(&self.place),
      7 => Cell::Row(&self.open),
      8 => Cell::List,
      _ => Cell::Null,
    }
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    (member == 8).then(|| self.tags.iter().any(|tag| f(text(tag))))
  }
}

impl Members for Place {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "Place",
    &[Place::CITY.named("city"), Place::FLOOR.named("floor")],
    &[],
  );
}

impl Composite for Place {
  type Ops = ops::Equal;
}

impl Members for Span {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new(
    "Span",
    &[Span::FROM.named("start"), Span::TO.named("end")],
    &[],
  );
}

impl Composite for Span {
  type Ops = ops::Equal;
}

impl Ranged for Span {
  type Point = Utf8Bytes;
  const START: Path<Span, Utf8Bytes> = Span::FROM;
  const END: Path<Span, Utf8Bytes> = Span::TO;
}

impl Members for Project {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new("Project", &[Project::ID.named("id")], &[]);
}

impl Entity for Project {
  type Key = i64;
  type KeyPaths = (Path<Project, i64>,);
  const KEY: Self::KeyPaths = (Project::ID,);
}

impl Members for Issue {
  type Guarding = NeedsGuard<Viewer>;
  const PARTS: Parts = Parts::new(
    "Issue",
    &[
      Issue::ID.named("id").with_max(36),
      Issue::TITLE.named("title"),
      Issue::KIND.named("kind"),
      Issue::AUTHOR.named("author"),
      Issue::EMAIL.named("email"),
      Issue::TENANT.named("tenant"),
      Issue::PLACE.named("place"),
      Issue::OPEN.named("open"),
      Issue::TAGS.named("tags"),
    ],
    &[],
  );
}

impl Entity for Issue {
  type Key = Utf8Bytes;
  type KeyPaths = (Path<Issue, Utf8Bytes>,);
  const KEY: Self::KeyPaths = (Issue::ID,);
}

/// The rows of its own tenant, and those of one author.
impl GuardIn for Issue {
  type By = Viewer;

  fn guard_in<'m>(by: &Viewer, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    let author = Issue::AUTHOR.within(memory).borrowed();
    Issue::TENANT
      .within(memory)
      .eq(by.tenant)
      .or(author.eq(OTHER))
  }
}

// ---- the program
/// A row that is read into that memory.
fn read<A: Allocator + Clone>(alloc: &A) -> Result<Issue<A>, BadValue> {
  let text = |v| Utf8Bytes::lift_in(ValueRef::Text(v), alloc);
  let mut tags = Vec::new_in(alloc.clone());
  tags.try_reserve(2).map_err(|_| OutOfMemory)?;
  tags.extend([text(LONG)?, text("ui")?]);
  Ok(Issue {
    id: text(ID)?,
    title: Some(text(LONG)?),
    kind: Kind::lift_in(ValueRef::Text(LONG), alloc)?,
    author: UserId(text(OTHER)?),
    email: Email(text(LONG)?),
    tenant: 7,
    place: Place {
      city: text(LONG)?,
      floor: None,
    },
    open: Span {
      start: text(DAYS[0])?,
      end: text(DAYS[1])?,
    },
    tags,
  })
}

/// Conditions whose operands are only borrowed: from outside, or from a row in that memory.
fn asked<A: Allocator + Clone>(row: &Issue<A>, a: A) -> [Filter<Issue, A>; 13] {
  let here = PlaceRef {
    city: LONG,
    floor: Some(3),
  };
  [
    Issue::ID.within(a.clone()).borrowed().is_in([ID, OTHER]),
    Issue::ID.within(a.clone()).borrowed().ne(&row.id),
    Issue::TITLE.within(a.clone()).borrowed().eq(LONG),
    Issue::KIND.within(a.clone()).borrowed().eq(&row.kind),
    Issue::AUTHOR.within(a.clone()).borrowed().eq(ID),
    Issue::AUTHOR.within(a.clone()).borrowed().ne(&row.author),
    Issue::PLACE.within(a.clone()).borrowed().eq(&here),
    Issue::PLACE.within(a.clone()).borrowed().ne(&row.place),
    Issue::OPEN
      .within(a.clone())
      .borrowed()
      .overlaps(DAYS[0]..DAYS[1]),
    Issue::OPEN
      .within(a.clone())
      .borrowed()
      .encloses(&row.open.start..&row.open.end),
    Issue::OPEN
      .within(a.clone())
      .borrowed()
      .enclosed_by(DAYS[0]..DAYS[0]),
    Issue::TAGS.within(a.clone()).borrowed().has(LONG),
    Issue::TAGS.within(a).borrowed().has_all(&row.tags),
  ]
}

/// From what was sent up to the questions, and a guard: all of it lies in `a`.
fn program<A: Allocator + Clone + Debug>(a: A) -> Result<impl Debug, BadValue> {
  let row = read(&a)?;
  let [one, more @ ..] = asked(&row, a.clone());
  let list = Request::list_in(a.clone())
    .filter(one.and(Filter::any_in(more, a.clone())))
    .order([Issue::ID.desc()])
    .take(Take::first(20).after(LONG));
  let copy = list.copy_in(a.clone());
  let named = Request::by_rows_in(&[IssueKey(ID), IssueKey(OTHER)], a.clone());
  let again = Request::by_rows_in([&row], a.clone());
  let guard = Issue::guard_in(&Viewer { tenant: 7 }, &a).copy_in(a.clone());
  Ok((row, list, copy, named, again, guard))
}

/// It goes on: what a client asks is checked, gets its guard and what the server's own code adds,
/// moves to another memory, and tells of a row whether it is in the answer.
fn checked<A: Allocator + Clone + Debug>(a: A) -> Result<impl Debug, BadValue> {
  let row = read(&a)?;
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let viewer = Viewer { tenant: 7 };
  let list = || {
    let [one, more @ ..] = asked(&row, a.clone());
    let list = Request::list_in(a.clone())
      .filter(one.and(Filter::any_in(more, a.clone())))
      .take(Take::first(20));
    let query = gate.check(list)?.guard(&viewer)?;
    let query = query.narrow(Issue::TITLE.within(a.clone()).is_present())?;
    let copy = query.copy_in(a.clone())?;
    let is = copy.matcher()?.matches(&row);
    Ok::<_, Rejection>((query, copy, is))
  };
  let named = || {
    let keys = Request::by_rows_in(&[IssueKey(OTHER), IssueKey(ID)], a.clone());
    let query = gate.check(keys)?.without_guard("a job of the service")?;
    let of = query.matcher()?;
    Ok::<_, Rejection>([of.matches(&row), of.matches(&IssueKey(LONG))])
  };
  Ok((list(), named()))
}

#[test]
fn a_program_in_an_arena_asks_the_heap_for_nothing() {
  let arena = Arena::new(1 << 16);
  let said = beside(|| program(&arena));
  assert_eq!(said, format!("{:?}", program(Global)));
  assert!(!said.contains("OutOfMemory") && arena.used() > 0, "{said}");
}

#[test]
fn a_program_is_whole_or_out_of_memory() {
  let asked = whole_or_out_of_memory(|memory| beside(|| program(memory)));
  assert!(asked > 60, "{asked}");
}

#[test]
fn a_query_in_an_arena_asks_the_heap_for_nothing() {
  let arena = Arena::new(1 << 18);
  let said = beside(|| checked(&arena));
  assert_eq!(said, format!("{:?}", checked(Global)));
  assert!(!said.contains("OutOfMemory"), "{said}");
  // the row is in the answer, and one of another key is not
  assert!(said.ends_with("true)), Ok([true, false])))"), "{said}");
}

#[test]
fn a_query_is_whole_or_out_of_memory() {
  let there = whole_or_out_of_memory(|memory| beside(|| checked(memory)));
  let heap = whole_or_out_of_heap(|| checked(Global));
  assert!(there > 100 && heap > 100, "{there} {heap}");
}

/// What a matcher looks up is there once it is made.
#[test]
fn a_row_asks_for_no_memory() {
  let (memory, settings) = (Metered::granting_all(), Settings::new());
  let row = read(&Global).unwrap();
  let title = Issue::TITLE.within(&memory);
  let asked = title
    .ascii_ci()
    .contains("LIES IN")
    .and(title.is_in([Utf8Bytes::copy_from_str(ID), Utf8Bytes::copy_from_str(LONG)]));
  let query = Gate::trusted(&settings).check(asked).unwrap();
  let query = query.guard(&Viewer { tenant: 7 }).unwrap();
  let of = query.matcher().unwrap();
  let before = memory.asked();
  let said = beside(|| of.matches(&row));
  assert_eq!((&*said, memory.asked()), ("true", before))
}

/// To pass an operand takes nothing, and to keep it takes what it does by value.
#[test]
fn a_borrowed_operand_takes_what_its_value_takes() {
  let (own, there) = (Metered::granting_all(), Metered::granting_all());
  let row = read(&&own).unwrap();
  let before = own.asked();
  let title = || Issue::TITLE.within(&there);
  drop(title().borrowed().eq(row.title.as_ref().unwrap()));
  let borrowed = there.asked();
  drop(title().eq(Utf8Bytes::copy_from_str(LONG)));
  assert!(borrowed > 0 && there.asked() == 2 * borrowed);
  assert_eq!((there.held(), own.asked()), (0, before))
}

/// What a client sends. Its lists lie in `A`, and its texts where the message does.
struct IssueFilter<A: Allocator> {
  or: Presence<Vec<IssueFilter<A>, A>>,
  title: Presence<TextualOrNull<&'static str, A>>,
  kind: Presence<Equal<Kind<A>, A>>,
  open: Presence<Stretch<&'static str>>,
  tags: Presence<Items<&'static str, Textual<&'static str, A>, A>>,
}

/// A derive would ask the same of the memory.
impl<A: Allocator> Default for IssueFilter<A> {
  fn default() -> Self {
    Self {
      or: Presence::Absent,
      title: Presence::Absent,
      kind: Presence::Absent,
      open: Presence::Absent,
      tags: Presence::Absent,
    }
  }
}

impl<B: Allocator> FilterInput for IssueFilter<B> {
  type Of = Issue;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
    r.or(&self.or);
    r.member(Issue::TITLE, &self.title);
    r.member(Issue::KIND, &self.kind);
    r.member(Issue::OPEN, &self.open);
    r.member(Issue::TAGS, &self.tags)
  }
}

/// Every sort of operand, each too long for a handle.
fn sent<A: Allocator + Clone>(a: &A) -> IssueFilter<A> {
  let list = |of: &[&'static str]| {
    let mut out = Vec::new_in(a.clone());
    out.extend_from_slice(of);
    out
  };
  let name = |v| Kind::Other(Utf8Bytes::try_copy_from_str_in(v, a.clone()).expect("room"));
  let mut or = Vec::new_in(a.clone());
  or.push(IssueFilter {
    title: TextualOrNull::default()
      .with_starts_with(Utf8Bytes::try_copy_from_str_in(LONG, a.clone()).expect("room"))
      .with_ascii_ci(true)
      .into(),
    kind: Equal::default().with_ne(name(LONG)).into(),
    ..IssueFilter::default()
  });
  or.push(IssueFilter {
    tags: Items::default()
      .with_any(Textual::default().with_eq(ID))
      .with_within_set(list(&[ID, LONG]))
      .with_count(Ordered::default().with_gt(0))
      .into(),
    ..IssueFilter::default()
  });
  IssueFilter {
    or: or.into(),
    title: TextualOrNull::default()
      .with_not_in(list(&[ID, OTHER]))
      .with_differs_from(ID)
      .into(),
    open: Stretch::default()
      .with_overlaps(input::Span::new(DAYS[0], DAYS[1]))
      .into(),
    ..IssueFilter::default()
  }
}

/// A client's filter, and then the same without the struct.
fn wanted<A: Allocator + Clone + Debug>(
  sent: &IssueFilter<impl Allocator>,
  a: A,
) -> Result<impl Debug, Rejection> {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let query = gate.check(gate.read_in(sent, a.clone()))?;
  let (request, ()) = gate.read_with(a, |r| {
    for v in [ID, LONG, OTHER] {
      r.at(Issue::TITLE, |r| r.open_in().push(v));
      r.open_or()
        .entry(|r| r.at(Issue::TENANT, |r| r.open_not_in().push(&7)));
    }
  });
  Ok((query, gate.check(request)?))
}

#[test]
fn a_filter_is_read_in_an_arena_without_the_heap() {
  let arena = Arena::new(1 << 16);
  let sent = sent(&&arena);
  let said = beside(|| wanted(&sent, &arena));
  assert_eq!(said, format!("{:?}", wanted(&sent, Global)));
  assert!(said.starts_with("Ok("), "{said}");
}

#[test]
fn a_filter_is_whole_or_out_of_memory() {
  let sent = sent(&Global);
  let asked = whole_or_out_of_memory(|memory| beside(|| wanted(&sent, memory)));
  assert!(asked > 20, "{asked}");
}

/// An arena keeps each block, so a filter that grew by one list at a time would fill it with copies.
#[test]
fn many_lists_ask_for_memory_a_few_times() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let memory = Metered::granting_all();
  // a small number asks for nothing itself, so that only what holds them grows
  let two = vec![7_i64, 8].into();
  let (request, ()) = gate.read_with(&memory, |r| {
    (0..200).for_each(|_| _ = r.at(Issue::TENANT, |r| r.is_in::<_, Global>(&two)))
  });
  drop(request);
  assert!((2..30).contains(&memory.asked()), "{}", memory.asked())
}

/// An arena takes no room back, so however many lists are said to be long, it gives what one such
/// request may need.
#[test]
fn many_long_lists_get_the_room_of_one_request() {
  let settings = Settings::new();
  let (gate, arena) = (Gate::untrusted(&settings), Arena::new(1 << 20));
  let most = settings.limits().get(Limit::Operands) as usize;
  let lists = settings.limits().get(Limit::Nodes);
  let (request, over) = gate.read_with(&arena, |r| {
    (0..lists).for_each(|_| _ = r.at(Issue::TENANT, |r| r.open_in().reserve(usize::MAX)));
    r.is_over()
  });
  drop(request);
  // an operand takes less than a hundred bytes, a node less than fifty, and a list of these grows
  let room = 100 * most + 4 * 50 * lists as usize;
  let used = arena.used();
  assert!(
    !over && (32 * most..room).contains(&used),
    "{used} of {room}"
  )
}

/// Memory that ends is no way past a limit, wherever it does. What is made of more operands than were
/// sent counts for as many as before.
#[test]
fn what_is_too_much_is_said_without_memory_too() {
  type Read = fn(&mut Reader<'_, Issue, &Metered>);
  let cases: [(Limit, u32, Read); 4] = [
    (Limit::Items, 2, |r| {
      _ = r.at(Issue::ID, |r| {
        let mut list = r.open_in();
        [ID, OTHER, LONG].iter().for_each(|v| list.push(*v))
      })
    }),
    (Limit::Operands, 2, |r| {
      _ = r.at(Issue::TITLE, |r| r.starts_with(&Presence::Value(LONG)))
    }),
    (Limit::Operands, 3, |r| {
      let days = input::Span::new(DAYS[0], DAYS[1]);
      _ = r.at(Issue::OPEN, |r| r.overlaps(&Presence::Value(days)))
    }),
    (Limit::Operands, 2, |r| {
      let place = PlaceRef {
        city: LONG,
        floor: Some(1),
      };
      _ = r.at(Issue::PLACE, |r| r.eq(&Presence::Value(place)))
    }),
  ];
  for (which, most, too_much) in cases {
    let settings = Settings::new().with_limits(Limits::untrusted().with(which, most));
    let gate = Gate::untrusted(&settings);
    let read = |granted| {
      let memory = Metered::granting(granted);
      let (request, ()) = gate.read_with(&memory, |r| {
        r.at(Issue::AUTHOR, |r| r.eq(&Presence::Value(LONG)));
        too_much(r)
      });
      let why = gate.check(request).map(|_| ()).unwrap_err();
      (why, memory.asked())
    };
    let (why, asked) = read(usize::MAX);
    let over =
      matches!(why, Rejection::Limit(over) if (over.which(), over.most()) == (which, most));
    assert!(over && asked > 1, "{asked} {why}");
    for granted in 0..asked {
      assert_eq!(read(granted).0, why, "{which}, {granted}")
    }
  }
}

/// What passes a limit is not made: nothing is asked for it, neither for an operator nor for an item
/// of a list.
#[test]
fn what_is_too_much_asks_for_no_memory() {
  let long = LONG.len() as u32;
  let asked = |which, most, list: bool| {
    let settings = Settings::new().with_limits(Limits::untrusted().with(which, most));
    let (memory, mut asked) = (Metered::granting_all(), vec![]);
    let (request, ()) = Gate::untrusted(&settings).read_with(&memory, |r| {
      r.at(Issue::TITLE, |r| {
        for _ in 0..2 {
          match list {
            true => r.open_in().push(LONG),
            false => r.eq(&Presence::Value(LONG)),
          }
          asked.push(memory.asked())
        }
      });
    });
    drop(request);
    asked
  };
  let cases = [
    (Limit::Nodes, 1, false),
    (Limit::Operands, 1, false),
    (Limit::Operands, 1, true),
    (Limit::Bytes, long, false),
    (Limit::Bytes, long, true),
    (Limit::Items, 1, true),
  ];
  for (which, most, list) in cases {
    let [one, two] = asked(which, most, list)[..] else {
      unreachable!()
    };
    assert!(one > 0 && two == one, "{which}, {list}: {one}, {two}");
    // where it is not too much, there is something to ask for
    let more = asked(which, 2 * most, list);
    assert!(more[1] > more[0], "{which}, {list}: {more:?}");
    assert_eq!(asked(Limit::OperandBytes, long - 1, list), [0, 0])
  }
}

/// A list has its page, and the page after that by its token.
#[test]
fn a_page_goes_on_in_an_arena() {
  fn pages<A: Allocator + Clone + Debug>(a: A) -> Result<impl Debug, BadValue> {
    let (row, settings) = (read(&a)?, Settings::new());
    let gate = Gate::trusted(&settings);
    let pages = || {
      let list = || Request::list_in(a.clone()).order([Issue::TITLE.desc()]);
      let first = gate.check(list().take(Take::first(1)))?;
      let first = first.guard(&Viewer { tenant: 7 })?;
      // the one row twice is more than a page has
      let twice = [&row, &row];
      let page = first.matcher()?.page(&gate, twice)?;
      let token = page.end().ok_or(Rejection::OtherQuery)?;
      let next = gate.check(list().take(Take::first(1).after(token.as_str())))?;
      let next = next.guard(&Viewer { tenant: 7 })?;
      let after = next.matcher()?.page(&gate, twice)?;
      let says = [&page, &after].map(|page| (page.items().len(), page.before(), page.after()));
      let token = first.matcher()?.token(&gate, &row)?;
      Ok::<_, Rejection>((says, token.into_text(), next))
    };
    Ok(pages())
  }
  let arena = Arena::new(1 << 15);
  let said = beside(|| pages(&arena));
  assert_eq!(said, format!("{:?}", pages(Global)));
  let says = "Ok(Ok(([(1, No, Yes), (0, Perhaps, No)], ";
  assert!(said.starts_with(says) && arena.used() > 0, "{said}");
}

#[cfg(case_a_number_for_a_text)]
fn wrong() -> Filter<Issue> {
  Issue::TITLE.borrowed().eq(&5)
}

#[cfg(case_a_text_for_a_number)]
fn wrong() -> Filter<Issue> {
  Issue::TENANT.borrowed().is_in(["5"])
}

#[cfg(case_a_text_for_an_enum)]
fn wrong() -> Filter<Issue> {
  Issue::KIND.borrowed().eq("bug")
}

#[cfg(case_a_text_for_one_that_folds)]
fn wrong() -> Filter<Issue> {
  Issue::EMAIL.borrowed().is_in(["Bob@X.org"])
}

#[cfg(case_a_value_of_another_newtype)]
fn wrong(row: &Issue) -> Filter<Issue> {
  Issue::EMAIL.borrowed().is_in([&row.author])
}

#[cfg(case_a_row_of_another_composite)]
fn wrong(row: &Issue) -> Filter<Issue> {
  Issue::PLACE.borrowed().is_in([&row.open])
}

#[cfg(case_ends_of_another_type)]
fn wrong() -> Filter<Issue> {
  Issue::OPEN.borrowed().overlaps(&1..&2)
}

#[cfg(case_rows_of_another_entity)]
fn wrong(rows: &[Project]) -> Request<Issue> {
  Request::<Issue>::by_rows(rows)
}

/// What reads rows takes a query that has its guard.
#[cfg(case_no_guard)]
fn wrong(gate: Gate<'_>) -> Checked<Issue> {
  gate.check(Issue::TENANT.eq(7)).unwrap()
}

#[cfg(case_no_guard_matcher)]
fn wrong(query: Checked<Issue, NeedsGuard<Viewer>>) -> bool {
  query.matcher().is_ok()
}

#[cfg(case_guard_twice)]
fn wrong(query: Checked<Issue>) {
  let _ = query.guard(&Viewer { tenant: 7 });
}

#[cfg(case_guard_from_another_type)]
fn wrong(query: Checked<Issue, NeedsGuard<Viewer>>) {
  let _ = query.guard(&7_i64);
}

#[cfg(case_more_of_another_entity)]
fn wrong(query: Checked<Issue>) {
  let _ = query.narrow(Project::ID.eq(1));
}

#[cfg(case_a_matcher_of_another_entity)]
fn wrong(of: Matcher<'_, Issue>, row: Project) -> bool {
  of.matches(&row)
}
