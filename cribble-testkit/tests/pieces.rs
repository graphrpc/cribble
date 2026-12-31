//! A message in pieces, as whoever decodes one hands them over: every operator, in any order and as
//! often as it comes, with lists, groups and what stands inside something between them. None of it
//! ends in a panic, under any limits and in any memory, and memory that ends is told as nothing but
//! that.
#![allow(dead_code)]

use cribble::{
  Ask, Gate, Item, Limit, Limits, Link, List, Many, One, Path, Rejection, Settings, Whole,
  input::{Presence, Span},
  path::{CanBeNull, Maybe, Never},
  read::{Group, Reader},
};
use cribble_testkit::memory::Metered;
use std::alloc::{Allocator, Global};

#[derive(Clone, Debug, cribble::Composite)]
#[cribble(ops = equal, range(start, end))]
struct Stay {
  start: i64,
  end: i64,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, backref(issues = Issue::PROJECT))]
struct Project {
  #[cribble(key)]
  id: i64,
  name: String,
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Issue {
  #[cribble(key)]
  no: i64,
  title: Option<String>,
  #[cribble(ref(project = Project))]
  project_id: i64,
  tags: Vec<String>,
  stay: Option<Stay>,
}

/// What a client sends next.
struct Draw(u64);

impl Draw {
  fn below(&mut self, n: u64) -> u64 {
    let next = self.0.wrapping_mul(0x5851_F42D_4C95_7F2D);
    self.0 = next.wrapping_add(0x1405_7B7E_F767_814F);
    (self.0 >> 33) % n
  }

  fn sent<T>(&mut self, v: T) -> Presence<T> {
    match self.below(8) {
      0 => Presence::Absent,
      1 => Presence::Null,
      _ => Presence::Value(v),
    }
  }

  fn text(&mut self) -> &'static str {
    let all = [
      "",
      "a",
      "Ab",
      "zZ@",
      "\u{10FFFF}",
      "A\u{7F}\u{10FFFF}",
      "one that takes memory to be kept",
    ];
    all[self.below(all.len() as u64) as usize]
  }

  fn texts(&mut self) -> Vec<&'static str> {
    (0..self.below(4)).map(|_| self.text()).collect()
  }

  fn numbers(&mut self) -> Vec<i64> {
    (0..self.below(4)).map(|n| n as i64).collect()
  }

  fn word(&mut self) -> Presence<&'static str> {
    let text = self.text();
    self.sent(text)
  }

  fn words(&mut self) -> Presence<Vec<&'static str>> {
    let texts = self.texts();
    self.sent(texts)
  }

  fn number(&mut self) -> Presence<i64> {
    let n = self.below(9) as i64;
    self.sent(n)
  }

  fn answer(&mut self) -> Presence<bool> {
    let yes = self.below(2) == 0;
    self.sent(yes)
  }

  fn stay(&mut self) -> Presence<Stay> {
    let (start, end) = (self.below(9) as i64, 9);
    self.sent(Stay { start, end })
  }

  /// Its ends are now and then changed over, or not there.
  fn span(&mut self) -> Presence<Span<i64>> {
    let (start, end) = (self.number(), self.number());
    self.sent(Span::default().with_start(start).with_end(end))
  }

  /// A word, wherever it belongs.
  fn ask(&mut self) -> Option<Ask> {
    let all = [
      Ask::Or,
      Ask::Not,
      Ask::Eq,
      Ask::Contains,
      Ask::HasAll,
      Ask::Any,
      Ask::Is,
      Ask::Count,
      Ask::IsNull,
    ];
    all.get(self.below(12) as usize).copied()
  }
}

/// Some of these, one after another, each as often as it is drawn.
macro_rules! some {
  ($d:ident, $most:literal; $($one:expr;)+) => {
    for _ in 0..$d.below($most) {
      let mut turn = $d.below([$(stringify!($one)),+].len() as u64);
      $(
        if turn == 0 {
          $one;
          continue;
        }
        turn -= 1;
      )+
      unreachable!("{turn}")
    }
  };
}

/// More of a list, and now and then how many are said to come.
macro_rules! list {
  ($open:expr, $d:ident, $of:expr) => {{
    let (of, hint) = ($of, $d.below(1 << 30) as usize);
    let mut list = $open;
    if hint.is_multiple_of(3) {
      list.reserve(hint)
    }
    of.iter().for_each(|v| list.push(v))
  }};
}

