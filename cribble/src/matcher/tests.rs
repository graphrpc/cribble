use super::*;
use crate::{
  Entity, Filter, Gate, Request, Settings,
  fixture::entities::*,
  plan::{MadeFrom, world::*},
};
use std::{format, string::String, vec};

/// Whether that part of a query, or a guard before what it reads, passes a relation.
fn passes(tree: &Tree) -> bool {
  tree.passed().next().is_some()
}

fn law<E: Entity>(world: &World, dice: &mut Dice, n: usize, seen: &mut Seen) {
  let of = Meta::of::<E>();
  let all = world.loaded(dice, |_, _| true);
  let shown = world.loaded(dice, |of, row| world.sees(of, row));
  for _ in 0..n {
    let [asked, added] = core::array::from_fn(|_| Case::new(of, dice));
    let Some(mut plan) = trusted::<E>(asked.filter()) else {
      continue;
    };
    let open = dice.roll(4) == 0;
    let by = match open {
      true => MadeFrom::Waived("a job"),
      false => MadeFrom::Context(world.viewer.clone()),
    };
    if of.is_guarded() {
      // nobody reads a row before the guard is given
      let none = Matcher::<E>::new(&plan, &all).map(drop);
      assert_eq!(none, Err(Rejection::NoGuard(NoGuardRejection::new(of))));
    }
    plan.fill(by.erased()).unwrap();
    let more = added.raw.clone().into_made().unwrap();
    let narrowed = dice.roll(2) == 0;
    if narrowed && plan.narrow(more, by.erased()).is_err() {
      continue;
    }
    let (mut trees, mut guards) = (vec![], vec![]);
    for part in plan.parts().unwrap() {
      match part {
        Part::Scope(tree) | Part::Filter(tree) => trees.push(tree),
        Part::Guard(its) => {
          if let Guard::By(tree) = its.guard() {
            guards.push(tree)
          }
        }
        _ => {}
      }
    }
    let related = trees.iter().any(|tree| passes(tree));
    let needs = related || guards.iter().any(|tree| passes(tree));
    match Matcher::<E>::new(&plan, &Loaded::new()) {
      Ok(_) => assert!(!needs, "{plan:#?}"),
      Err(Rejection::NeedsRows(_)) => assert!(needs, "{plan:#?}"),
      Err(why) => panic!("{why:?}"),
    }
    // a pair of two wholes that have no end
    let mut links = trees.iter().flat_map(|tree| tree.passed());
    let is_deep = links.any(|link| {
      let path = plan.links()[usize::from(link)].path();
      format!("{path}").ends_with("as_deep")
    });
    let by = match Matcher::<E>::new(&plan, &all) {
      Ok(by) => by,
      Err(why) => {
        assert!(
          is_deep && why == Rejection::over(crate::Limit::Steps),
          "{why:?} of {plan:#?}"
        );
        seen.deep += 1;
        continue;
      }
    };
    assert!(!is_deep, "{plan:#?}");
    // what may not be seen changes nothing, but for a guard that asks for it
    let hides = !open && !guards.iter().any(|tree| passes(tree));
    let without = hides.then(|| Matcher::<E>::new(&plan, &shown).unwrap());
    for row in world.of(of) {
      let want = (open || world.sees(of, row))
        && trees
          .iter()
          .all(|tree| world.holds(&plan, tree, 0, Cell::Row(row), true));
      assert_eq!(by.tells(row), want, "{plan:#?}");
      if let Some(by) = &without {
        assert_eq!(by.tells(row), want, "{plan:#?}")
      }
      if !open {
        // by what was said, before any plan was made of it
        let says = |case: &Case| case.says(world, of, row) == Some(true);
        let said = world.sees(of, row) && says(&asked) && (!narrowed || says(&added));
        assert_eq!(want, said, "{asked:?} and {added:?}")
      }
      seen.rows[usize::from(related)][usize::from(want)] += 1
    }
  }
}

#[derive(Debug, Default)]
struct Seen {
  /// Without a relation and with one, those that are not in the answer and those that are.
  rows: [[usize; 2]; 2],
  deep: usize,
}

/// It says of a row what the plan says of it, and its guard first, over the rows of other entities too:
/// each of them behind its own guard.
#[test]
fn a_matcher_says_what_its_plan_says() {
  let (mut dice, mut seen) = (Dice(0x3A7C), Seen::default());
  for _ in 0..times() {
    let world = World::new(&mut dice, 5);
    every!(law(&world, &mut dice, &mut seen))
  }
  let rows = seen.rows.as_flattened();
  assert!(
    rows.iter().all(|n| *n > 5_000) && seen.deep > 50,
    "{seen:?}"
  )
}

