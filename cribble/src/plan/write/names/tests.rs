use super::*;
use crate::{
  Entity, FieldRef, Filter, Gate, Request, Settings, Verdict,
  fixture::entities::*,
  plan::{Plan, world::*},
};
use std::{format, string::String, vec, vec::Vec};

/// A name that somebody asks for: the type that has it, its name, whether it is restricted, how it
/// is used, and the way to it.
type Asked = (&'static str, &'static str, bool, Use, String);

/// Every name that a filter has in it, told by hand.
struct Names {
  all: Vec<Asked>,
  via: Vec<FieldPath>,
  /// The members on the way to what is asked, from the last row or element on, and whether each lies
  /// beneath something restricted.
  above: Vec<(&'static Meta, &'static MemberMeta, bool)>,
}

#[derive(Clone, Copy)]
struct At {
  of: Option<&'static Meta>,
  item: Option<(&'static Meta, &'static MemberMeta, bool)>,
  hidden: bool,
}

impl Names {
  fn give(&mut self, of: &'static Meta, name: &'static str, hidden: bool, usage: Use) {
    let via = format!("{:?}", self.via);
    self.all.push((of.name(), name, hidden, usage, via))
  }

  fn member(&mut self, of: &'static Meta, m: &'static MemberMeta, above: bool, usage: Use) -> bool {
    let hidden = above || of.restricts(m.policy());
    self.give(of, m.name(), hidden, usage);
    for from in m.derived() {
      let m = &of.members()[usize::from(*from)];
      let hidden = above || of.restricts(m.policy());
      self.give(of, m.name(), hidden, usage);
      let mut open: Vec<_> = m.inside().map(|of| (of, hidden)).into_iter().collect();
      let mut done = vec![];
      while let Some((of, hidden)) = open.pop() {
        if done.contains(&(of, hidden)) {
          continue;
        }
        done.push((of, hidden));
        for m in of.members() {
          let hidden = hidden || of.restricts(m.policy());
          self.give(of, m.name(), hidden, usage);
          open.extend(m.inside().map(|of| (of, hidden)))
        }
      }
    }
    hidden
  }

  /// Each step of a way, and what stands at its end. The references that it passes stay in the way
  /// to what comes after it.
  fn way(&mut self, here: At, way: Steps, usage: Use) -> At {
    self.above.clear();
    if way.is_empty() {
      let (of, m, above) = here.item.unwrap();
      let last = self.via.pop().unwrap();
      self.member(of, m, above, usage);
      self.via.push(last);
      return here;
    }
    let (mut start, mut since) = (here.of.unwrap(), Steps::NONE);
    // what stands before a reference is asked for a condition on its row
    let hops: Vec<_> = way.iter().collect();
    let last = hops.iter().rposition(|hop| matches!(hop, Hop::Relation(_)));
    let passes = Use::Inside(InsideUse::new(Quant::Is, false));
    let mut at = here;
    for (i, hop) in hops.iter().enumerate() {
      let usage = match last {
        Some(last) if i <= last && last + 1 < hops.len() => passes,
        Some(last) if i < last && self.is_before(&hops, i, last) => passes,
        _ => usage,
      };
      let of = at.of.unwrap();
      since = since.then(Steps::one(*hop));
      at = match hop {
        Hop::Member(n) => {
          let m = &of.members()[usize::from(*n)];
          let hidden = self.member(of, m, at.hidden, usage);
          self.above.push((of, m, at.hidden));
          At {
            of: m.inside(),
            item: Some((of, m, at.hidden)),
            hidden,
          }
        }
        Hop::Relation(n) => {
          let raw = &of.relations()[usize::from(*n)];
          self.give(of, raw.name(), at.hidden || raw.is_restricted(), usage);
          self.above.clear();
          if i + 1 < hops.len() {
            self.via.push(FieldPath::new(start, since));
            (start, since) = (raw.far(), Steps::NONE)
          }
          At {
            of: Some(raw.far()),
            item: None,
            hidden: false,
          }
        }
      }
    }
    at
  }

  /// Whether a reference stands between that step and the last relation.
  fn is_before(&self, hops: &[Hop], i: usize, last: usize) -> bool {
    hops[i..last]
      .iter()
      .any(|hop| matches!(hop, Hop::Relation(_)))
  }

