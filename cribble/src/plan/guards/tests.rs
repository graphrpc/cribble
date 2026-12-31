use super::*;
use crate::{Cell, Entity, Filter, fixture::entities::*, plan::world::*};
use std::{format, vec, vec::Vec};

/// The entities whose rows a tree reads.
fn read(plan: &Plan, tree: &Tree) -> Vec<&'static Meta> {
  let far = tree.nodes.iter().filter_map(|node| match node {
    Node::Related(related) => Some(plan.links[usize::from(related.link())].far()),
    _ => None,
  });
  far.collect()
}

/// Each guarded entity that the scope or the filter reads has its entry, and no other has one. Those
/// and what a guard reads are named, each once, and nothing else.
fn agree(plan: &Plan) {
  let same = |all: &[&'static Meta], want: &[&'static Meta]| {
    let twice = |of| all.iter().filter(|one| *one == of).count() > 1;
    assert!(!all.iter().any(twice), "{plan:#?}");
    assert!(all.iter().all(|of| want.contains(of)), "{plan:#?}");
    assert!(want.iter().all(|of| all.contains(of)), "{plan:#?}");
    assert!(all.first() == want.first())
  };
  let mut want = vec![plan.meta];
  want.extend(read(plan, &plan.scope));
  want.extend(read(plan, &plan.filter));
  let guarded: Vec<_> = want.iter().copied().filter(|of| of.is_guarded()).collect();
  let entries: Vec<_> = plan.guards.entries.iter().map(|entry| entry.of).collect();
  same(&entries, &guarded);
  assert!(want.iter().all(|of| plan.guards.of(of).is_ok()));
  for entry in &plan.guards.entries {
    if let Ok(guard) = &entry.guard {
      want.extend(read(plan, guard))
    }
  }
  same(&plan.entities().collect::<Vec<_>>(), &want)
}

/// The condition that was asked, and what the server adds: before the guard is given, after it, and
/// on both sides of it.
fn law<E: Entity>(world: &World, dice: &mut Dice, n: usize, seen: &mut [usize; 3]) {
  let of = Meta::of::<E>();
  for _ in 0..n / 2 {
    let [asked, one, two] = core::array::from_fn(|_| Case::new(of, dice));
    let when = dice.roll(3);
    let plan = |guard: MadeFrom<&dyn Any>| {
      let (mut plan, mut by) = (trusted::<E>(asked.filter())?, MadeFrom::Unsaid);
      for step in 0..3 {
        if step == when && of.is_guarded() {
          let none = plan.guards.of(of).map(drop);
          let why = Rejection::NoGuard(NoGuardRejection::new(of));
          assert_eq!(none, Err(why));
          by = guard;
          plan.fill(by).unwrap()
        }
        let more = [&one, &two].get(step as usize).copied();
        if let Some(more) = more {
          let more = more.raw.clone().into_made().unwrap();
          match plan.narrow(more, by) {
            Ok(()) => {}
            Err(Rejection::Limit(_)) => return None,
            Err(why) => panic!("{why:?}"),
          }
        }
      }
      Some(plan)
    };
    let Some(by) = plan(MadeFrom::Context(&world.viewer)) else {
      continue;
    };
    let entries: Vec<_> = by.guards.entries.iter().map(|entry| entry.of).collect();
    agree(&by);
    for of in &entries {
      let guard = by.guards.of(of).unwrap();
      assert!(matches!(guard, Guard::By(tree) if !tree.nodes.is_empty()));
      let Guard::By(tree) = guard else { panic!() };
      for row in world.of(of) {
        let holds = world.holds(&by, tree, 0, Cell::Row(row), false);
        assert_eq!(holds, world.sees(of, row), "{}", of.name())
      }
    }
    for row in world.of(of) {
      let says = |case: &Case| case.says(world, of, row) == Some(true);
      let holds = |tree| world.holds(&by, tree, 0, Cell::Row(row), true);
      assert_eq!(holds(&by.filter), says(&asked), "{asked:?}");
      let added = says(&one) && says(&two);
      assert_eq!(holds(&by.scope), added, "{one:?} {two:?}\n{:#?}", by.scope);
      assert!(!by.is_never() || !(added && says(&asked)));
      seen[usize::from(added)] += 1
    }
    seen[2] += usize::from(by.is_never());
    // whoever waives one waives all
    let waived = plan(MadeFrom::Waived("a job")).unwrap();
    agree(&waived);
    let whys = entries
      .iter()
      .map(|of| format!("{:?}", waived.guards.of(of).unwrap()));
    assert!(whys.into_iter().all(|why| why == "Waived(\"a job\")"));
  }
}

