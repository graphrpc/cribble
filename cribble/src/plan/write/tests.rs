use super::*;
use crate::{
  Cell, Entity, Filter, Gate, Request, Settings,
  filter::some::{lost, of_items, through},
  fixture::entities::*,
  plan::world::*,
};
use std::vec;

#[derive(Debug, Default)]
struct Seen {
  yes: usize,
  no: usize,
  unknown: usize,
  related: usize,
  keys: usize,
}

fn law<E: Entity>(world: &World, dice: &mut Dice, n: usize, seen: &mut Seen) {
  let of = Meta::of::<E>();
  for _ in 0..n {
    let case = Case::new(of, dice);
    let Some(mut plan) = trusted::<E>(case.filter()) else {
      continue;
    };
    if of.is_guarded() {
      plan.guard(&world.viewer).unwrap()
    }
    let ranges = plan.filter.nodes.iter().map(|node| match node {
      Node::Test(test) => (0, test.operands.len()),
      Node::Keys(keys) => (keys.members.len(), keys.operands.len()),
      _ => (0, 0),
    });
    let used = ranges.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    let kept = (plan.filter.members.len(), plan.filter.operands.len());
    assert_eq!(used, kept, "{case:?}");
    let has = |f: fn(&Node) -> bool| usize::from(plan.filter.nodes.iter().any(f));
    seen.related += has(|node| matches!(node, Node::Related(_)));
    seen.keys += has(|node| matches!(node, Node::Keys(_)));
    for row in world.of(of) {
      let want = case.says(world, of, row);
      let got = world.holds(&plan, &plan.filter, 0, Cell::Row(row), true);
      assert_eq!(got, want == Some(true), "{case:?}\n{:#?}", plan.filter);
      *match want {
        Some(true) => &mut seen.yes,
        Some(false) => &mut seen.no,
        None => &mut seen.unknown,
      } += 1
    }
  }
}

/// A row is in the answer where the condition holds, and neither where it fails nor where it says
/// nothing.
#[test]
fn a_plan_says_what_its_filter_says() {
  let (mut dice, mut seen) = (Dice(0x5EED), Seen::default());
  for _ in 0..times() {
    let world = World::new(&mut dice, 5);
    every!(law(&world, &mut dice, &mut seen));
  }
  std::println!("{seen:?}");
}

/// No operator of a path makes these. What reads a plan would answer them wrongly, or not at all.
#[test]
fn a_condition_of_another_shape_is_refused() {
  let why = |at, by, inside: Option<Filter<Issue>>| {
    let filter = through(at, by, inside.map(Filter::into_raw));
    let gate = Gate::trusted(&Settings::new());
    let asked = Request::<Issue>::from(Filter::from(filter))
      .into_asked()
      .unwrap();
    Plan::check(asked, &gate).map(drop)
  };
  let at = |steps| FieldPath::new(Meta::of::<Issue>(), steps);
  let unknown = |steps| Err(Rejection::Unknown(UnknownRejection::new(at(steps))));
  let some = || Some(Issue::NO.eq(1));
  let (one, many) = (Issue::PARENT.at(), Issue::PARTS.at());
  let (list, value) = (Issue::LABEL_IDS.at(), Issue::NO.at());
  assert_eq!(why(one, Quant::Is, some()), Ok(()));
  assert_eq!(why(one, Quant::Found, None), Ok(()));
  assert_eq!(why(one, Quant::Found, some()), unknown(one));
  for by in [Quant::Is, Quant::Any, Quant::All, Quant::Count] {
    assert_eq!(why(one, by, None), unknown(one));
  }
  // one row is meant, and many may stand there
  let not_one = Err(Rejection::NotOne(NotOneRejection::new(at(many))));
  assert_eq!(why(many, Quant::Is, some()), not_one);
  assert_eq!(why(many, Quant::Found, None), not_one);
  assert_eq!(why(list, Quant::Is, some()), unknown(list));
  assert_eq!(why(value, Quant::Any, some()), unknown(value));
  assert_eq!(why(Steps::NONE, Quant::Any, some()), unknown(Steps::NONE));
  // how many there are is no member, and a member is not how many
  let count = why(list, Quant::Count, some());
  assert!(matches!(count, Err(Rejection::Unknown(_))), "{count:?}");
}

/// A list is held to its limit by what it says of itself, so that has to be true.
#[test]
fn a_list_that_is_not_as_long_as_it_says_is_refused() {
  fn list<E: Entity>(at: Steps, items: u32, filter: impl Fn() -> Filter<E>) {
    let (of, caps) = (Meta::of::<E>(), Limits::caps());
    let write = |n| {
      let made = of_items(filter().into_raw(), n);
      Tree::write(of, made, &mut vec![], None, &caps).err()
    };
    assert_eq!(write(items), None);
    let unknown = Rejection::Unknown(UnknownRejection::new(FieldPath::new(of, at)));
    for n in (0..4).filter(|n| *n != items) {
      assert_eq!(write(n), Some(unknown), "{unknown}: {items} that say {n}")
    }
  }
  let (no, shift, of) = (Issue::NO, Issue::SHIFT, Word::OF);
  let (day, loose) = (Shift::default(), Loose { n: Shaky(1) });
  list(no.at(), 0, || no.not_in([]));
  list(no.at(), 2, || no.is_in([1, 2]));
  // a whole composite that may be null, and one that cannot
  list(shift.at(), 0, || shift.not_in([]));
  list(shift.at(), 2, || shift.is_in([day.clone(), day.clone()]));
  list(of.at(), 1, || of.ne(loose.clone()));
  list(of.at(), 2, || of.is_in([loose.clone(), loose.clone()]));
}

/// A filter, a guard and what the server adds all go this way.
#[test]
fn a_condition_without_a_node_is_not_every_row() {
  let (of, caps) = (Meta::of::<Issue>(), Limits::caps());
  let none = Some(Rejection::NoGuard(NoGuardRejection::new(of)));
  let said = Tree::write(of, lost(), &mut vec![], None, &caps);
  assert_eq!(said.err(), none);
  let mut plan = trusted::<Issue>(Filter::always()).unwrap();
  assert_eq!(plan.narrow(lost(), MadeFrom::Unsaid).err(), none);
  assert_eq!(plan.scope.nodes.len(), 1)
}