fn group<E, A: Allocator + Clone>(
  mut of: Group<'_, E, A>,
  d: &mut Draw,
  one: impl Fn(&mut Reader<'_, E, A>, &mut Draw),
) {
  for _ in 0..d.below(4) {
    of.entry(|r| one(r, d));
  }
}

fn issue<A: Allocator + Clone>(r: &mut Reader<'_, Issue, A>, d: &mut Draw, deep: u32) {
  let Some(deep) = deep.checked_sub(1) else {
    return;
  };
  some! { d, 6;
    _ = r.at(Issue::NO, |r| number(r, d));
    _ = r.at(Issue::TITLE, |r| title(r, d));
    _ = r.at(Issue::TAGS, |r| tags(r, d));
    _ = r.at(Issue::STAY, |r| stay(r, d, deep));
    _ = r.at(Issue::PROJECT, |r| to_project(r, d, deep));
    group(r.open_or(), d, |r, d| issue(r, d, deep));
    group(r.open_and(), d, |r, d| issue(r, d, deep));
    _ = r.open_not(|r| issue(r, d, deep));
    r.filter(|alloc| Issue::TITLE.within(alloc).is_null());
    rare(r, d);
  }
}

/// What is wrong wherever it stands, and rare enough that the others are seen.
fn rare<At, A: Allocator + Clone>(r: &mut Reader<'_, At, A>, d: &mut Draw) {
  match d.below(6) {
    0 => r.null(d.ask()),
    1 => r.unknown(),
    _ => {}
  }
}

fn number<R, N, A: Allocator + Clone>(r: &mut Reader<'_, Path<R, i64, N>, A>, d: &mut Draw) {
  some! { d, 4;
    r.eq(&d.number());
    r.ne(&d.number());
    r.is_in(&Presence::Value(d.numbers()));
    r.lt(&d.number());
    r.le(&d.number());
    r.gt(&d.number());
    r.ge(&d.number());
    list!(r.open_in(), d, d.numbers());
    list!(r.open_not_in(), d, d.numbers());
    rare(r, d);
  }
}

fn title<R, N, A>(r: &mut Reader<'_, Path<R, String, N>, A>, d: &mut Draw)
where
  N: CanBeNull,
  A: Allocator + Clone,
{
  some! { d, 3;
    r.is_null(&d.answer());
    r.differs_from(&d.word());
  }
  text(r, d)
}

fn text<R, N, A: Allocator + Clone>(r: &mut Reader<'_, Path<R, String, N>, A>, d: &mut Draw) {
  some! { d, 6;
    r.eq(&d.word());
    r.ne(&d.word());
    r.is_in(&d.words());
    r.not_in(&d.words());
    r.lt(&d.word());
    r.ge(&d.word());
    r.starts_with(&d.word());
    r.starts_with(&d.word());
    r.ends_with(&d.word());
    r.contains(&d.word());
    r.ascii_ci(&d.answer());
    r.ascii_ci(&d.answer());
    list!(r.open_in(), d, d.texts());
    list!(r.open_not_in(), d, d.texts());
    rare(r, d);
  }
}

fn tags<A: Allocator + Clone>(
  r: &mut Reader<'_, Path<Issue, List<String>, Never>, A>,
  d: &mut Draw,
) {
  some! { d, 5;
    r.has(&d.word());
    r.has_all(&d.words());
    r.has_any(&d.words());
    r.within_set(&d.words());
    list!(r.open_has_all(), d, d.texts());
    list!(r.open_has_any(), d, d.texts());
    list!(r.open_within_set(), d, d.texts());
    _ = r.open_any(|r| text(r, d));
    _ = r.open_all(|r| text(r, d));
    _ = r.open_none(|r| text(r, d));
    r.is_empty(&d.answer());
    _ = r.open_count(|r| count(r, d));
    rare(r, d);
  }
}

fn count<A: Allocator + Clone>(r: &mut Reader<'_, Path<Item<i32>, i32, Never>, A>, d: &mut Draw) {
  some! { d, 4;
    r.eq(&d.sent(1));
    r.lt(&d.sent(2));
    list!(r.open_in(), d, [0, 2]);
    rare(r, d);
  }
}

fn stay<A: Allocator + Clone>(
  r: &mut Reader<'_, Path<Issue, Whole<Stay>, Maybe>, A>,
  d: &mut Draw,
  deep: u32,
) {
  some! { d, 4;
    r.ne(&d.stay());
    r.is_null(&d.answer());
    r.differs_from(&d.stay());
    r.overlaps(&d.span());
    r.encloses(&d.span());
    r.enclosed_by(&d.span());
    list!(r.open_in(), d, [Stay { start: 1, end: 2 }]);
    _ = r.open_members(|r| of_stay(r, d, deep));
    rare(r, d);
  }
}

fn of_stay<A: Allocator + Clone>(r: &mut Reader<'_, Stay, A>, d: &mut Draw, deep: u32) {
  let Some(deep) = deep.checked_sub(1) else {
    return;
  };
  some! { d, 4;
    _ = r.at(Stay::START, |r| number(r, d));
    r.eq(&d.stay());
    r.overlaps(&d.span());
    list!(r.open_not_in(), d, [Stay { start: 1, end: 2 }]);
    group(r.open_or(), d, |r, d| of_stay(r, d, deep));
    _ = r.open_not(|r| of_stay(r, d, deep));
    rare(r, d);
  }
}

fn to_project<A: Allocator + Clone>(
  r: &mut Reader<'_, Link<Issue, Project, One>, A>,
  d: &mut Draw,
  deep: u32,
) {
  some! { d, 3;
    r.is_found(&d.answer());
    _ = r.open_is(|r| project(r, d, deep));
    rare(r, d);
  }
}

fn project<A: Allocator + Clone>(r: &mut Reader<'_, Project, A>, d: &mut Draw, deep: u32) {
  let Some(deep) = deep.checked_sub(1) else {
    return;
  };
  some! { d, 4;
    _ = r.at(Project::NAME, |r| text(r, d));
    _ = r.at(Project::ISSUES, |r| issues(r, d, deep));
    group(r.open_or(), d, |r, d| project(r, d, deep));
    rare(r, d);
  }
}

fn issues<A: Allocator + Clone>(
  r: &mut Reader<'_, Link<Project, Issue, Many>, A>,
  d: &mut Draw,
  deep: u32,
) {
  some! { d, 3;
    _ = r.open_any(|r| issue(r, d, deep));
    _ = r.open_all(|r| issue(r, d, deep));
    _ = r.open_none(|r| issue(r, d, deep));
    r.is_empty(&d.answer());
    _ = r.open_count(|r| count(r, d));
    rare(r, d);
  }
}

/// Limits of which some are small.
fn limits(d: &mut Draw) -> Limits {
  let small = [
    (Limit::Nodes, 40),
    (Limit::Depth, 6),
    (Limit::Scopes, 4),
    (Limit::Items, 6),
    (Limit::Operands, 30),
    (Limit::OperandBytes, 20),
    (Limit::Bytes, 200),
  ];
  small
    .into_iter()
    .fold(Limits::untrusted(), |limits, (which, most)| {
      match d.below(4) {
        0 => limits.with(which, d.below(most) as u32),
        _ => limits,
      }
    })
}

/// Why the message of that seed is refused, if it is, where its filter is made in that memory.
fn told<A: Allocator + Clone>(seed: u64, alloc: A) -> Option<Rejection> {
  let d = &mut Draw(seed);
  let settings = Settings::new().with_limits(limits(d));
  let gate = Gate::untrusted(&settings);
  let (request, ()) = gate.read_with(alloc, |r| issue(r, d, 8));
  assert!(!format!("{request:?}").is_empty());
  gate.check(request).err()
}

#[test]
fn pieces_in_any_order_and_in_any_memory() {
  let (mut passed, mut limited, mut wrong, mut ended) = (0, 0, 0, 0);
  for seed in 0..1500 {
    let whole = told(seed, Global);
    match whole {
      None => passed += 1,
      Some(Rejection::Limit(_)) => limited += 1,
      Some(_) => wrong += 1,
    }
    let n = (seed % 23) as usize;
    for memory in [
      Metered::granting(n),
      Metered::without(n),
      Metered::up_to(16 + 8 * n),
    ] {
      let now = told(seed, &memory);
      let out = matches!(now, Some(Rejection::OutOfMemory));
      ended += usize::from(out);
      // a limit on a number is held without memory too, and one on bytes only while there is some;
      // several conditions side by side are a group as well, and that is seen where they are checked
      let fits = match whole {
        Some(Rejection::Limit(over)) => match over.which() {
          Limit::Scopes | Limit::Items | Limit::Operands => now == whole,
          Limit::OperandBytes | Limit::Bytes => out || matches!(now, Some(Rejection::Limit(_))),
          _ => out || now == whole,
        },
        _ => out || now == whole,
      };
      assert!(
        fits,
        "{seed}, {n}: {whole:?}, and where memory ends {now:?}"
      )
    }
  }
  let seen = [passed, limited, wrong, ended];
  assert!(seen.iter().all(|n| *n > 100), "{seen:?}")
}