#[test]
fn whatever_the_server_adds_narrows_and_has_its_guards() {
  let (mut dice, mut seen) = (Dice(0x6A4D), [0; 3]);
  for _ in 0..times() {
    let world = World::new(&mut dice, 4);
    every!(law(&world, &mut dice, &mut seen))
  }
  std::println!("{seen:?}");
}

fn made<E, A: Allocator + Clone>(filter: Filter<E, A>) -> Made<A> {
  filter.into_raw().into_made().unwrap()
}

/// Operands, the ends of a range, and the members of a key stand in lists of the whole tree.
#[test]
fn what_the_server_adds_keeps_its_own_places() {
  let mut dice = Dice(0x91);
  let (one, two): (Vec<Shift>, Vec<IssueKey>) = (dice.of(3), dice.of(3));
  let mut plan = trusted::<Word>(Filter::always()).unwrap();
  let first = Word::SHIFT
    .is_in(one.clone())
    .and(Word::TEXT.ne("a".into()));
  plan.narrow(made(first), MadeFrom::Unsaid).unwrap();
  let second = Word::ABOUT
    .not_in(two.clone())
    .and(Word::SHIFT.then(Shift::END).in_range(1..3));
  plan.narrow(made(second), MadeFrom::Unsaid).unwrap();
  let world = World::new(&mut dice, 1);
  let mut met = [0; 2];
  for row in dice.of::<Word>(2_000) {
    let want = one.contains(&row.shift)
      && row.text != "a"
      && !two.contains(&row.about)
      && (1..3).contains(&row.shift.end);
    let holds = world.holds(&plan, &plan.scope, 0, Cell::Row(&row), true);
    assert_eq!(holds, want, "{row:?}\n{:#?}", plan.scope);
    met[usize::from(want)] += 1
  }
  assert!(met.iter().all(|met| *met > 50), "{met:?}");
}

/// What reads a tree calls itself for a group in a group, and here is no limit for that.
#[test]
fn a_thousand_conditions_that_the_server_adds_stay_flat() {
  let mut plan = trusted::<Issue>(Issue::NO.eq(1)).unwrap();
  let viewer = Viewer { tenant: 1 };
  let by = MadeFrom::<&dyn Any>::Context(&viewer);
  plan.fill(by).unwrap();
  for n in 0..1_000 {
    let two = Issue::NO.ne(n).and(Issue::TITLE.ne("a".into()));
    let more = made(if n % 2 == 0 { two } else { Issue::NO.ne(n) });
    plan.narrow(more, by).unwrap()
  }
  let nodes = &plan.scope.nodes;
  let (mut next, mut inside) = (1, vec![]);
  while next < nodes.len() {
    inside.push(nodes[next].len());
    next += 1 + nodes[next].len() as usize
  }
  // the first of them is the root, with its two tests
  assert_eq!(
    (nodes[0].len() as usize, inside.len()),
    (nodes.len() - 1, 1_001)
  );
  assert!(inside.iter().all(|len| [0, 2].contains(len)));
  // and it has an end, for all of them together
  let (each, most) = (Limit::Nodes.cap() as usize, Limit::TreeNodes.cap() as usize);
  while plan.scope.nodes.len() < most {
    let nodes = each.min(most - plan.scope.nodes.len()) as i64;
    let more = Filter::all((1..nodes.max(2)).map(|n| Issue::NO.ne(n)));
    plan.narrow(made(more), by).unwrap()
  }
  assert_eq!(plan.scope.nodes.len(), most);
  let over = Rejection::over(Limit::TreeNodes);
  assert_eq!(plan.narrow(made(Issue::NO.ne(1)), by), Err(over));
}

#[test]
fn a_guard_that_is_not_made_is_never_left_out() {
  let of = Meta::of::<Memo>();
  let plan = || trusted::<Memo>(Filter::always()).unwrap();
  // a value of another type than the entity's context
  let other = Rejection::OtherContext(OtherContextRejection::new(of));
  assert_eq!(plan().guard(&7_i64), Err(other));
  // a guard that says more than anybody may
  let over = Rejection::over(crate::Limit::Items);
  let nobody = Viewer { tenant: i64::MIN };
  assert_eq!(plan().guard(&nobody), Err(over));
  // what only a guard reads has no guard of its own, and is named
  let mut by = plan();
  let viewer = Viewer { tenant: 1 };
  by.guard(&viewer).unwrap();
  let project = Meta::of::<Project>();
  let none = Rejection::NoGuard(NoGuardRejection::new(project));
  assert_eq!(by.guards.of(project).map(drop), Err(none));
  assert_eq!(by.entities().collect::<Vec<_>>(), [of, project]);
  // until the query itself reads it: then the guard is made from what the query keeps
  let more = made(Memo::PROJECT.is_found());
  by.narrow(more, MadeFrom::Context(&viewer)).unwrap();
  assert!(matches!(by.guards.of(project), Ok(Guard::By(_))));
}

