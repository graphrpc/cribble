//! Derived filter inputs: every law, and every program that must not compile.
//!
//! case_field_without_a_member: E0599, "NO_SUCH_MEMBER", at "no_such_member:"
//! case_wrong_input_for_member: E0277, "does not hold the operators of this member", at "first_text:"
//! case_of_missing: "a filter names the entity or composite it is about", at "MissingOf"
//! case_tuple_struct: "a filter is a struct with named fields", at "TupleFilter"
//! case_composite_operator_on_entity: E0599, "Composite", at "eq:"
//! case_at_starts_at_another_entity: E0277, "this does not lead from `Ticket`", at "Other::ID"
//! case_filter_of_another_type: E0271, "type mismatch resolving", at "UserFilter)]"
//! case_member_beyond_guard_of_another_context: E0277, "a relation would reach rows that need a guard this side cannot give", at "guarded_place:"
//! case_filter_on_a_scalar: "`filter` stands on an entity or a composite", at "filter = BadScalarFilter"
//! case_at_and_skip_together: "at most one of `at`, `with` and `skip`", at "skip)]"
//! case_at_and_with_together: "at most one of `at`, `with` and `skip`", at "with = read_overdue)]"
//! case_filter_non_allocator: E0277, "Allocator", at "allocator = A)]"
//! case_with_async_fn: E0308, "expected future, found `()`", at "read_overdue_async)]"
//! case_with_result_fn: E0308, "expected `Result<(), ()>`, found `()`", at "read_overdue_result)]"
#![allow(dead_code, unexpected_cfgs)]

use cribble::{
  Ask, Entity, FieldRef, FilterInput, Filterable, Gate, InputFor, Policy, Rejection, Request,
  Settings, Use, Verdict,
  input::{Each, Items, Ordered, OrderedOrNull, Presence, Span, Textual, TextualOrNull, To},
  read::Reader,
};
#[cfg(case_member_beyond_guard_of_another_context)]
use cribble::{Filter, Guarded};
use cribble_testkit::memory::Metered;
use packvec::Utf8Bytes;
use std::{
  alloc::{Allocator, Global},
  cell::RefCell,
  marker::PhantomData,
};

// ---- shared entities and composites

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = equal, filter = PlaceFilter)]
struct Place {
  city: String,
  floor: Option<i64>,
}

#[derive(Clone, Default, cribble::FilterInput)]
#[cribble(of = Place)]
struct PlaceFilter {
  and: Presence<Vec<PlaceFilter>>,
  or: Presence<Vec<PlaceFilter>>,
  not: Presence<Box<PlaceFilter>>,
  is_null: Presence<bool>,
  differs_from: Presence<Place>,
  eq: Presence<Place>,
  ne: Presence<Place>,
  is_in: Presence<Vec<Place>>,
  not_in: Presence<Vec<Place>>,
  city: Presence<Textual<String>>,
  floor: Presence<OrderedOrNull<i64>>,
}

#[derive(Clone, Default)]
struct HandPlaceFilter {
  and: Presence<Vec<HandPlaceFilter>>,
  or: Presence<Vec<HandPlaceFilter>>,
  not: Presence<Box<HandPlaceFilter>>,
  is_null: Presence<bool>,
  differs_from: Presence<Place>,
  eq: Presence<Place>,
  ne: Presence<Place>,
  is_in: Presence<Vec<Place>>,
  not_in: Presence<Vec<Place>>,
  city: Presence<Textual<String>>,
  floor: Presence<OrderedOrNull<i64>>,
}

impl FilterInput for HandPlaceFilter {
  type Of = Place;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Place, A>) {
    r.and(&self.and);
    r.or(&self.or);
    r.not(&self.not);
    r.is_null(&self.is_null);
    r.differs_from(&self.differs_from);
    r.eq(&self.eq);
    r.ne(&self.ne);
    r.is_in(&self.is_in);
    r.not_in(&self.not_in);
    r.member(Place::CITY, &self.city);
    r.member(Place::FLOOR, &self.floor);
  }
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = ordered, range(start, end), filter = ShiftFilter)]
struct Shift {
  start: i64,
  end: i64,
}

#[derive(Clone, Default, cribble::FilterInput)]
#[cribble(of = Shift)]
struct ShiftFilter {
  and: Presence<Vec<ShiftFilter>>,
  or: Presence<Vec<ShiftFilter>>,
  not: Presence<Box<ShiftFilter>>,
  is_null: Presence<bool>,
  differs_from: Presence<Shift>,
  eq: Presence<Shift>,
  ne: Presence<Shift>,
  is_in: Presence<Vec<Shift>>,
  not_in: Presence<Vec<Shift>>,
  overlaps: Presence<Span<i64>>,
  encloses: Presence<Span<i64>>,
  enclosed_by: Presence<Span<i64>>,
  start: Presence<Ordered<i64>>,
  end: Presence<Ordered<i64>>,
}

#[derive(Clone, Default)]
struct HandShiftFilter {
  and: Presence<Vec<HandShiftFilter>>,
  or: Presence<Vec<HandShiftFilter>>,
  not: Presence<Box<HandShiftFilter>>,
  is_null: Presence<bool>,
  differs_from: Presence<Shift>,
  eq: Presence<Shift>,
  ne: Presence<Shift>,
  is_in: Presence<Vec<Shift>>,
  not_in: Presence<Vec<Shift>>,
  overlaps: Presence<Span<i64>>,
  encloses: Presence<Span<i64>>,
  enclosed_by: Presence<Span<i64>>,
  start: Presence<Ordered<i64>>,
  end: Presence<Ordered<i64>>,
}

impl FilterInput for HandShiftFilter {
  type Of = Shift;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Shift, A>) {
    r.and(&self.and);
    r.or(&self.or);
    r.not(&self.not);
    r.is_null(&self.is_null);
    r.differs_from(&self.differs_from);
    r.eq(&self.eq);
    r.ne(&self.ne);
    r.is_in(&self.is_in);
    r.not_in(&self.not_in);
    r.overlaps(&self.overlaps);
    r.encloses(&self.encloses);
    r.enclosed_by(&self.enclosed_by);
    r.member(Shift::START, &self.start);
    r.member(Shift::END, &self.end);
  }
}

#[derive(cribble::Entity)]
#[cribble(unguarded, filter = UserFilter)]
struct User {
  #[cribble(key)]
  id: i64,
  name: String,
}

#[derive(Clone, Default, cribble::FilterInput)]
#[cribble(of = User)]
struct UserFilter {
  id: Presence<Ordered<i64>>,
  name: Presence<Textual<String>>,
}

#[derive(Clone, Default)]
struct HandUserFilter {
  id: Presence<Ordered<i64>>,
  name: Presence<Textual<String>>,
}

impl FilterInput for HandUserFilter {
  type Of = User;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, User, A>) {
    r.member(User::ID, &self.id);
    r.member(User::NAME, &self.name);
  }
}