/// Of the rows that are named it finds each, and no other: by their own keys, and by the elements of
/// a collection.
#[test]
fn rows_that_are_named_are_found_by_their_keys() {
  let (mut dice, settings) = (Dice(0x91D), Settings::new());
  let mut met = [0; 2];
  for _ in 0..60 {
    let sources: Vec<Issue> = dice.of(4);
    let asked = |request: Request<Issue>| {
      let asked = request.into_asked().unwrap();
      let mut plan = Plan::check(asked, &Gate::trusted(&settings)).unwrap().0;
      plan.waive("a test").unwrap();
      plan
    };
    let keys: Vec<_> = sources.iter().map(|row| (row.project_id, row.no)).collect();
    let plans = [
      asked(Request::by_ids(&keys)),
      asked(Request::targets(Issue::TIED_FROM, &sources)),
    ];
    let [ids, tied] = plans
      .each_ref()
      .map(|p| Matcher::<Issue>::new(p, &Loaded::new()).unwrap());
    for row in dice.of::<Issue>(40) {
      let named = keys.contains(&(row.project_id, row.no));
      assert_eq!(ids.matches(&row), named);
      let ties = |to: &Issue| {
        row
          .ties
          .iter()
          .any(|tie| (tie.key.project_id, tie.key.no) == (to.project_id, to.no))
      };
      assert_eq!(tied.matches(&row), sources.iter().any(ties), "{row:?}");
      met[0] += usize::from(named);
      met[1] += usize::from(sources.iter().any(ties))
    }
  }
  assert!(met.iter().all(|met| *met > 20), "{met:?}");
}

/// The parts of a key may be no member at all: the element itself.
#[test]
fn rows_that_are_named_by_elements_alone_are_found() {
  let (mut dice, settings) = (Dice(0xE1E), Settings::new());
  let mut met = [0; 2];
  for _ in 0..60 {
    let labels: Vec<Label> = dice.of(2);
    let asked = Request::targets(Label::BADGES, &labels).into_asked();
    let plan = Plan::check(asked.unwrap(), &Gate::trusted(&settings));
    let plan = plan.unwrap().0;
    let by = Matcher::<Badge>::new(&plan, &Loaded::new()).unwrap();
    for row in dice.of::<Badge>(40) {
      let has = labels.iter().any(|label| row.label_ids.contains(&label.id));
      assert_eq!(by.matches(&row), has, "{row:?}");
      met[usize::from(has)] += 1
    }
  }
  assert!(met.iter().all(|met| *met > 200), "{met:?}");
}

/// A number may have no limb for its sign, and that bit is held against a mask like any other.
#[test]
fn a_sign_above_the_highest_limb_is_a_bit() {
  let of = |negative, limb| Wide {
    negative,
    limbs: [limb; 2],
  };
  // -2^128, 2^128 - 1 and -1
  let [low, high, ones] = [of(true, 0), of(false, u64::MAX), of(true, u64::MAX)];
  let meets = |bits: &Wide, filter: Filter<Badge>| {
    let plan = trusted::<Badge>(filter).unwrap();
    let row = Badge {
      bits: bits.clone(),
      ..Badge::default()
    };
    Matcher::<Badge>::new(&plan, &Loaded::new())
      .unwrap()
      .matches(&row)
  };
  let all = |mask: &Wide| {
    let tests = [
      Badge::BITS.has_all(mask.clone()),
      Badge::BITS.has_any(mask.clone()),
      Badge::BITS.has_none(mask.clone()),
    ];
    [&low, &high, &ones].map(|v| tests.clone().map(|test| meets(v, test)))
  };
  assert_eq!(
    all(&ones),
    [
      [false, true, false],
      [false, true, false],
      [true, true, false]
    ]
  );
  assert_eq!(
    all(&low),
    [
      [true, true, false],
      [false, false, true],
      [true, true, false]
    ]
  );
}

/// Even if it is whole.
#[test]
fn a_number_with_a_scale_meets_no_test_on_bits() {
  let (one, ten) = (Number::int(1), Number::int(10).over(1));
  assert_eq!(one, ten);
  assert!(limbs(one.into(), one.into()).is_some());
  assert!(limbs(ten.into(), one.into()).is_none() && limbs(one.into(), ten.into()).is_none())
}

