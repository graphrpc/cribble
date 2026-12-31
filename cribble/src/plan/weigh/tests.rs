use super::*;
use crate::{
  Entity, FieldRef, Gate, Policy, Reason, Request, Settings, Verdict, filter::Said,
  fixture::entities::*, plan::world::*,
};
use std::{format, string::String, vec, vec::Vec};

struct Anything;

impl Policy for Anything {
  fn check(&self, _: &FieldRef<'_>, _: Use) -> Verdict {
    Verdict::Allow
  }
}

/// How deep the groups stand inside each other, those of what is cut away too.
fn deep(f: &[Said], at: usize) -> u32 {
  let (mut most, mut end) = (0, at);
  while end > at - f[at].len() as usize {
    most = most.max(deep(f, end - 1));
    end = end - 1 - f[end - 1].len() as usize
  }
  most + u32::from(matches!(f[at], Said::All(_) | Said::Any(_)))
}

/// How deep the scopes stand inside each other in the plan, and what each node counts.
fn wide(plan: &Plan, at: usize, factor: u32) -> (u32, u64) {
  let nodes = plan.filter.nodes();
  let (mut open, mut sum, mut next) = (0, 0, at + 1);
  while next < at + 1 + nodes[at].len() as usize {
    let (n, work) = wide(plan, next, factor);
    (open, sum) = (open.max(n), sum + work);
    next += 1 + nodes[next].len() as usize
  }
  match &nodes[at] {
    Node::Each(_) => (open + 1, 1 + sum * u64::from(factor)),
    Node::Related(r) => {
      let link = &plan.links()[usize::from(r.link())];
      let one = link.raw().is_one() && (link.raw().is_back() || link.list().is_none());
      (open + 1, 1 + sum * if one { 1 } else { u64::from(factor) })
    }
    _ => (open, 1 + sum),
  }
}

fn costs<E: Entity>(_: &World, dice: &mut Dice, n: usize, seen: &mut [usize; 3]) {
  let of = Meta::of::<E>();
  for _ in 0..n / 2 {
    let case = Case::new(of, dice);
    let check = |limits: Limits| {
      let settings = Settings::new().with_limits(limits);
      let asked = Request::<E>::from(case.filter()).into_asked().unwrap();
      // some of them have a key without a longest value
      let gate = Gate::untrusted(&settings).with_untrusted(false);
      Plan::check(asked, &gate.with_policy(&Anything))
    };
    let factor = 1 + dice.roll(4) as u32;
    let caps = Limits::caps().with_factor(factor);
    let (plan, cost) = match check(caps) {
      Ok(both) => both,
      Err(Rejection::Limit(limit)) if limit.which() == Limit::Scopes => continue,
      Err(why) => panic!("{why:?} for {case:?}"),
    };
    let ((said, given), (open, work)) = (&case.said, wide(&plan, 0, factor));
    assert_eq!(cost.nodes(), said.len() as u32);
    assert_eq!(cost.tree_nodes(), plan.filter.nodes().len() as u32);
    assert_eq!(cost.depth(), deep(said, said.len() - 1));
    assert!(cost.scopes() >= open, "{case:?}");
    assert_eq!(u64::from(cost.work()), work, "{case:?}");
    assert_eq!(cost.operands(), given.len() as u32);
    assert_eq!(cost.bytes(), case.bytes as u32);
    assert_eq!((cost.key_bytes(), cost.rows()), (0, 50));
    // its own cost is enough, and one less of any is not
    let own = [
      (Limit::Nodes, cost.nodes()),
      (Limit::TreeNodes, cost.tree_nodes()),
      (Limit::Depth, cost.depth()),
      (Limit::Scopes, cost.scopes()),
      (Limit::Work, cost.work()),
      (Limit::Operands, cost.operands()),
      (Limit::Bytes, cost.bytes()),
    ];
    let just = own
      .iter()
      .fold(caps, |limits, (limit, n)| limits.with(*limit, *n));
    assert_eq!(check(just).unwrap().1, cost, "{case:?}");
    for (limit, n) in own.into_iter().filter(|(_, n)| *n > 0) {
      let why = check(just.with(limit, n - 1)).unwrap_err();
      let Rejection::Limit(why) = why else {
        panic!("{why:?}")
      };
      assert_eq!((why.which(), why.most()), (limit, n - 1), "{case:?}");
      seen[1] += 1
    }
    seen[0] += 1;
    seen[2] += usize::from(cost.scopes() > open)
  }
}

#[test]
fn a_query_passes_a_gate_whose_limits_are_its_cost() {
  let (mut dice, mut seen) = (Dice(0xC057), [0; 3]);
  let world = World::new(&mut dice, 0);
  for _ in 0..times() / 2 {
    every!(costs(&world, &mut dice, &mut seen))
  }
  std::println!("{seen:?}");
}

/// Answers everything but one name, and keeps what it was asked.
#[derive(Default)]
struct But {
  not: Option<FieldPath>,
  asked: core::cell::RefCell<Vec<(FieldPath, String)>>,
}

impl Profile for But {
  fn answers(&self, via: &[FieldPath], field: FieldPath, usage: Use) -> Answer {
    let one = (field, format!("{via:?} {field} {usage:?}"));
    self.asked.borrow_mut().push(one);
    if self.not == Some(field) {
      Answer::Refused(Reason::Unmapped)
    } else {
      Answer::Exact
    }
  }
}