/// Entity with two of one input in every sort: two scalars (`i64`), two nullable texts
/// (`Option<String>`), two composites of one type (`Place`), two lists (`Vec<String>`),
/// two to-one relations to `User`, and two to-many relations to `User`, plus a ranged composite.
#[derive(cribble::Entity)]
#[cribble(unguarded, filter = TicketFilter)]
struct Ticket {
  #[cribble(key)]
  id: i64,
  a: i64,
  b: i64,
  first_text: Option<String>,
  second_text: Option<String>,
  home: Option<Place>,
  work: Option<Place>,
  tags: Vec<String>,
  labels: Vec<String>,
  #[cribble(ref(author = User))]
  author_id: i64,
  #[cribble(ref(assignee = User))]
  assignee_id: i64,
  #[cribble(ref(watchers = User))]
  watcher_ids: Vec<i64>,
  #[cribble(ref(reviewers = User))]
  reviewer_ids: Vec<i64>,
  shift: Option<Shift>,
}

#[derive(Clone, Default, cribble::FilterInput)]
#[cribble(of = Ticket)]
struct TicketFilter {
  and: Presence<Vec<TicketFilter>>,
  or: Presence<Vec<TicketFilter>>,
  not: Presence<Box<TicketFilter>>,
  a: Presence<Ordered<i64>>,
  b: Presence<Ordered<i64>>,
  first_text: Presence<TextualOrNull<String>>,
  second_text: Presence<TextualOrNull<String>>,
  home: Presence<PlaceFilter>,
  work: Presence<PlaceFilter>,
  tags: Presence<Items<String, Textual<String>>>,
  labels: Presence<Items<String, Textual<String>>>,
  author: Presence<To<UserFilter>>,
  assignee: Presence<To<UserFilter>>,
  watchers: Presence<Each<UserFilter>>,
  reviewers: Presence<Each<UserFilter>>,
  shift: Presence<ShiftFilter>,
}

#[derive(Clone, Default)]
struct HandTicketFilter {
  and: Presence<Vec<HandTicketFilter>>,
  or: Presence<Vec<HandTicketFilter>>,
  not: Presence<Box<HandTicketFilter>>,
  a: Presence<Ordered<i64>>,
  b: Presence<Ordered<i64>>,
  first_text: Presence<TextualOrNull<String>>,
  second_text: Presence<TextualOrNull<String>>,
  home: Presence<HandPlaceFilter>,
  work: Presence<HandPlaceFilter>,
  tags: Presence<Items<String, Textual<String>>>,
  labels: Presence<Items<String, Textual<String>>>,
  author: Presence<To<HandUserFilter>>,
  assignee: Presence<To<HandUserFilter>>,
  watchers: Presence<Each<HandUserFilter>>,
  reviewers: Presence<Each<HandUserFilter>>,
  shift: Presence<HandShiftFilter>,
}

impl FilterInput for HandTicketFilter {
  type Of = Ticket;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Ticket, A>) {
    r.and(&self.and);
    r.or(&self.or);
    r.not(&self.not);
    r.member(Ticket::A, &self.a);
    r.member(Ticket::B, &self.b);
    r.member(Ticket::FIRST_TEXT, &self.first_text);
    r.member(Ticket::SECOND_TEXT, &self.second_text);
    r.member(Ticket::HOME, &self.home);
    r.member(Ticket::WORK, &self.work);
    r.member(Ticket::TAGS, &self.tags);
    r.member(Ticket::LABELS, &self.labels);
    r.member(Ticket::AUTHOR, &self.author);
    r.member(Ticket::ASSIGNEE, &self.assignee);
    r.member(Ticket::WATCHERS, &self.watchers);
    r.member(Ticket::REVIEWERS, &self.reviewers);
    r.member(Ticket::SHIFT, &self.shift);
  }
}

fn hand_place(f: &PlaceFilter) -> HandPlaceFilter {
  HandPlaceFilter {
    and: map_presence(&f.and, |v| v.iter().map(hand_place).collect()),
    or: map_presence(&f.or, |v| v.iter().map(hand_place).collect()),
    not: map_presence(&f.not, |v| Box::new(hand_place(v))),
    is_null: f.is_null,
    differs_from: f.differs_from.clone(),
    eq: f.eq.clone(),
    ne: f.ne.clone(),
    is_in: f.is_in.clone(),
    not_in: f.not_in.clone(),
    city: f.city.clone(),
    floor: f.floor.clone(),
  }
}

fn hand_shift(f: &ShiftFilter) -> HandShiftFilter {
  HandShiftFilter {
    and: map_presence(&f.and, |v| v.iter().map(hand_shift).collect()),
    or: map_presence(&f.or, |v| v.iter().map(hand_shift).collect()),
    not: map_presence(&f.not, |v| Box::new(hand_shift(v))),
    is_null: f.is_null,
    differs_from: f.differs_from.clone(),
    eq: f.eq.clone(),
    ne: f.ne.clone(),
    is_in: f.is_in.clone(),
    not_in: f.not_in.clone(),
    overlaps: f.overlaps.clone(),
    encloses: f.encloses.clone(),
    enclosed_by: f.enclosed_by.clone(),
    start: f.start.clone(),
    end: f.end.clone(),
  }
}

fn hand_user(f: &UserFilter) -> HandUserFilter {
  HandUserFilter {
    id: f.id.clone(),
    name: f.name.clone(),
  }
}

fn hand_ticket(f: &TicketFilter) -> HandTicketFilter {
  HandTicketFilter {
    and: map_presence(&f.and, |v| v.iter().map(hand_ticket).collect()),
    or: map_presence(&f.or, |v| v.iter().map(hand_ticket).collect()),
    not: map_presence(&f.not, |v| Box::new(hand_ticket(v))),
    a: f.a.clone(),
    b: f.b.clone(),
    first_text: f.first_text.clone(),
    second_text: f.second_text.clone(),
    home: map_presence(&f.home, hand_place),
    work: map_presence(&f.work, hand_place),
    tags: f.tags.clone(),
    labels: f.labels.clone(),
    author: map_presence(&f.author, |to| {
      let mut out = To::default();
      if let Presence::Value(u) = to.is() {
        out.set_is(hand_user(u));
      } else if to.is().is_null() {
        out.set_is(Presence::Null);
      }
      out.set_is_found(*to.is_found());
      out
    }),
    assignee: map_presence(&f.assignee, |to| {
      let mut out = To::default();
      if let Presence::Value(u) = to.is() {
        out.set_is(hand_user(u));
      } else if to.is().is_null() {
        out.set_is(Presence::Null);
      }
      out.set_is_found(*to.is_found());
      out
    }),
    watchers: map_presence(&f.watchers, |each| {
      let mut out = Each::default();
      if let Presence::Value(u) = each.any() {
        out.set_any(hand_user(u));
      }
      if let Presence::Value(u) = each.all() {
        out.set_all(hand_user(u));
      }
      if let Presence::Value(u) = each.none() {
        out.set_none(hand_user(u));
      }
      out.set_is_empty(*each.is_empty());
      out.set_count(each.count().clone());
      out
    }),
    reviewers: map_presence(&f.reviewers, |each| {
      let mut out = Each::default();
      if let Presence::Value(u) = each.any() {
        out.set_any(hand_user(u));
      }
      if let Presence::Value(u) = each.all() {
        out.set_all(hand_user(u));
      }
      if let Presence::Value(u) = each.none() {
        out.set_none(hand_user(u));
      }
      out.set_is_empty(*each.is_empty());
      out.set_count(each.count().clone());
      out
    }),
    shift: map_presence(&f.shift, hand_shift),
  }
}