  fn node(&mut self, f: &(Vec<Said>, Vec<Given>), at: usize, here: At, neg: bool) {
    let before = self.via.len();
    self.nodes(f, at, here, neg);
    self.via.truncate(before)
  }

  fn nodes(&mut self, f: &(Vec<Said>, Vec<Given>), at: usize, here: At, neg: bool) {
    let (mut children, mut end) = (vec![], at);
    while end > at - f.0[at].len() as usize {
      children.push(end - 1);
      end = end - 1 - f.0[end - 1].len() as usize
    }
    match f.0[at] {
      Said::All(_) | Said::Any(_) => children.iter().for_each(|n| self.node(f, *n, here, neg)),
      Said::Not(_) => self.node(f, children[0], here, !neg),
      Said::Test(t) => {
        let Subject::Member(way) = t.on() else {
          return;
        };
        let usage = Use::Test(TestUse::new(t.op(), neg != t.negated(), t.folded()));
        let there = self.way(here, way, usage);
        let given = &f.1[t.first() as usize..][..t.count() as usize];
        if let (Op::In, Some(of)) = (t.op(), there.of)
          && !given.is_empty()
        {
          let mut given = given.iter();
          while !given.as_slice().is_empty() {
            self.parts(of, there.hidden, &mut given, neg != t.negated())
          }
        }
      }
      Said::Wrong(_) => panic!("no hand writes it"),
      Said::Through(t) => {
        let sign = neg && t.by() != Quant::Is;
        let there = self.way(here, t.at(), Use::Inside(InsideUse::new(t.by(), sign)));
        let there = At {
          of: there.of.filter(|_| t.by() != Quant::Count),
          ..there
        };
        let neg = neg && t.by() == Quant::Is;
        let (mut start, mut since) = (here.of.unwrap(), Steps::NONE);
        for (i, hop) in t.at().iter().enumerate() {
          since = since.then(Steps::one(hop));
          if i + 1 < t.at().len() && matches!(hop, Hop::Relation(_)) {
            (start, since) = (inside(start, since).unwrap(), Steps::NONE)
          }
        }
        self.via.push(FieldPath::new(start, since));
        children.iter().for_each(|n| self.node(f, *n, there, neg))
      }
    }
  }

  /// The parts of one value. One that is null is asked for by a test for null, with all that it is in.
  fn parts(
    &mut self,
    of: &'static Meta,
    hidden: bool,
    given: &mut core::slice::Iter<'_, Given>,
    neg: bool,
  ) {
    for m in of.members().iter().filter(|m| m.derived().is_empty()) {
      let one = given.next().unwrap();
      let op = match one {
        Given::Null => Op::Null,
        _ => Op::In,
      };
      let usage = Use::Test(TestUse::new(op, neg, false));
      for (of, m, hidden) in self.above.clone() {
        self.member(of, m, hidden, usage);
      }
      let below = self.member(of, m, hidden, usage);
      if let Given::Inside = one {
        self.above.push((of, m, hidden));
        self.parts(m.inside().unwrap(), below, given, neg);
        self.above.pop();
      }
    }
  }
}

/// Lets everything pass but one name, and keeps what it was asked.
#[derive(Default)]
struct But {
  not: Option<(&'static str, &'static str)>,
  asked: core::cell::RefCell<Vec<Asked>>,
}

impl crate::Policy for But {
  fn check(&self, field: &FieldRef<'_>, usage: Use) -> Verdict {
    let via = format!("{:?}", field.via());
    self
      .asked
      .borrow_mut()
      .push((field.of(), field.name(), field.is_restricted(), usage, via));
    if self.not == Some((field.of(), field.name())) {
      Verdict::Refuse
    } else {
      Verdict::Allow
    }
  }
}