/// Texts of two letters repeat themselves at every turn.
#[test]
fn a_needle_is_found_where_it_stands() {
  let mut dice = Dice(0x57D);
  let mut met = [0; 2];
  for n in 0..30_000 {
    let mut text = |most: u64| -> String {
      let len = dice.roll(most);
      (0..len)
        .map(|_| ['a', 'b', 'B', 'A'][dice.roll(4) as usize])
        .collect()
    };
    let (v, needle, folded) = (text(24), text(7), n % 2 == 0);
    let (v, needle) = match folded {
      true => (v, needle.to_ascii_lowercase()),
      false => (v, needle),
    };
    let mut before = vec![];
    repeats(&mut before, needle.as_bytes()).unwrap();
    let want = match folded {
      true => v.to_ascii_lowercase().contains(&needle),
      false => v.contains(&needle),
    };
    let found = needle.is_empty() || has(v.as_bytes(), needle.as_bytes(), &before, folded);
    assert_eq!(found, want, "{v} {needle}");
    met[usize::from(want)] += 1
  }
  assert!(met.iter().all(|met| *met > 5_000), "{met:?}");
  // each byte is read once: by windows this would take a billion steps
  let (v, needle) = ("a".repeat(1 << 20), "a".repeat(1_000) + "b");
  let mut before = vec![];
  repeats(&mut before, needle.as_bytes()).unwrap();
  assert!(!has(v.as_bytes(), needle.as_bytes(), &before, false));
}

/// A row by hand that has a text where its type has anything else, and no collection.
struct Wrong<E>(PhantomData<E>);

impl<E> Row for Wrong<E> {
  type Of = E;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Value(ValueRef::Text("1"))
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

fn meet_nothing<E: Entity>(request: impl Into<Request<E>>) {
  let asked = request.into().into_asked().unwrap();
  let gate = Gate::trusted(&Settings::new());
  let mut plan = Plan::check(asked, &gate).unwrap().0;
  if Meta::of::<E>().is_guarded() {
    plan.waive("a test").unwrap()
  }
  let by = Matcher::<E>::new(&plan, &Loaded::new()).unwrap();
  assert!(!by.matches(&Wrong(PhantomData)), "{plan:#?}")
}

/// Neither the condition nor its `not`: whoever says `not` would else be shown the row.
#[test]
fn a_value_of_another_kind_meets_nothing() {
  let all = [
    Issue::NO.eq(1),
    Issue::NO.is_in([1, 2]),
    Issue::NO.lt(5),
    Issue::NO.in_range(1..5),
    Issue::RIGHTS.has_all(Rights(1)),
    Issue::RIGHTS.has_any(Rights(1)),
    Issue::LABEL_IDS.has(1),
    Issue::LABEL_IDS.is_empty(),
    Issue::SHIFT.eq(Shift::default()),
  ];
  for filter in all {
    meet_nothing(filter.clone());
    meet_nothing(!filter)
  }
  // several members as one value
  let shift = Word::SHIFT.eq(Shift::default());
  meet_nothing(shift.clone());
  meet_nothing(!shift);
  meet_nothing(Request::<Issue>::by_id(&(1, 1)));
}

#[test]
fn rows_of_a_relation_are_not_at_hand() {
  let needs = |filter| {
    let mut plan = trusted::<Issue>(filter).unwrap();
    plan.waive("a test").unwrap();
    let why = Matcher::<Issue>::new(&plan, &Loaded::new())
      .map(drop)
      .unwrap_err();
    format!("{why}")
  };
  let why = needs(Issue::PROJECT.then(Project::NAME).eq("a".into()));
  assert!(why.contains("Issue.project"), "{why}");
}

/// A row has no value there that the test could be held against, and to say `false` would answer
/// for its `not` too.
#[test]
fn a_test_on_a_key_of_an_order_is_refused() {
  let no = || Issue::NO.eq(1);
  for filter in [no(), !no(), Issue::TITLE.is_null(), !Issue::TITLE.is_null()] {
    let mut plan = on_a_key(trusted::<Issue>(filter).unwrap());
    plan.waive("a test").unwrap();
    let why = Matcher::<Issue>::new(&plan, &Loaded::new()).map(drop);
    let not_yet = NotYetRejection::new("a condition on a sort key");
    assert_eq!(why, Err(Rejection::NotYet(not_yet)))
  }
}

mod laws;