fn map_presence<T, U>(p: &Presence<T>, f: impl FnOnce(&T) -> U) -> Presence<U> {
  match p {
    Presence::Absent => Presence::Absent,
    Presence::Null => Presence::Null,
    Presence::Value(v) => Presence::Value(f(v)),
  }
}

// ---- deterministic PRNG

struct Rng(u64);

impl Rng {
  fn next(&mut self) -> u64 {
    self.0 = self
      .0
      .wrapping_mul(0x5851_F42D_4C95_7F2D)
      .wrapping_add(0x1405_7B7E_F767_814F);
    self.0 >> 33
  }

  fn below(&mut self, n: u64) -> u64 {
    self.next() % n
  }

  fn chance(&mut self, one_in: u64) -> bool {
    self.below(one_in) == 0
  }

  fn num(&mut self) -> i64 {
    (self.below(7) as i64) - 2
  }

  fn word(&mut self) -> String {
    const WORDS: &[&str] = &["alpha", "beta", "gamma", "delta", "oslo", "bergen"];
    WORDS[self.below(WORDS.len() as u64) as usize].to_owned()
  }

  fn place(&mut self) -> Option<Place> {
    if self.chance(4) {
      return None;
    }
    let floor = if self.chance(3) {
      None
    } else {
      Some(self.num())
    };
    Some(Place {
      city: self.word(),
      floor,
    })
  }

  fn shift(&mut self) -> Option<Shift> {
    if self.chance(4) {
      return None;
    }
    let start = self.num();
    let end = start + (self.below(4) as i64) + 1;
    Some(Shift { start, end })
  }

  fn words(&mut self) -> Vec<String> {
    let n = self.below(4);
    (0..n).map(|_| self.word()).collect()
  }

  fn ticket(&mut self, id: i64) -> Ticket {
    Ticket {
      id,
      a: self.num(),
      b: self.num(),
      first_text: if self.chance(3) {
        None
      } else {
        Some(self.word())
      },
      second_text: if self.chance(3) {
        None
      } else {
        Some(self.word())
      },
      home: self.place(),
      work: self.place(),
      tags: self.words(),
      labels: self.words(),
      author_id: self.num(),
      assignee_id: self.num(),
      watcher_ids: (0..self.below(3)).map(|_| self.num()).collect(),
      reviewer_ids: (0..self.below(3)).map(|_| self.num()).collect(),
      shift: self.shift(),
    }
  }

  fn ordered(&mut self) -> Presence<Ordered<i64>> {
    if !self.chance(3) {
      return Presence::Absent;
    }
    let mut o = Ordered::default();
    match self.below(4) {
      0 => o.set_eq(self.num()),
      1 => o.set_gt(self.num()),
      2 => o.set_le(self.num()),
      _ => o.set_is_in(vec![self.num(), self.num()]),
    };
    Presence::Value(o)
  }

  fn text_or_null(&mut self) -> Presence<TextualOrNull<String>> {
    if !self.chance(3) {
      return Presence::Absent;
    }
    let mut t = TextualOrNull::default();
    match self.below(4) {
      0 => t.set_eq(self.word()),
      1 => t.set_is_null(self.chance(2)),
      2 => t.set_contains(Utf8Bytes::copy_from_str(&self.word()[..2])),
      _ => t.set_differs_from(self.word()),
    };
    Presence::Value(t)
  }

  fn place_filter(&mut self) -> Presence<PlaceFilter> {
    if !self.chance(3) {
      return Presence::Absent;
    }
    let mut f = PlaceFilter::default();
    match self.below(4) {
      0 => f.is_null = Presence::Value(self.chance(2)),
      1 => f.city = Presence::Value(Textual::default().with_eq(self.word())),
      2 => {
        let mut fl = OrderedOrNull::default();
        if self.chance(2) {
          fl.set_is_null(true);
        } else {
          fl.set_ge(self.num());
        }
        f.floor = Presence::Value(fl);
      }
      _ => {
        f.eq = Presence::Value(Place {
          city: self.word(),
          floor: if self.chance(2) {
            None
          } else {
            Some(self.num())
          },
        })
      }
    }
    Presence::Value(f)
  }

  fn items(&mut self) -> Presence<Items<String, Textual<String>>> {
    if !self.chance(3) {
      return Presence::Absent;
    }
    let mut it = Items::default();
    match self.below(4) {
      0 => it.set_has(self.word()),
      1 => it.set_has_any(vec![self.word(), self.word()]),
      2 => it.set_is_empty(self.chance(2)),
      _ => it.set_any(Textual::default().with_eq(self.word())),
    };
    Presence::Value(it)
  }

  fn shift_filter(&mut self) -> Presence<ShiftFilter> {
    if !self.chance(4) {
      return Presence::Absent;
    }
    let start = self.num();
    let end = start + (self.below(3) as i64) + 1;
    let mut s = ShiftFilter::default();
    match self.below(4) {
      0 => s.overlaps = Presence::Value(Span::new(start, end)),
      1 => s.encloses = Presence::Value(Span::new(start, end)),
      2 => s.enclosed_by = Presence::Value(Span::new(start, end)),
      _ => s.start = Presence::Value(Ordered::default().with_gt(start)),
    }
    Presence::Value(s)
  }

  fn user_filter(&mut self) -> UserFilter {
    let mut u = UserFilter::default();
    if self.chance(2) {
      u.id = Presence::Value(Ordered::default().with_eq(self.num()));
    } else {
      u.name = Presence::Value(Textual::default().with_eq(self.word()));
    }
    u
  }

  fn ticket_filter(&mut self, depth: u8, with_relations: bool) -> TicketFilter {
    let mut f = TicketFilter {
      a: self.ordered(),
      b: self.ordered(),
      first_text: self.text_or_null(),
      second_text: self.text_or_null(),
      home: self.place_filter(),
      work: self.place_filter(),
      tags: self.items(),
      labels: self.items(),
      shift: self.shift_filter(),
      ..TicketFilter::default()
    };
    if with_relations {
      if self.chance(2) {
        f.author = Presence::Value(To::default().with_is(self.user_filter()));
      }
      if self.chance(2) {
        f.assignee = Presence::Value(To::default().with_is(self.user_filter()));
      }
      if self.chance(2) {
        f.watchers = Presence::Value(Each::default().with_any(self.user_filter()));
      }
      if self.chance(2) {
        f.reviewers = Presence::Value(Each::default().with_any(self.user_filter()));
      }
    }
    if depth > 0 {
      if self.chance(4) {
        f.and = Presence::Value(vec![
          self.ticket_filter(depth - 1, with_relations),
          self.ticket_filter(depth - 1, with_relations),
        ]);
      }
      if self.chance(4) {
        f.or = Presence::Value(vec![
          self.ticket_filter(depth - 1, with_relations),
          self.ticket_filter(depth - 1, with_relations),
        ]);
      }
      if self.chance(4) {
        f.not = Presence::Value(Box::new(self.ticket_filter(depth - 1, with_relations)));
      }
    }
    f
  }
}

struct RecordPolicy(RefCell<Vec<String>>);

impl Policy for RecordPolicy {
  fn check(&self, field: &FieldRef<'_>, usage: Use) -> Verdict {
    self
      .0
      .borrow_mut()
      .push(format!("{}.{}:{usage:?}", field.of(), field.name()));
    Verdict::Allow
  }
}