fn asks<E: Entity>(_: &World, dice: &mut Dice, n: usize, seen: &mut [usize; 4]) {
  let of = Meta::of::<E>();
  let settings = Settings::new().with_limits(Limits::caps());
  for _ in 0..n {
    let case = Case::new(of, dice);
    let mut names = Names {
      all: vec![],
      via: vec![],
      above: vec![],
    };
    let row = At {
      of: Some(of),
      item: None,
      hidden: false,
    };
    names.node(&case.said, case.said.0.len() - 1, row, false);
    let mut want = names.all;
    let check = |gate: &Gate<'_>| {
      let asked = Request::<E>::from(case.filter()).into_asked().unwrap();
      Plan::check(asked, gate).map(drop)
    };
    // some have a key without a longest value
    let gate = Gate::untrusted(&settings).with_untrusted(false);
    // everything that it names is asked, as it is named, and nothing else
    let all = But::default();
    match check(&gate.with_policy(&all)) {
      Ok(()) => {}
      Err(Rejection::Limit(limit)) if limit.which() == Limit::Scopes => continue,
      Err(why) => panic!("{why:?} for {case:?}"),
    }
    // the key of the entity goes into the page tokens, whatever the filter names
    let asked = all.asked.into_inner().into_iter();
    let (keys, mut got): (Vec<_>, Vec<_>) =
      asked.partition(|(_, _, _, usage, _)| matches!(usage, Use::Cursor(_)));
    assert!(!keys.is_empty());
    for list in [&mut want, &mut got] {
      list.sort_by_key(|one| format!("{one:?}"));
      list.dedup()
    }
    assert_eq!(want, got, "{case:?}");
    // one name that is refused refuses the filter
    if !want.is_empty() {
      let (one, name, ..) = &want[dice.roll(want.len() as u64) as usize];
      let but = But {
        not: Some((*one, *name)),
        ..But::default()
      };
      let why = check(&gate.with_policy(&but));
      let is_refused = matches!(why, Err(Rejection::Refused(_)));
      assert!(is_refused, "{why:?} without {one}.{name} for {case:?}");
      seen[0] += 1
    }
    // and so does one that is restricted, where nobody brings a policy
    let hidden = want.iter().chain(&keys).any(|(_, _, hidden, ..)| *hidden);
    match check(&gate) {
      Ok(()) => assert!(!hidden, "{case:?}"),
      Err(Rejection::Refused(_)) => assert!(hidden, "{case:?}"),
      why => panic!("{why:?}"),
    }
    seen[1 + usize::from(hidden)] += 1;
    seen[3] += want.len()
  }
}

#[test]
fn whatever_a_filter_names_is_asked() {
  let (mut dice, mut seen) = (Dice(0xA5C), [0; 4]);
  let world = World::new(&mut dice, 0);
  for _ in 0..times() / 2 {
    every!(asks(&world, &mut dice, &mut seen))
  }
  std::println!("{seen:?}");
}

/// So many composites are not all looked at, and one of them may be refused.
#[test]
fn a_member_that_follows_from_too_much_is_refused() {
  let mark = |of: &'static Meta, policy| {
    let caps = crate::Limits::caps();
    let names = super::Names::new(policy, &caps, std::alloc::Global);
    let usage = Use::Test(TestUse::new(Op::In, false, false));
    names.member(of, &of.members()[1], false, &[], usage)
  };
  let all: Option<&dyn Policy> = Some(&But {
    not: None,
    ..But::default()
  });
  let (most, more) = (
    Meta::of::<Around<SixtyThree<Shift>>>(),
    Meta::of::<Around<Around<SixtyThree<Shift>>>>(),
  );
  assert_eq!(
    [mark(most, all), mark(more, all), mark(more, None)],
    [true, false, true]
  );
}

/// They are the server's own words, whoever has checked the query.
#[test]
fn what_the_server_adds_to_a_query_is_asked_of_nobody() {
  let settings = Settings::new();
  let (all, tenant) = (But::default(), 1);
  let gate = Gate::untrusted(&settings).with_policy(&all);
  let asked = Issue::PARTS.none(Issue::NO.eq(1));
  let query = gate.check(asked).unwrap();
  let query = query.guard(&Viewer { tenant }).unwrap();
  assert!(!all.asked.take().is_empty());
  // each names something that is restricted
  let hidden = || Issue::PROJECT.then(Project::TENANT).is_null();
  let query = query.narrow(hidden()).unwrap();
  let parent = Desk {
    mark: 1,
    ..Desk::default()
  };
  let condition = query.relations().next().unwrap();
  query.replace(&condition, hidden()).unwrap();
  query
    .nested::<Issue>(&condition)
    .and_then(|nested| nested.narrow(hidden()))
    .unwrap();
  let users = Gate::untrusted(&settings).with_policy(&all);
  let users = users.check(Filter::<User>::always()).unwrap();
  all.asked.take();
  users.under(Desk::MARKED, &parent).unwrap();
  assert_eq!(all.asked.take(), [])
}