/// What each node of a tree tests, told by hand.
fn told(
  plan: &Plan,
  at: usize,
  of: Option<&'static Meta>,
  via: &[FieldPath],
) -> Vec<(FieldPath, String)> {
  let nodes = plan.filter.nodes();
  let name = |at: Steps| match of {
    Some(of) if !at.is_empty() => (via, FieldPath::new(of, at)),
    _ => (&via[..via.len() - 1], via[via.len() - 1]),
  };
  let one = |(via, field): (&[FieldPath], FieldPath), usage: Use| {
    vec![(field, format!("{via:?} {field} {usage:?}"))]
  };
  let test = |op, negated, folded| Use::Test(TestUse::new(op, negated, folded));
  let inside = |field: FieldPath, of| {
    let via: Vec<_> = via.iter().copied().chain([field]).collect();
    told(plan, at + 1, of, &via)
  };
  match &nodes[at] {
    Node::Always | Node::Never => vec![],
    Node::And(_) | Node::Or(_) => {
      let (mut all, mut next) = (vec![], at + 1);
      while next < at + 1 + nodes[at].len() as usize {
        all.extend(told(plan, next, of, via));
        next += 1 + nodes[next].len() as usize
      }
      all
    }
    Node::Test(t) => match t.subject() {
      Subject::Member(at) => one(name(at), test(t.op(), t.is_negated(), t.is_folded())),
      _ => vec![],
    },
    Node::Keys(k) => {
      let members = plan.filter.members(k).iter();
      members
        .flat_map(|at| one(name(*at), test(Op::In, k.is_negated(), false)))
        .collect()
    }
    Node::Each(e) => {
      let (way, field) = name(e.at());
      let mut all = one(
        (way, field),
        Use::Inside(InsideUse::new(e.by(), e.is_negated())),
      );
      let of = crate::reach::member(of.unwrap(), e.at()).unwrap().inside();
      all.extend(inside(field, of));
      all
    }
    Node::Related(r) => {
      let link = &plan.links()[usize::from(r.link())];
      let usage = Use::Inside(InsideUse::new(r.by(), r.is_negated()));
      let mut all = one((via, link.path()), usage);
      all.extend(inside(link.path(), Some(link.far())));
      all
    }
  }
}

fn answers<E: Entity>(world: &World, dice: &mut Dice, n: usize, seen: &mut usize) {
  let of = Meta::of::<E>();
  for _ in 0..n {
    let case = Case::new(of, dice);
    let settings = Settings::new();
    let check = |by: &But| {
      let gate = Gate::trusted(&settings).with_profile(by);
      Plan::check(
        Request::<E>::from(case.filter()).into_asked().unwrap(),
        &gate,
      )
    };
    let all = But::default();
    let Ok((mut plan, _)) = check(&all) else {
      continue;
    };
    let mut want = told(&plan, 0, Some(of), &[]);
    // neither the guard nor what the server adds is asked for
    let by = MadeFrom::Context(world.viewer.clone());
    if of.is_guarded() {
      plan.guard(&world.viewer).unwrap()
    }
    let more = case.raw.clone().into_made().unwrap();
    plan.narrow(more, by.erased()).unwrap();
    let mut got = all.asked.into_inner();
    let refused = got
      .first()
      .map(|_| got[dice.roll(got.len() as u64) as usize].0);
    // by what the answer is sorted is another matter
    got.retain(|(_, one)| !one.ends_with(" Order"));
    for list in [&mut want, &mut got] {
      list.sort_by(|a, b| a.1.cmp(&b.1))
    }
    assert_eq!(want, got, "{case:?}\n{:#?}", plan.filter);
    if refused.is_some() {
      let but = But {
        not: refused,
        ..But::default()
      };
      let why = check(&but).map(drop);
      assert!(matches!(why, Err(Rejection::Unanswered(_))), "{why:?}");
      *seen += 1
    }
  }
}

#[test]
fn whatever_a_plan_tests_is_put_to_the_data_source() {
  let (mut dice, mut seen) = (Dice(0xDA7A), 0);
  let world = World::new(&mut dice, 0);
  for _ in 0..times() / 2 {
    every!(answers(&world, &mut dice, &mut seen))
  }
  std::println!("{seen:?}");
}

/// A key and a `unique` have an index. The profile says of the rest.
#[test]
fn a_test_or_a_relation_without_an_index_is_counted() {
  struct Indexed;
  impl Profile for Indexed {
    fn answers(&self, _: &[FieldPath], _: FieldPath, _: Use) -> Answer {
      Answer::Exact
    }

    fn is_indexed(&self, _: &[FieldPath], _: FieldPath) -> bool {
      true
    }
  }
  fn of<E: Entity>(filter: crate::Filter<E>) -> [u32; 2] {
    let settings = Settings::new();
    let gate = Gate::trusted(&settings);
    [gate, gate.with_profile(&Indexed)].map(|gate| {
      let asked = Request::from(filter.clone()).into_asked().unwrap();
      Plan::check(asked, &gate).unwrap().1.unindexed()
    })
  }
  // by a key, from either side; by a `unique`; by the first part of a key alone
  assert_eq!(of(Issue::PROJECT.is_found()), [0, 0]);
  assert_eq!(of(User::DESK.is_found()), [0, 0]);
  assert_eq!(of(Desk::TWIN.is_found()), [0, 0]);
  // by a member beside the key, and by an element
  assert_eq!(of(Issue::PARTS.any(crate::Filter::always())), [1, 0]);
  assert_eq!(of(Label::ALIKE.any(crate::Filter::always())), [1, 0]);
  assert_eq!(of(Issue::TIED_FROM.any(crate::Filter::always())), [1, 0]);
  // no index serves these, whatever the profile says
  let slow = [
    Issue::TITLE.contains("a"),
    Issue::TITLE.ends_with("a"),
    Issue::TITLE.ascii_ci().eq("a".into()),
  ];
  for filter in slow {
    assert_eq!(of(filter), [1, 1])
  }
  assert_eq!(of(Issue::TITLE.starts_with("a")), [0, 0]);
}