fn matched_ids<I: FilterInput<Of = Ticket>>(rows: &[Ticket], filter: &I) -> Vec<i64> {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let checked = gate.check(gate.read(filter)).unwrap();
  let matcher = checked.matcher().unwrap();
  rows
    .iter()
    .filter(|row| matcher.matches(*row))
    .map(|row| row.id)
    .collect()
}

// ---- derived == hand over random rows & random inputs (two of one input in each sort)

#[test]
fn a_derived_filter_matches_a_hand_written_one_over_random_rows_and_inputs() {
  let mut rng = Rng(0x5EED_1F04);
  let rows: Vec<Ticket> = (0..64).map(|id| rng.ticket(id)).collect();
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);

  let (mut selective, mut all_matched) = (0usize, 0usize);
  for _ in 0..200 {
    let derived = rng.ticket_filter(2, false);
    let hand = hand_ticket(&derived);
    let a = matched_ids(&rows, &derived);
    let b = matched_ids(&rows, &hand);
    assert_eq!(a, b);
    let pa = format!("{:?}", gate.check(gate.read(&derived)).unwrap());
    let pb = format!("{:?}", gate.check(gate.read(&hand)).unwrap());
    assert_eq!(pa, pb);
    if a.len() == rows.len() {
      all_matched += 1;
    } else {
      selective += 1;
    }
  }
  assert!(
    selective > 100 && all_matched > 0,
    "{selective} {all_matched}"
  );

  // Also test filters with the two `To<UserFilter>` and two `Each<UserFilter>` relations
  for _ in 0..100 {
    let derived = rng.ticket_filter(1, true);
    let hand = hand_ticket(&derived);
    let pa = RecordPolicy(RefCell::default());
    let pb = RecordPolicy(RefCell::default());
    let ca = Gate::trusted(&settings)
      .with_policy(&pa)
      .check(gate.read(&derived))
      .unwrap();
    let cb = Gate::trusted(&settings)
      .with_policy(&pb)
      .check(gate.read(&hand))
      .unwrap();
    assert_eq!(format!("{ca:?}"), format!("{cb:?}"));
    assert_eq!(pa.0.into_inner(), pb.0.into_inner());
  }
}

// ---- null refusal gives the exact field path for every field (direct, composite, at,
// fields, relation)

#[derive(cribble::Entity)]
#[cribble(unguarded, fields)]
struct BesideRow {
  #[cribble(key)]
  id: i64,
  score: i64,
  #[cribble(ref(owner = User))]
  owner_id: i64,
}

#[derive(Default, cribble::FilterInput)]
#[cribble(of = BesideRow, fields = BesideRowFields)]
struct BesideFilter {
  score: Presence<Ordered<i64>>,
  owner: Presence<To<UserFilter>>,
  #[cribble(at = BesideRowFields::OWNER.then(User::NAME))]
  owner_name: Presence<TextualOrNull<String>>,
}

#[derive(Default, cribble::FilterInput)]
#[cribble(of = Ticket)]
struct AtFilter {
  #[cribble(at = Ticket::B)]
  aliased_b: Presence<Ordered<i64>>,
  #[cribble(at = Ticket::HOME.then(Place::CITY))]
  home_city: Presence<TextualOrNull<String>>,
  #[cribble(at = Ticket::AUTHOR.then(User::NAME))]
  author_name: Presence<TextualOrNull<String>>,
}

fn refused_null<I: FilterInput<Of: Entity>>(filter: &I) -> (String, Option<Ask>) {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let err = gate.check(gate.read(filter)).unwrap_err();
  let Rejection::Null(why) = err else {
    panic!("expected Null refusal, got {err:?}");
  };
  (why.field().to_string(), why.ask())
}