/// Whoever goes through the entities meets none whose guard is missing, and none that is read no more.
#[test]
fn what_a_later_condition_discards_is_read_no_more() {
  let viewer = Viewer { tenant: 1 };
  let steps: [&dyn Fn() -> Filter<Memo>; 2] = [&|| Memo::PROJECT.is_found(), &Filter::never];
  for order in [
    [0, 1, 2],
    [1, 0, 2],
    [1, 2, 0],
    [0, 2, 1],
    [2, 0, 1],
    [2, 1, 0],
  ] {
    let mut plan = trusted::<Memo>(Memo::BESIDE.any(Memo::ID.eq(1))).unwrap();
    let mut by = MadeFrom::<&dyn Any>::Unsaid;
    for step in order {
      if step == 0 {
        by = MadeFrom::Context(&viewer);
        plan.fill(by).unwrap()
      } else {
        plan.narrow(made(steps[step - 1]()), by).unwrap()
      }
    }
    agree(&plan);
    assert_eq!(plan.guards.entries.len(), 1);
    // `Project` is what the guard of `Memo` reads
    assert_eq!(plan.entities().count(), 2)
  }
  // without a guard that reads it, it is gone
  let mut plan = trusted::<Issue>(Filter::always()).unwrap();
  let more = made(Issue::PROJECT.is_found());
  plan.narrow(more, MadeFrom::Unsaid).unwrap();
  assert_eq!(plan.entities().count(), 2);
  let none = made(Filter::<Issue>::never());
  plan.narrow(none, MadeFrom::Unsaid).unwrap();
  plan.guard(&viewer).unwrap();
  agree(&plan);
  assert_eq!(plan.entities().collect::<Vec<_>>(), [Meta::of::<Issue>()])
}

/// What a service takes "many" to stand for holds for all of a query, whenever it comes.
#[test]
fn the_factor_of_a_service_goes_with_the_query() {
  let limits = Limits::untrusted().with_factor(Limit::Work.cap());
  let settings = crate::Settings::new().with_limits(limits);
  let over = |why| assert_eq!(why, Err(Rejection::over(Limit::Work)));
  let viewer = Viewer { tenant: 1 };
  for gate in [
    crate::Gate::trusted(&settings),
    crate::Gate::untrusted(&settings),
  ] {
    let memo = || {
      let request = crate::Request::<Memo>::list().into_asked().unwrap();
      Plan::check(request, &gate).unwrap().0
    };
    let many = || made(Memo::BESIDE.any(Memo::ID.eq(1)));
    over(memo().narrow(many(), MadeFrom::Unsaid));
    let mut by = memo();
    by.guard(&viewer).unwrap();
    over(by.clone().narrow(many(), MadeFrom::Context(&viewer)));
    let mut copy = by.copy_in(&Global).unwrap();
    over(copy.narrow(many(), MadeFrom::Context(&viewer)));
    // and for a guard that goes over many rows
    over(memo().guard(&Viewer { tenant: i64::MAX }))
  }
  // which is not too much where nobody says a factor
  let mut plan = trusted::<Memo>(Filter::always()).unwrap();
  plan.guard(&Viewer { tenant: i64::MAX }).unwrap()
}

/// All of it, so that a part which a copy forgets is seen, and one that it should not have.
#[test]
fn a_copy_in_another_memory_is_the_same_query() {
  let world = World::new(&mut Dice(3), 5);
  let mut dice = Dice(0xC09);
  let (of, mut met) = (Meta::of::<Issue>(), 0);
  for _ in 0..200 {
    let [asked, added] = core::array::from_fn(|_| Case::new(of, &mut dice));
    let Some(mut plan) = trusted::<Issue>(asked.filter()) else {
      continue;
    };
    let by = MadeFrom::<&dyn Any>::Context(&world.viewer);
    plan.fill(by).unwrap();
    plan.narrow(made(added.filter::<Issue>()), by).unwrap();
    let copy = plan.copy_in(&&Global).unwrap();
    let back = &mut copy.copy_in(&Global).unwrap();
    assert_eq!(format!("{plan:?}"), format!("{back:?}"));
    for row in world.of(of) {
      let holds = |plan: &Plan| {
        let trees = [&plan.scope, &plan.filter].into_iter();
        let guard = plan.guards.entries.iter().find(|entry| entry.of == of);
        let guard = guard.and_then(|entry| entry.guard.as_ref().ok());
        trees
          .chain(guard)
          .map(|tree| world.holds(plan, tree, 0, Cell::Row(row), true))
          .collect::<Vec<_>>()
      };
      assert_eq!(holds(&plan), holds(back));
      met += usize::from(holds(back) == [true; 3])
    }
    let more = made(Issue::PARTS.any(Filter::always()));
    back.narrow(more, by).unwrap()
  }
  assert!(met > 100, "{met}");
}
