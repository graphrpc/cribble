use super::*;
use crate::{
  Checked, Entity, Filter, Gate, Link, Many, Members, RelationCondition, Request, Settings,
  fixture::entities::*,
  path::Hop,
  plan::{MadeFrom, world::*},
};
use core::ptr;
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

/// A row of a world, for whoever asks for its type.
struct As<'a, E>(&'a dyn Row, PhantomData<E>);

impl<E> Row for As<'_, E> {
  type Of = E;

  fn cell(&self, member: u16) -> Cell<'_> {
    self.0.cell(member)
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    self.0.each(member, f)
  }
}

/// A query that got one condition more, and which rows that lets pass; none if it cannot be.
type More<E, G> = Option<(Checked<E, G>, Vec<bool>)>;

/// An entity, the relations that lead to it from a parent, and how its queries get their guard.
trait Roads: Entity {
  fn under<G>(query: Checked<Self, G>, world: &World, dice: &mut Dice) -> More<Self, G>
  where
    Self: Sized;

  fn ready(query: Checked<Self, Self::Guarding>, by: &Viewer) -> Checked<Self>
  where
    Self: Sized;
}

/// The rows under some parent, told by hand.
fn from<S: Members, E: Entity, G>(
  link: Link<S, E, Many>,
  query: Checked<E, G>,
  world: &World,
  dice: &mut Dice,
) -> More<E, G> {
  let (of, hops) = (Meta::of::<S>(), link.at().len());
  let all: Vec<_> = world.of(of).collect();
  let parent = *all.get(dice.roll(all.len().max(1) as u64) as usize)?;
  let (before, last) = (link.at().first(hops - 1), link.at().get(hops - 1));
  let Some(Hop::Relation(n)) = last else {
    panic!()
  };
  let holder = inside(of, before).unwrap();
  let there = world.there(holder, Cell::Row(parent).at(before), n);
  let is_there = |row: &dyn Row| there.iter().any(|one| ptr::addr_eq(*one, row));
  let named = world.of(Meta::of::<E>()).map(is_there).collect();
  match query.under(link, &As::<S>(parent, PhantomData)) {
    Ok(query) => Some((query, named)),
    Err(Rejection::Unstorable(_)) => None,
    Err(why) => panic!("{why:?}"),
  }
}