#[test]
fn a_null_in_any_field_is_refused_with_that_fields_exact_path() {
  assert_eq!(
    refused_null(&TicketFilter {
      and: Presence::Null,
      ..TicketFilter::default()
    }),
    ("Ticket".into(), Some(Ask::And))
  );
  assert_eq!(
    refused_null(&TicketFilter {
      or: Presence::Null,
      ..TicketFilter::default()
    }),
    ("Ticket".into(), Some(Ask::Or))
  );
  assert_eq!(
    refused_null(&TicketFilter {
      not: Presence::Null,
      ..TicketFilter::default()
    }),
    ("Ticket".into(), Some(Ask::Not))
  );

  let cases: [(TicketFilter, &str, Option<Ask>); 16] = [
    (
      TicketFilter {
        a: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.a",
      None,
    ),
    (
      TicketFilter {
        b: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.b",
      None,
    ),
    (
      TicketFilter {
        first_text: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.first_text",
      None,
    ),
    (
      TicketFilter {
        second_text: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.second_text",
      None,
    ),
    (
      TicketFilter {
        home: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.home",
      None,
    ),
    (
      TicketFilter {
        work: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.work",
      None,
    ),
    (
      TicketFilter {
        home: Presence::Value(PlaceFilter {
          city: Presence::Null,
          ..PlaceFilter::default()
        }),
        ..TicketFilter::default()
      },
      "Ticket.home.city",
      None,
    ),
    (
      TicketFilter {
        work: Presence::Value(PlaceFilter {
          floor: Presence::Null,
          ..PlaceFilter::default()
        }),
        ..TicketFilter::default()
      },
      "Ticket.work.floor",
      None,
    ),
    (
      TicketFilter {
        tags: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.tags",
      None,
    ),
    (
      TicketFilter {
        labels: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.labels",
      None,
    ),
    (
      TicketFilter {
        author: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.author",
      None,
    ),
    (
      TicketFilter {
        assignee: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.assignee",
      None,
    ),
    (
      TicketFilter {
        watchers: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.watchers",
      None,
    ),
    (
      TicketFilter {
        reviewers: Presence::Null,
        ..TicketFilter::default()
      },
      "Ticket.reviewers",
      None,
    ),
    (
      TicketFilter {
        shift: Presence::Value(ShiftFilter {
          start: Presence::Null,
          ..ShiftFilter::default()
        }),
        ..TicketFilter::default()
      },
      "Ticket.shift.start",
      None,
    ),
    (
      TicketFilter {
        shift: Presence::Value(ShiftFilter {
          end: Presence::Null,
          ..ShiftFilter::default()
        }),
        ..TicketFilter::default()
      },
      "Ticket.shift.end",
      None,
    ),
  ];
  for (filter, expected_path, expected_ask) in cases {
    assert_eq!(refused_null(&filter), (expected_path.into(), expected_ask));
  }

  // behind `at`
  assert_eq!(
    refused_null(&AtFilter {
      aliased_b: Presence::Null,
      ..AtFilter::default()
    }),
    ("Ticket.b".into(), None)
  );
  assert_eq!(
    refused_null(&AtFilter {
      home_city: Presence::Null,
      ..AtFilter::default()
    }),
    ("Ticket.home.city".into(), None)
  );
  assert_eq!(
    refused_null(&AtFilter {
      author_name: Presence::Null,
      ..AtFilter::default()
    }),
    ("Ticket.author.name".into(), None)
  );

  // behind `fields`
  assert_eq!(
    refused_null(&BesideFilter {
      score: Presence::Null,
      ..BesideFilter::default()
    }),
    ("BesideRow.score".into(), None)
  );
  assert_eq!(
    refused_null(&BesideFilter {
      owner: Presence::Null,
      ..BesideFilter::default()
    }),
    ("BesideRow.owner".into(), None)
  );
  assert_eq!(
    refused_null(&BesideFilter {
      owner_name: Presence::Null,
      ..BesideFilter::default()
    }),
    ("BesideRow.owner.name".into(), None)
  );
}

// ---- `and`, `or`, `not` and all nine composite operators go to their own method

#[test]
fn groups_and_all_nine_composite_operators_go_to_their_own_methods() {
  let rows = [
    Ticket {
      id: 1,
      a: 1,
      b: 10,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: None,
    },
    Ticket {
      id: 2,
      a: 2,
      b: 20,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: Some(Shift { start: 1, end: 5 }),
    },
    Ticket {
      id: 3,
      a: 3,
      b: 30,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: Some(Shift { start: 2, end: 4 }),
    },
    Ticket {
      id: 4,
      a: 4,
      b: 40,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: Some(Shift { start: 6, end: 9 }),
    },
  ];
  let s15 = Shift { start: 1, end: 5 };
  let s24 = Shift { start: 2, end: 4 };
  let by_shift = |sf: ShiftFilter| TicketFilter {
    shift: Presence::Value(sf),
    ..TicketFilter::default()
  };

  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        eq: Presence::Value(s15.clone()),
        ..ShiftFilter::default()
      })
    ),
    vec![2]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        ne: Presence::Value(s15.clone()),
        ..ShiftFilter::default()
      })
    ),
    vec![3, 4]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        is_in: Presence::Value(vec![s15.clone(), s24.clone()]),
        ..ShiftFilter::default()
      })
    ),
    vec![2, 3]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        not_in: Presence::Value(vec![s15.clone(), s24.clone()]),
        ..ShiftFilter::default()
      })
    ),
    vec![4]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        is_null: Presence::Value(true),
        ..ShiftFilter::default()
      })
    ),
    vec![1]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        differs_from: Presence::Value(s15.clone()),
        ..ShiftFilter::default()
      })
    ),
    vec![1, 3, 4]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        overlaps: Presence::Value(Span::new(3, 7)),
        ..ShiftFilter::default()
      })
    ),
    vec![2, 3, 4]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        encloses: Presence::Value(Span::new(2, 4)),
        ..ShiftFilter::default()
      })
    ),
    vec![2, 3]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        enclosed_by: Presence::Value(Span::new(1, 5)),
        ..ShiftFilter::default()
      })
    ),
    vec![2, 3]
  );

  // composite's own and/or/not
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        and: Presence::Value(vec![
          ShiftFilter {
            start: Presence::Value(Ordered::default().with_ge(2)),
            ..ShiftFilter::default()
          },
          ShiftFilter {
            end: Presence::Value(Ordered::default().with_le(5)),
            ..ShiftFilter::default()
          },
        ]),
        ..ShiftFilter::default()
      })
    ),
    vec![3]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        or: Presence::Value(vec![
          ShiftFilter {
            is_null: Presence::Value(true),
            ..ShiftFilter::default()
          },
          ShiftFilter {
            eq: Presence::Value(s15.clone()),
            ..ShiftFilter::default()
          },
        ]),
        ..ShiftFilter::default()
      })
    ),
    vec![1, 2]
  );
  assert_eq!(
    matched_ids(
      &rows,
      &by_shift(ShiftFilter {
        not: Presence::Value(Box::new(ShiftFilter {
          eq: Presence::Value(s15),
          ..ShiftFilter::default()
        })),
        ..ShiftFilter::default()
      })
    ),
    vec![3, 4]
  );

  // null on each of the nine operators reports that exact operator's `Ask`
  let shift_path = "Ticket.shift";
  let null_ops: [(ShiftFilter, Ask); 9] = [
    (
      ShiftFilter {
        eq: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::Eq,
    ),
    (
      ShiftFilter {
        ne: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::Ne,
    ),
    (
      ShiftFilter {
        is_in: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::In,
    ),
    (
      ShiftFilter {
        not_in: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::NotIn,
    ),
    (
      ShiftFilter {
        is_null: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::IsNull,
    ),
    (
      ShiftFilter {
        differs_from: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::DiffersFrom,
    ),
    (
      ShiftFilter {
        overlaps: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::Overlaps,
    ),
    (
      ShiftFilter {
        encloses: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::Encloses,
    ),
    (
      ShiftFilter {
        enclosed_by: Presence::Null,
        ..ShiftFilter::default()
      },
      Ask::EnclosedBy,
    ),
  ];
  for (sf, ask) in null_ops {
    assert_eq!(refused_null(&by_shift(sf)), (shift_path.into(), Some(ask)));
  }
}

// ---- `at` wins over the field's name (including for `and`/`or`/`not` and composite ops)

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct NamedEntity {
  #[cribble(key)]
  id: i64,
  and: i64,
  eq: i64,
  is_null: i64,
  alpha: i64,
  beta: i64,
}

#[derive(Default, cribble::FilterInput)]
#[cribble(of = NamedEntity)]
struct AtWinsFilter {
  #[cribble(at = NamedEntity::AND)]
  and: Presence<Ordered<i64>>,
  #[cribble(at = NamedEntity::EQ)]
  eq: Presence<Ordered<i64>>,
  #[cribble(at = NamedEntity::IS_NULL)]
  is_null: Presence<Ordered<i64>>,
  #[cribble(at = NamedEntity::BETA)]
  alpha: Presence<Ordered<i64>>,
}

#[test]
fn at_wins_over_the_fields_name() {
  let matching = NamedEntity {
    id: 1,
    and: 10,
    eq: 20,
    is_null: 30,
    alpha: 1,
    beta: 2,
  };
  let wrong_and = NamedEntity {
    id: 2,
    and: 11,
    ..matching
  };
  let wrong_eq = NamedEntity {
    id: 3,
    eq: 21,
    ..matching
  };
  let wrong_is_null = NamedEntity {
    id: 4,
    is_null: 31,
    ..matching
  };
  let wrong_beta = NamedEntity {
    id: 5,
    alpha: 2,
    beta: 1,
    ..matching
  };
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let filter = AtWinsFilter {
    and: Ordered::default().with_eq(10).into(),
    eq: Ordered::default().with_eq(20).into(),
    is_null: Ordered::default().with_eq(30).into(),
    alpha: Ordered::default().with_eq(2).into(),
  };
  let checked = gate.check(gate.read(&filter)).unwrap();
  let matcher = checked.matcher().unwrap();
  assert!(matcher.matches(&matching));
  assert!(!matcher.matches(&wrong_and));
  assert!(!matcher.matches(&wrong_eq));
  assert!(!matcher.matches(&wrong_is_null));
  assert!(!matcher.matches(&wrong_beta));

  // Null refusal confirms `alpha` went to `BETA`, and `and`/`eq`/`is_null` went to members
  assert_eq!(
    refused_null(&AtWinsFilter {
      alpha: Presence::Null,
      ..AtWinsFilter::default()
    }),
    ("NamedEntity.beta".into(), None)
  );
  assert_eq!(
    refused_null(&AtWinsFilter {
      and: Presence::Null,
      ..AtWinsFilter::default()
    }),
    ("NamedEntity.and".into(), None)
  );
  assert_eq!(
    refused_null(&AtWinsFilter {
      eq: Presence::Null,
      ..AtWinsFilter::default()
    }),
    ("NamedEntity.eq".into(), None)
  );
  assert_eq!(
    refused_null(&AtWinsFilter {
      is_null: Presence::Null,
      ..AtWinsFilter::default()
    }),
    ("NamedEntity.is_null".into(), None)
  );
}

// ---- `skip` vs `with` (including inside `or`)

fn read_overdue<A: Allocator + Clone>(flag: &Presence<bool>, r: &mut Reader<'_, Ticket, A>) {
  match flag {
    Presence::Absent => {}
    Presence::Null => r.null(None),
    Presence::Value(true) => r.filter(|alloc| Ticket::A.within(alloc).lt(0)),
    Presence::Value(false) => r.filter(|alloc| Ticket::A.within(alloc).ge(0)),
  }
}

#[derive(Default, cribble::FilterInput)]
#[cribble(of = Ticket)]
struct WithAndSkipFilter {
  or: Presence<Vec<WithAndSkipFilter>>,
  a: Presence<Ordered<i64>>,
  #[cribble(with = read_overdue)]
  overdue: Presence<bool>,
  #[cribble(skip)]
  skipped_flag: bool,
  #[cribble(skip)]
  not_a_presence: String,
}

#[test]
fn with_holds_inside_or_and_skip_emits_no_call() {
  let rows = [
    Ticket {
      id: 1,
      a: -5,
      b: 0,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: None,
    },
    Ticket {
      id: 2,
      a: 10,
      b: 0,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: None,
    },
    Ticket {
      id: 3,
      a: 99,
      b: 0,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: None,
    },
  ];

  // `with` holds inside `or`
  let with_in_or = WithAndSkipFilter {
    or: Presence::Value(vec![
      WithAndSkipFilter {
        overdue: Presence::Value(true),
        ..WithAndSkipFilter::default()
      },
      WithAndSkipFilter {
        a: Ordered::default().with_eq(99).into(),
        ..WithAndSkipFilter::default()
      },
    ]),
    not_a_presence: String::from("ignored"),
    ..WithAndSkipFilter::default()
  };
  assert_eq!(matched_ids(&rows, &with_in_or), vec![1, 3]);

  // `skip` inside `or` leaves an empty filter branch, so `or` holds for every row
  let skip_in_or = WithAndSkipFilter {
    or: Presence::Value(vec![
      WithAndSkipFilter {
        skipped_flag: true,
        not_a_presence: String::from("ignored"),
        ..WithAndSkipFilter::default()
      },
      WithAndSkipFilter {
        a: Ordered::default().with_eq(99).into(),
        ..WithAndSkipFilter::default()
      },
    ]),
    ..WithAndSkipFilter::default()
  };
  assert_eq!(matched_ids(&rows, &skip_in_or), vec![1, 2, 3]);
}

// ---- `Filterable<M>`, `InputFor<Place, M>`, and filter own param `A` read into another memory

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = equal, filter = AllocPlaceFilter<_>)]
struct AllocPlace {
  city: String,
  floor: Option<i64>,
}

#[derive(cribble::FilterInput)]
#[cribble(of = AllocPlace, allocator = A)]
struct AllocPlaceFilter<A: Allocator = Global> {
  is_null: Presence<bool>,
  city: Presence<Textual<String, A>>,
  floor: Presence<OrderedOrNull<i64, A>>,
}

impl<A: Allocator> Default for AllocPlaceFilter<A> {
  fn default() -> Self {
    Self {
      is_null: Presence::Absent,
      city: Presence::Absent,
      floor: Presence::Absent,
    }
  }
}

#[derive(cribble::Entity)]
#[cribble(unguarded, filter = AllocItemFilter<_>)]
struct AllocItem {
  #[cribble(key)]
  id: i64,
  place: AllocPlace,
}

#[derive(cribble::FilterInput)]
#[cribble(of = AllocItem, allocator = A)]
struct AllocItemFilter<A: Allocator = Global> {
  id: Presence<Ordered<i64, A>>,
  place: Presence<InputFor<AllocPlace, A>>,
}

fn read_generic<E, M>(gate: &Gate<'_>, filter: &E::Filter) -> Request<E>
where
  E: Filterable<M> + Entity,
  M: Allocator,
{
  gate.read(filter)
}

#[test]
fn filterable_and_input_for_and_own_allocator_param_work_across_memories() {
  // Type-level check: InputFor<AllocPlace, &Metered> is AllocPlaceFilter<&Metered>
  fn same_type(_: InputFor<AllocPlace, &Metered>) {}
  let _: fn(AllocPlaceFilter<&Metered>) = same_type;

  let m1 = Metered::granting_all();
  let m2 = Metered::granting_all();
  let mut ids = Vec::new_in(&m1);
  ids.push(1);
  ids.push(2);
  let mut cities = Vec::new_in(&m1);
  cities.push(String::from("Oslo"));

  let filter: AllocItemFilter<&Metered> = AllocItemFilter {
    id: Presence::Value(Ordered::default().with_is_in(ids)),
    place: Presence::Value(AllocPlaceFilter {
      city: Presence::Value(Textual::default().with_is_in(cities)),
      ..AllocPlaceFilter::default()
    }),
  };
  assert!(m1.held() > 0);

  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);

  // Generic code over `E: Filterable<&Metered>` reads into `Global`
  let req = read_generic::<AllocItem, &Metered>(&gate, &filter);
  let checked = gate.check(req).unwrap();
  let matcher = checked.matcher().unwrap();
  let yes = AllocItem {
    id: 2,
    place: AllocPlace {
      city: "Oslo".into(),
      floor: None,
    },
  };
  let no_id = AllocItem {
    id: 3,
    place: AllocPlace {
      city: "Oslo".into(),
      floor: None,
    },
  };
  let no_city = AllocItem {
    id: 2,
    place: AllocPlace {
      city: "Bergen".into(),
      floor: None,
    },
  };
  assert!(matcher.matches(&yes) && !matcher.matches(&no_id) && !matcher.matches(&no_city));

  // Filter with own parameter `A = &Metered` (m1) is read into another memory (`&m2`)
  let req_m2 = gate.read_in(&filter, &m2);
  assert!(m2.held() > 0);
  let checked_m2 = gate.check(req_m2).unwrap();
  let matcher_m2 = checked_m2.matcher().unwrap();
  assert!(matcher_m2.matches(&yes) && !matcher_m2.matches(&no_id) && !matcher_m2.matches(&no_city));
}

// ---- empty filter is every row in `or` and none in `not` (`is_absent` NOT written)

#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct EmptyFilter {}

#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct UnitFilter;

#[derive(Default, cribble::FilterInput)]
#[cribble(of = Ticket)]
struct WrapEmptyFilter {
  or: Presence<Vec<EmptyFilter>>,
  not: Presence<Box<UnitFilter>>,
}

#[test]
fn empty_filter_is_every_row_in_or_and_none_in_not() {
  let mut rng = Rng(0xE117);
  let rows: Vec<Ticket> = (1..=5).map(|id| rng.ticket(id)).collect();
  let all_ids: Vec<i64> = (1..=5).collect();

  // Default filter with no field set matches every row
  assert_eq!(matched_ids(&rows, &TicketFilter::default()), all_ids);
  assert_eq!(matched_ids(&rows, &EmptyFilter {}), all_ids);
  assert_eq!(matched_ids(&rows, &UnitFilter), all_ids);

  // `or` with an empty filter holds for every row (even alongside an impossible branch)
  let or_empty = TicketFilter {
    or: Presence::Value(vec![
      TicketFilter::default(),
      TicketFilter {
        a: Ordered::default().with_is_in(vec![]).into(),
        ..TicketFilter::default()
      },
    ]),
    ..TicketFilter::default()
  };
  assert_eq!(matched_ids(&rows, &or_empty), all_ids);

  // `not` of an empty filter matches no row
  let not_empty = TicketFilter {
    not: Presence::Value(Box::new(TicketFilter::default())),
    ..TicketFilter::default()
  };
  assert!(matched_ids(&rows, &not_empty).is_empty());

  // `or: [EmptyFilter {}]` matches every row, `not: UnitFilter` matches none
  assert_eq!(
    matched_ids(
      &rows,
      &WrapEmptyFilter {
        or: Presence::Value(vec![EmptyFilter {}]),
        not: Presence::Absent,
      }
    ),
    all_ids
  );
  assert!(
    matched_ids(
      &rows,
      &WrapEmptyFilter {
        or: Presence::Absent,
        not: Presence::Value(Box::new(UnitFilter)),
      }
    )
    .is_empty()
  );
}

// ---- two fields that go to one member are two conditions

#[derive(Default, cribble::FilterInput)]
#[cribble(of = Ticket)]
struct TwoToOneFilter {
  a: Presence<Ordered<i64>>,
  #[cribble(at = Ticket::A)]
  a_upper: Presence<Ordered<i64>>,
}

#[test]
fn two_fields_going_to_one_member_are_two_conditions() {
  let rows: Vec<Ticket> = [5, 10, 15, 20, 25]
    .into_iter()
    .enumerate()
    .map(|(i, a)| Ticket {
      id: (i + 1) as i64,
      a,
      b: 0,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: None,
    })
    .collect();
  let filter = TwoToOneFilter {
    a: Ordered::default().with_gt(10).into(),
    a_upper: Ordered::default().with_lt(20).into(),
  };
  assert_eq!(matched_ids(&rows, &filter), vec![3]);
}

// ---- `cfg`-gated field takes its call with it (both OFF and ON)

#[derive(Default, cribble::FilterInput)]
#[cribble(of = Ticket)]
struct CfgFilter {
  a: Presence<Ordered<i64>>,
  #[cfg(any())]
  non_existent_member: Presence<Ordered<i64>>,
  #[cfg(test)]
  b: Presence<Ordered<i64>>,
  #[cfg(filter_cfg_probe)]
  #[cribble(at = Ticket::A)]
  probed_a: Presence<Ordered<i64>>,
}

#[test]
fn cfg_gated_field_takes_its_call_with_it() {
  let rows = [
    Ticket {
      id: 1,
      a: 1,
      b: 10,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: None,
    },
    Ticket {
      id: 2,
      a: 1,
      b: 20,
      first_text: None,
      second_text: None,
      home: None,
      work: None,
      tags: vec![],
      labels: vec![],
      author_id: 1,
      assignee_id: 1,
      watcher_ids: vec![],
      reviewer_ids: vec![],
      shift: None,
    },
  ];
  let filter = CfgFilter {
    a: Ordered::default().with_eq(1).into(),
    b: Ordered::default().with_eq(20).into(),
    #[cfg(filter_cfg_probe)]
    probed_a: Ordered::default().with_gt(0).into(),
  };
  assert_eq!(matched_ids(&rows, &filter), vec![2]);
}

// ---- custom crate path + generic non-allocator parameter with no extra bound

mod kept {
  pub use cribble as inner;
}

#[derive(kept::inner::FilterInput)]
#[cribble(of = Ticket, crate = crate::kept::inner)]
struct BorrowedFilter<'a, T> {
  first_text: Presence<TextualOrNull<&'a str>>,
  #[cribble(skip)]
  extra: PhantomData<T>,
}

struct NoBounds;

#[test]
fn custom_crate_and_unbounded_generic_parameter_compile_and_filter() {
  let ticket = |id, first_text: Option<&str>| Ticket {
    id,
    a: 0,
    b: 0,
    first_text: first_text.map(String::from),
    second_text: None,
    home: None,
    work: None,
    tags: vec![],
    labels: vec![],
    author_id: 1,
    assignee_id: 1,
    watcher_ids: vec![],
    reviewer_ids: vec![],
    shift: None,
  };
  let row = ticket(1, Some("hello"));
  let other = ticket(2, Some("world"));
  let none = ticket(3, None);
  let filter: BorrowedFilter<'_, NoBounds> = BorrowedFilter {
    first_text: Presence::Value(TextualOrNull::default().with_eq("hello")),
    extra: PhantomData,
  };
  assert_eq!(matched_ids(&[row, other, none], &filter), vec![1]);
}

// ---- an entity generic over its memory, filtered with `of = Issue`

mod generic_memory_entity {
  use super::*;
  use cribble::{LiftIn, Path, ValueRef};

  #[derive(cribble::Entity)]
  #[cribble(unguarded, allocator = A)]
  pub(super) struct Issue<A: Allocator = Global> {
    #[cribble(key)]
    pub(super) id: i64,
    pub(super) title: Utf8Bytes<A>,
  }

  #[derive(Clone, Default, cribble::FilterInput)]
  #[cribble(of = Issue)]
  pub(super) struct IssueFilter {
    pub(super) and: Presence<Vec<IssueFilter>>,
    pub(super) or: Presence<Vec<IssueFilter>>,
    pub(super) not: Presence<Box<IssueFilter>>,
    pub(super) id: Presence<Ordered<i64>>,
    pub(super) title: Presence<Textual<String>>,
  }

  #[derive(Clone, Default)]
  pub(super) struct HandIssueFilter {
    pub(super) and: Presence<Vec<HandIssueFilter>>,
    pub(super) or: Presence<Vec<HandIssueFilter>>,
    pub(super) not: Presence<Box<HandIssueFilter>>,
    pub(super) id: Presence<Ordered<i64>>,
    pub(super) title: Presence<Textual<String>>,
  }

  impl FilterInput for HandIssueFilter {
    type Of = Issue;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
      r.and(&self.and);
      r.or(&self.or);
      r.not(&self.not);
      r.member(Issue::ID, &self.id);
      r.member(Issue::TITLE, &self.title);
    }
  }

  pub(super) fn hand_issue(f: &IssueFilter) -> HandIssueFilter {
    HandIssueFilter {
      and: map_presence(&f.and, |v| v.iter().map(hand_issue).collect()),
      or: map_presence(&f.or, |v| v.iter().map(hand_issue).collect()),
      not: map_presence(&f.not, |v| Box::new(hand_issue(v))),
      id: f.id.clone(),
      title: f.title.clone(),
    }
  }

  pub(super) fn match_ids<A: Allocator>(
    rows: &[Issue<A>],
    filter: &impl FilterInput<Of = Issue>,
  ) -> Vec<i64> {
    let settings = Settings::new();
    let gate = Gate::untrusted(&settings);
    let checked = gate.check(gate.read(filter)).unwrap();
    let matcher = checked.matcher().unwrap();
    rows
      .iter()
      .filter(|row| matcher.matches(*row))
      .map(|row| row.id)
      .collect()
  }

  pub(super) fn id_constant() -> Path<Issue, i64> {
    Issue::ID
  }

  pub(super) fn row_in<A: Allocator + Clone>(id: i64, title: &str, memory: &A) -> Issue<A> {
    Issue {
      id,
      title: Utf8Bytes::lift_in(ValueRef::Text(title), memory).unwrap(),
    }
  }
}

#[test]
fn entity_generic_over_its_memory_is_filtered_by_derive_like_by_hand() {
  use generic_memory_entity::{Issue, IssueFilter, hand_issue, id_constant, match_ids, row_in};

  let id_path = id_constant();
  assert_ne!(id_path.steps(), Issue::TITLE.steps());

  let titles = [
    "a long title stored outside the inline handle for alpha",
    "a long title stored outside the inline handle for beta",
    "a long title stored outside the inline handle for alpha two",
    "short",
  ];
  let global_rows: Vec<Issue> = titles
    .iter()
    .enumerate()
    .map(|(i, t)| row_in((i + 1) as i64, t, &Global))
    .collect();

  let memory = Metered::granting_all();
  let metered_rows: Vec<Issue<&Metered>> = titles
    .iter()
    .enumerate()
    .map(|(i, t)| row_in((i + 1) as i64, t, &&memory))
    .collect();
  assert!(memory.held() > 0);

  let filters = [
    IssueFilter::default(),
    IssueFilter {
      id: Ordered::default().with_gt(1).into(),
      ..IssueFilter::default()
    },
    IssueFilter {
      title: Textual::default()
        .with_contains(Utf8Bytes::from("alpha"))
        .into(),
      ..IssueFilter::default()
    },
    IssueFilter {
      and: Presence::Value(vec![
        IssueFilter {
          id: Ordered::default().with_le(3).into(),
          ..IssueFilter::default()
        },
        IssueFilter {
          title: Textual::default()
            .with_contains(Utf8Bytes::from("alpha"))
            .into(),
          ..IssueFilter::default()
        },
      ]),
      ..IssueFilter::default()
    },
    IssueFilter {
      or: Presence::Value(vec![
        IssueFilter {
          id: Ordered::default().with_eq(2).into(),
          ..IssueFilter::default()
        },
        IssueFilter {
          title: Textual::default().with_eq(String::from("short")).into(),
          ..IssueFilter::default()
        },
      ]),
      ..IssueFilter::default()
    },
    IssueFilter {
      not: Presence::Value(Box::new(IssueFilter {
        title: Textual::default()
          .with_contains(Utf8Bytes::from("alpha"))
          .into(),
        ..IssueFilter::default()
      })),
      ..IssueFilter::default()
    },
  ];
  let expected: [&[i64]; 6] = [
    &[1, 2, 3, 4],
    &[2, 3, 4],
    &[1, 3],
    &[1, 3],
    &[2, 4],
    &[2, 4],
  ];

  for (filter, want) in filters.iter().zip(expected) {
    let hand = hand_issue(filter);
    let derived_global = match_ids(&global_rows, filter);
    let hand_global = match_ids(&global_rows, &hand);
    assert_eq!(derived_global, hand_global);
    assert_eq!(derived_global, want);

    let derived_metered = match_ids(&metered_rows, filter);
    let hand_metered = match_ids(&metered_rows, &hand);
    assert_eq!(derived_metered, hand_metered);
    assert_eq!(derived_metered, want);
  }
}

// ---- programs that must not compile

#[cfg(case_field_without_a_member)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadMember {
  no_such_member: Presence<Ordered<i64>>,
}

#[cfg(case_wrong_input_for_member)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadInput {
  first_text: Presence<Ordered<i64>>,
}

#[cfg(case_of_missing)]
#[derive(cribble::FilterInput)]
struct MissingOf {
  a: Presence<Ordered<i64>>,
}

#[cfg(case_tuple_struct)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct TupleFilter(Presence<Ordered<i64>>);

#[cfg(case_composite_operator_on_entity)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadOpOnEntity {
  eq: Presence<Ticket>,
}

#[cfg(case_at_starts_at_another_entity)]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Other {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_at_starts_at_another_entity)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadAt {
  #[cribble(at = Other::ID)]
  other_id: Presence<Ordered<i64>>,
}

#[cfg(case_filter_of_another_type)]
#[derive(cribble::Entity)]
#[cribble(unguarded, filter = UserFilter)]
struct WrongFilterEntity {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_member_beyond_guard_of_another_context)]
#[derive(Clone)]
struct OtherViewer;

#[cfg(case_member_beyond_guard_of_another_context)]
#[derive(cribble::Entity)]
#[cribble(guarded)]
struct Secret {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_member_beyond_guard_of_another_context)]
impl Guarded for Secret {
  type By = OtherViewer;

  fn guard(_: &OtherViewer) -> Filter<Self> {
    Filter::always()
  }
}

#[cfg(case_member_beyond_guard_of_another_context)]
#[derive(cribble::Composite)]
#[cribble(context = OtherViewer)]
struct GuardedPlace {
  #[cribble(ref(secret = Secret))]
  secret_id: i64,
}