macro_rules! roads {
  ($($T:ident $ready:ident [$($link:expr),*];)*) => {
    $(impl Roads for $T {
      fn under<G>(query: Checked<Self, G>, world: &World, dice: &mut Dice) -> More<Self, G> {
        let all: &[fn(Checked<Self, G>, &World, &mut Dice) -> More<Self, G>] =
          &[$(|query, world, dice| from($link, query, world, dice)),*];
        let one = all.get(dice.roll(all.len().max(1) as u64) as usize)?;
        one(query, world, dice)
      }

      fn ready(query: Checked<Self, Self::Guarding>, by: &Viewer) -> Checked<Self> {
        roads!($ready query by)
      }
    })*

    /// Goes on with the query for the rows of a relation, whichever they are of.
    fn inward<E: Entity>(
      ways: &mut Ways<'_>,
      (query, condition): (&Checked<E>, &RelationCondition<'_>),
      (far, met): (&'static Meta, Vec<RowSaid>),
      trail: &[usize],
    ) {
      match far.name() {
        $(stringify!($T) => go::<$T>(ways, query.nested(condition).unwrap(), met, trail),)*
        name => panic!("{name}"),
      }
    }

    fn all_roads(ways: &mut Ways<'_>) {
      $(start::<$T>(ways);)*
    }
  };
  (guarded $query:ident $by:ident) => { $query.guard($by).unwrap() };
  (open $query:ident $by:ident) => {{ let _ = $by; $query }};
}

roads! {
  Project guarded [User::LEADS];
  Issue guarded [Project::ISSUES, Issue::PARTS, Issue::TIED, Issue::TIED_FROM];
  Desk guarded [Desk::OWNERS];
  User guarded [
    User::KEEPS, User::WORKED_BY, User::TOWNS, Desk::MARKED, Issue::NAMESAKES
  ];
  Label open [
    Issue::LABELS, Issue::NAMED, Issue::BATCH.to(Batch::LABELS), Badge::LABELS, Label::SAME,
    Label::ALIKE, Label::SPANS, Note::LABELS
  ];
  Note open [Note::ALIKE, Note::AS_LOW, Label::NOTES];
  Memo guarded [Memo::BESIDE];
  Word open [Word::SAME, Word::ALIKE];
  Badge open [Label::BADGES];
  Vault guarded [];
  Key guarded [Vault::KEYS];
}

/// What a row says to all that the server's own code asked, and to the filter.
type RowSaid = (bool, bool);

struct Ways<'a> {
  world: &'a World,
  loaded: &'a Loaded<'a>,
  dice: &'a mut Dice,
  /// How often each road followed each.
  pairs: [[usize; ROADS.len()]; ROADS.len()],
  met: [usize; 2],
}

const ROADS: [&str; 5] = ["narrow", "under", "replace", "nested", "copy"];

/// Whether the query says so of each row. `false`: a relation in it has no end, and nothing can be said.
fn is_as_said<E: Entity>(ways: &mut Ways<'_>, query: &Checked<E>, said: &[RowSaid]) -> bool {
  let (of, plan) = (Meta::of::<E>(), query.plan());
  for part in plan.parts().unwrap() {
    if let Part::Scope(tree) | Part::Filter(tree) = part {
      neat(tree)
    }
  }
  let by = match query.matcher_with(ways.loaded) {
    Ok(by) => by,
    Err(why) => {
      assert_eq!(why, Rejection::over(crate::Limit::Steps));
      return false;
    }
  };
  for (row, (added, asked)) in ways.world.of(of).zip(said) {
    let want = ways.world.sees(of, row) && *added && *asked;
    let row = As::<E>(row, PhantomData);
    assert_eq!(by.matches(&row), want, "{plan:#?}");
    ways.met[usize::from(want)] += 1
  }
  true
}

fn start<E: Roads>(ways: &mut Ways<'_>) {
  let (of, world, settings) = (Meta::of::<E>(), ways.world, Settings::new());
  let case = Case::new(of, ways.dice);
  let Ok(mut query) = Gate::trusted(&settings).check(case.filter::<E>()) else {
    return;
  };
  let asks = |case: &Case, row| case.says(world, of, row) == Some(true);
  let mut said: Vec<_> = world.of(of).map(|row| (true, asks(&case, row))).collect();
  // some of it is asked before the guard is given
  if ways.dice.roll(2) == 0 {
    let more = Case::new(of, ways.dice);
    let Ok(next) = query.narrow(more.filter()) else {
      return;
    };
    query = next;
    for (said, row) in said.iter_mut().zip(world.of(of)) {
      said.0 &= asks(&more, row)
    }
  }
  if ways.dice.roll(2) == 0 {
    let Some((next, named)) = E::under(query, world, ways.dice) else {
      return;
    };
    query = next;
    for (said, named) in said.iter_mut().zip(named) {
      said.0 &= named
    }
  }
  go(ways, E::ready(query, &world.viewer), said, &[])
}

/// Two or three roads from there, and after each the query that it came from says what it said.
fn go<E: Roads>(ways: &mut Ways<'_>, query: Checked<E>, said: Vec<RowSaid>, trail: &[usize]) {
  if !is_as_said(ways, &query, &said) || trail.len() == 3 {
    return;
  }
  let (of, world) = (Meta::of::<E>(), ways.world);
  let plan = query.plan();
  let filter = plan.parts().unwrap().find_map(|part| match part {
    Part::Filter(tree) => Some(tree),
    _ => None,
  });
  let filter = filter.unwrap();
  let all: Vec<_> = query.relations().zip(plan.relations()).collect();
  let some = all.get(ways.dice.roll(all.len().max(1) as u64) as usize);
  let road = match (ways.dice.roll(7) as usize, some) {
    (road @ 0..2, _) => road,
    (2 | 3, Some(_)) => 2,
    (4 | 5, Some(_)) => 3,
    _ => 4,
  };
  let mut trail = trail.to_vec();
  let passed = |ways: &mut Ways<'_>| {
    if let Some(before) = trail.last() {
      ways.pairs[*before][road] += 1
    }
  };
  match (road, some) {
    (0, _) => {
      let more = Case::new(of, ways.dice);
      if let Ok(next) = query.clone().narrow(more.filter()) {
        passed(ways);
        trail.push(road);
        let asks = |row| more.says(world, of, row) == Some(true);
        let both = said.iter().zip(world.of(of));
        let said = both.map(|(said, row)| (said.0 && asks(row), said.1));
        go(ways, next, said.collect(), &trail)
      }
    }
    (1, _) => {
      if let Some((next, named)) = E::under(query.clone(), world, ways.dice) {
        passed(ways);
        trail.push(road);
        let said = said.iter().zip(named);
        let said = said.map(|(said, named)| (said.0 && named, said.1));
        go(ways, next, said.collect(), &trail)
      }
    }
    (2, Some((condition, (at, related)))) => {
      let (new, sign) = (Case::new(of, ways.dice), related.is_negated());
      match query.replace(condition, new.filter()) {
        Ok(next) => {
          passed(ways);
          trail.push(road);
          let both = said.iter().zip(world.of(of));
          let said = both.map(|(said, row)| {
            let says = (new.says(world, of, row) == Some(true)) != sign;
            (said.0, world.holds_but((plan, filter), 0, (*at, says), row))
          });
          go(ways, next, said.collect(), &trail)
        }
        Err(Rejection::NullUnderNot(_)) => assert!(sign),
        Err(Rejection::Limit(_)) => {}
        Err(why) => panic!("{why:?}"),
      }
    }
    (3, Some((condition, (at, related)))) if related.by() != Quant::Count => {
      passed(ways);
      trail.push(road);
      let far = plan.links()[usize::from(related.link())].far();
      let asks = |row| world.holds(plan, filter, at + 1, Cell::Row(row), true);
      let met = world.of(far).map(|row| (true, asks(row))).collect();
      inward(ways, (&query, condition), (far, met), &trail)
    }
    (4, _) => {
      passed(ways);
      trail.push(road);
      go(ways, query.copy_in(Global).unwrap(), said.clone(), &trail)
    }
    _ => {}
  }
  assert!(is_as_said(ways, &query, &said))
}

/// By whatever roads a query came, and in whatever order, it says of a row what all of them say.
#[test]
fn a_query_says_what_all_of_its_roads_say() {
  let (mut dice, mut pairs, mut met) = (Dice(0x70AD5), [[0; 5]; 5], [0; 2]);
  for _ in 0..times() {
    let world = World::new(&mut dice, 5);
    let loaded = world.loaded(&mut dice, |_, _| true);
    let mut ways = Ways {
      world: &world,
      loaded: &loaded,
      dice: &mut dice,
      pairs,
      met,
    };
    for _ in 0..25 {
      all_roads(&mut ways)
    }
    (pairs, met) = (ways.pairs, ways.met)
  }
  let told = || ROADS.iter().zip(pairs).collect::<Vec<_>>();
  let all = pairs.as_flattened().iter();
  assert!(all.copied().all(|n| n > 50), "{:?}", told());
  assert!(met.iter().all(|n| *n > 5_000), "{met:?}")
}

mod laws;