#[cfg(case_member_beyond_guard_of_another_context)]
#[derive(cribble::FilterInput)]
#[cribble(of = GuardedPlace)]
struct GuardedPlaceFilter {
  secret_id: Presence<Ordered<i64>>,
}

#[cfg(case_member_beyond_guard_of_another_context)]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct PublicRow {
  #[cribble(key)]
  id: i64,
  guarded_place: GuardedPlace,
}

#[cfg(case_member_beyond_guard_of_another_context)]
#[derive(cribble::FilterInput)]
#[cribble(of = PublicRow)]
struct PublicRowFilter {
  guarded_place: Presence<GuardedPlaceFilter>,
}

#[cfg(case_filter_on_a_scalar)]
#[derive(Clone, Copy, PartialEq, cribble::Scalar)]
#[cribble(filter = BadScalarFilter)]
enum BadScalar {
  A,
}

#[cfg(case_at_and_skip_together)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadAtSkip {
  #[cribble(at = Ticket::A, skip)]
  a: Presence<Ordered<i64>>,
}

#[cfg(case_at_and_with_together)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadAtWith {
  #[cribble(at = Ticket::A, with = read_overdue)]
  a: Presence<bool>,
}

#[cfg(case_filter_non_allocator)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket, allocator = A)]
struct BadAlloc<A = i32> {
  #[cribble(skip)]
  marker: PhantomData<A>,
}

#[cfg(case_with_async_fn)]
async fn read_overdue_async<A: Allocator + Clone>(
  _: &Presence<bool>,
  _: &mut Reader<'_, Ticket, A>,
) {
}

#[cfg(case_with_async_fn)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadAsyncWith {
  #[cribble(with = read_overdue_async)]
  overdue: Presence<bool>,
}

#[cfg(case_with_result_fn)]
fn read_overdue_result<A: Allocator + Clone>(
  _: &Presence<bool>,
  _: &mut Reader<'_, Ticket, A>,
) -> Result<(), ()> {
  Ok(())
}

#[cfg(case_with_result_fn)]
#[derive(cribble::FilterInput)]
#[cribble(of = Ticket)]
struct BadResultWith {
  #[cribble(with = read_overdue_result)]
  overdue: Presence<bool>,
}
