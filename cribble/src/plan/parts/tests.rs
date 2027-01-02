use super::*;
use crate::{
  Cell, Checked, Entity, Filter, Gate, Link, Many, Request, Row, Settings, Take,
  fixture::entities::*,
  pair,
  plan::world::{Case, World, neat, times, trusted},
  rejection::NotThisEntityRejection,
};
use std::{format, string::String, vec, vec::Vec};

/// A tree in a line: of each test what it does, of each relation its name.
fn told(plan: &Plan, tree: &Tree) -> String {
  fn node(plan: &Plan, tree: &Tree, at: usize) -> (String, usize) {
    let nodes = &tree.nodes;
    let (mut inside, mut next) = (vec![], at + 1);
    while next < at + 1 + nodes[at].len() as usize {
      let (one, end) = node(plan, tree, next);
      inside.push(one);
      next = end
    }
    let inside = <[String]>::join(&inside, ", ");
    let not = |negated| if negated { "not " } else { "" };
    let said = match &nodes[at] {
      Node::Always => "always".into(),
      Node::Never => "never".into(),
      Node::And(_) => format!("and({inside})"),
      Node::Or(_) => format!("or({inside})"),
      Node::Test(test) => {
        let n = tree.operands(test).len();
        format!("{}{:?} {n}", not(test.negated), test.op)
      }
      Node::Keys(keys) => format!("{}keys {}", not(keys.negated), tree.keys(keys).len()),
      Node::Each(each) => format!("{}{:?}({inside})", not(each.negated), each.by),
      Node::Related(related) => {
        let name = plan.links[usize::from(related.link)].raw().name();
        format!("{}{name} {:?}({inside})", not(related.negated), related.by)
      }
    };
    (said, next)
  }
  let (said, end) = node(plan, tree, 0);
  assert_eq!(end, tree.nodes.len());
  said
}

fn filter<E: Entity>(query: &Checked<E>) -> String {
  told(query.plan(), &query.plan().filter)
}

fn scope<E: Entity>(query: &Checked<E>) -> String {
  told(query.plan(), &query.plan().scope)
}

/// A query without guards, by the server's own code.
fn job(request: impl Into<Request<Issue>>) -> Checked<Issue> {
  let query = Gate::trusted(&Settings::new()).check(request).unwrap();
  query.without_guard("a test").unwrap()
}

/// The one condition on a relation.
macro_rules! only {
  ($query:expr) => {{
    let mut all = $query.relations();
    let one = all.next().unwrap();
    assert!(all.next().is_none());
    one
  }};
}

/// The same query with that in the place of its one relation.
fn with(query: &Checked<Issue>, more: Filter<Issue>) -> Result<Checked<Issue>, Rejection> {
  query.replace(&only!(query), more)
}

fn labels() -> Filter<Issue> {
  Issue::LABELS.any(Label::ID.eq(1))
}

#[test]
fn the_relations_of_a_filter_are_told_in_its_order() {
  let many = Filter::all([
    Issue::LABELS.any(Label::ALIKE.any(Label::ID.eq(1))),
    !Issue::PARTS.any(Issue::NO.eq(1)),
    Issue::PROJECT
      .then(Project::NAME)
      .eq("a".into())
      .or(Issue::TIED.count().gt(2)),
    // an element's own relation is one of the element
    Issue::TIES.any(Tie::ISSUE.is_found()),
    Issue::FILED.to(Place::KEEPER).is_found(),
  ]);
  let query = job(many.clone()).narrow(Issue::NAMED.is_empty()).unwrap();
  let all: Vec<_> = query
    .relations()
    .map(|one| format!("{} {:?} {}", one.name(), one.by(), one.path()))
    .collect();
  assert_eq!(
    all,
    [
      "labels Any Issue.labels",
      "parts Any Issue.parts",
      "project Is Issue.project",
      "tied Count Issue.tied",
      "keeper Found Issue.filed.keeper",
    ]
  );
  let shown = format!("{:?}", query.relations().next().unwrap());
  assert!(shown.contains("labels") && !shown.contains('1'), "{shown}");
  let none = job(Issue::NO.eq(1)).narrow(many).unwrap();
  assert_eq!(none.relations().count(), 0)
}

/// Whatever roads the query came by.
#[test]
fn a_nested_query_has_nothing_of_the_query_around_it() {
  let settings = Settings::new();
  let inside = Issue::NO.eq(7).or(Issue::TITLE.eq("a".into()));
  let request = Request::by_ids(&[(1, 1), (1, 2)])
    .filter(Issue::STATE.eq(State::Todo).and(Issue::PARTS.none(inside)))
    .order([Issue::NO.desc()])
    .take(Take::last(2));
  let query = Gate::trusted(&settings).check(request).unwrap();
  let query = query.guard(&Viewer { tenant: 1 }).unwrap();
  let query = query.narrow(Issue::NO.gt(3)).unwrap();
  let parent = Project {
    id: 1,
    ..Project::default()
  };
  let query = query.under(Project::ISSUES, &parent).unwrap();
  let nested = query.nested::<Issue>(&only!(query)).unwrap();
  let plan = nested.plan();
  assert_eq!(filter(&nested), "or(In 1, In 1)");
  assert_eq!(scope(&nested), "always");
  assert!(plan.keys.is_none() && plan.seek.is_none() && plan.with.is_empty());
  let keys = plan.order.keys.iter();
  let keys: Vec<_> = keys.map(|key| (key.member.at, key.descending)).collect();
  let key = [Issue::PROJECT_ID.at(), Issue::NO.at()];
  assert_eq!(keys, key.map(|at| (at, false)));
  assert!(!plan.take.is_last() && plan.take.size() == Some(10_000));
  // and what it costs is its own
  let cost = nested.cost();
  assert_eq!(
    (cost.rows(), cost.nodes(), cost.tree_nodes()),
    (10_000, 3, 3)
  );
  assert_eq!((cost.work(), cost.scopes(), cost.depth()), (3, 0, 1));
  assert_eq!((cost.operands(), cost.bytes()), (2, 2));
  assert_eq!((cost.key_bytes(), cost.sort_keys()), (0, 0));
  assert_eq!(plan.filter.operands.len(), 2);
  // it goes on behind its last row
  let next = nested.narrow(behind(1, 9)).unwrap();
  assert_eq!(scope(&next), "or(Range 1, and(In 1, Range 1))")
}

/// The issues whose key comes after that one.
fn behind(project: i64, no: i64) -> Filter<Issue> {
  let same = Issue::PROJECT_ID.eq(project).and(Issue::NO.gt(no));
  Issue::PROJECT_ID.gt(project).or(same)
}

/// Whatever the size of a page: here the key has two parts, and the second begins anew.
#[test]
fn pages_of_a_nested_query_give_each_row_once() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let issue = |project_id, no| Issue {
    project_id,
    no,
    ..Issue::default()
  };
  // a later project has the smaller numbers, and no row lies at its place
  let all = (0..4).flat_map(|n| (0..6).map(move |i| (4 - n, (i * 5) % 6 + 2 * n)));
  let rows: Vec<_> = all.map(|(project, no)| issue(project, no)).collect();
  let query = gate.check(Issue::PARTS.none(Issue::NO.ne(7))).unwrap();
  let query = query.without_guard("a test").unwrap();
  let condition = only!(query);
  let mut want: Vec<_> = rows.iter().map(|row| (row.project_id, row.no)).collect();
  want.retain(|(_, no)| *no != 7);
  want.sort_unstable();
  assert!(want.len() > 20);
  for size in 1..=want.len() + 1 {
    let (mut given, mut next) = (vec![], query.nested::<Issue>(&condition).unwrap());
    loop {
      let of = next.matcher().unwrap();
      let page = of.page(&gate, &rows).unwrap();
      let page = page.items().iter().take(size);
      let before = given.len();
      given.extend(page.map(|row| (row.project_id, row.no)));
      if given.len() == before {
        break;
      }
      assert!(given.len() <= want.len(), "it goes on");
      let (project, no) = given[given.len() - 1];
      let nested = query.nested::<Issue>(&condition).unwrap();
      next = nested.narrow(behind(project, no)).unwrap()
    }
    assert_eq!(given, want, "{size} in a page")
  }
}

#[test]
fn a_nested_query_asks_what_stands_inside() {
  let nested = |filter: Filter<Issue>| {
    let query = job(filter);
    let nested = query.nested::<Project>(&only!(query)).unwrap();
    told(nested.plan(), &nested.plan().filter)
  };
  assert_eq!(nested(Issue::PROJECT.is_found()), "always");
  // the sign of `is` stands inside, and that of a path
  assert_eq!(nested(!Issue::PROJECT.is(Project::ID.eq(1))), "not In 1");
  let name = Issue::PROJECT.then(Project::NAME);
  assert_eq!(nested(name.ne("a".into())), "not In 1");
  // and one that decides its group goes alone
  let issues = Project::ISSUES.any(Issue::LABELS.is_empty());
  assert_eq!(
    nested(Issue::PROJECT.is(issues.and(Project::ID.eq(1)))),
    "and(issues Any(not labels Any(always)), In 1)"
  );
  let query = job(Issue::PROJECT.is(Filter::never()));
  let nested = query.nested::<Project>(&only!(query)).unwrap();
  assert!(nested.is_never())
}

#[test]
fn a_part_is_held_to_its_query_and_its_entity() {
  let query = job(labels());
  let (copy, one) = (query.clone(), only!(query));
  let other = Err(Rejection::OtherQuery);
  assert_eq!(copy.nested::<Label>(&one).map(drop), other);
  assert_eq!(copy.replace(&one, Filter::always()).map(drop), other);
  let why = NotThisEntityRejection::new(Meta::of::<Label>(), Meta::of::<User>());
  assert_eq!(
    query.nested::<User>(&one).map(drop),
    Err(Rejection::NotThisEntity(why))
  );
  assert!(query.nested::<Label>(&one).is_ok());
  // what is inside a count is about a number
  let count = job(Issue::LABELS.count().eq(2));
  let why = count.nested::<Label>(&only!(count)).map(drop);
  assert!(matches!(why, Err(Rejection::NotYet(_))), "{why:?}");
  assert_eq!(filter(&with(&count, Issue::NO.eq(1)).unwrap()), "In 1")
}

/// A later condition takes its guard from what the first query was given.
#[test]
fn a_nested_query_keeps_what_its_guards_are_made_from() {
  let gate_settings = Settings::new();
  let gate = Gate::trusted(&gate_settings);
  let asked = || gate.check(Issue::PARTS.any(Issue::NO.eq(1))).unwrap();
  let project = Meta::of::<Project>();
  let more = || Issue::PROJECT.is_found();
  let query = asked().guard(&Viewer { tenant: 5 }).unwrap();
  let nested = query.nested::<Issue>(&only!(query)).unwrap();
  let nested = nested.narrow(more()).unwrap();
  let guard = nested.plan().guards.of(project);
  let Ok(Guard::By(tree)) = guard else {
    panic!("{guard:?}")
  };
  let Node::Test(test) = &tree.nodes[0] else {
    panic!("{tree:?}")
  };
  let five = ValueRef::Number(crate::Number::int(5));
  assert!(tree.operands(test).eq([five]));
  // and from the first it has those of its own rows, and of what it reads inside
  let asked_too = gate.check(Issue::PARTS.any(more())).unwrap();
  let query = asked_too.guard(&Viewer { tenant: 5 }).unwrap();
  let nested = query.nested::<Issue>(&only!(query)).unwrap();
  for of in [Meta::of::<Issue>(), project] {
    let guard = nested.plan().guards.of(of);
    assert!(matches!(guard, Ok(Guard::By(_))), "{guard:?}")
  }
  let query = asked().without_guard("a job").unwrap();
  let nested = query.nested::<Issue>(&only!(query)).unwrap();
  let nested = nested.narrow(more()).unwrap();
  let guard = nested.plan().guards.of(project);
  assert!(matches!(guard, Ok(Guard::Waived("a job"))))
}

#[test]
fn a_context_goes_to_the_entities_that_are_guarded_by_it() {
  let by = MadeFrom::Context(Viewer { tenant: 5 });
  assert!(matches!(by.handed::<Project>(), Ok(MadeFrom::Context(by)) if by.tenant == 5));
  assert!(matches!(by.handed::<Label>(), Ok(MadeFrom::Unsaid)));
  // never as if the guard came later: here it does not
  let why = OtherContextRejection::new(Meta::of::<Project>());
  let other = MadeFrom::Context(5_i64).handed::<Project>().map(drop);
  assert_eq!(other, Err(Rejection::OtherContext(why)));
  let why = NoGuardRejection::new(Meta::of::<Project>());
  let none = MadeFrom::<()>::Unsaid.handed::<Project>().map(drop);
  assert_eq!(none, Err(Rejection::NoGuard(why)));
  let waived = MadeFrom::<i64>::Waived("a job");
  assert!(matches!(
    waived.handed::<Project>(),
    Ok(MadeFrom::Waived("a job"))
  ));
  assert!(matches!(
    waived.handed::<Label>(),
    Ok(MadeFrom::Waived("a job"))
  ))
}

#[test]
fn a_replaced_condition_keeps_the_sign_of_the_old_one() {
  let no = || Issue::NO.eq(1);
  let put = |old: Filter<Issue>, new: Filter<Issue>| filter(&with(&job(old), new).unwrap());
  assert_eq!(put(labels(), no()), "In 1");
  assert_eq!(put(!labels(), no()), "not In 1");
  assert_eq!(put(!labels(), !no()), "In 1");
  let two = || no().and(Issue::STATE.eq(State::Done));
  assert_eq!(put(!labels(), two()), "or(not In 1, not In 1)");
  let all = [no(), !labels(), Issue::NO.gt(0)];
  assert_eq!(
    put(Filter::all(all), two()),
    "and(In 1, or(not In 1, not In 1), Range 1)"
  );
  // a new one may have relations of its own, and then they are told
  let query = with(&job(labels()), Issue::PARTS.any(no())).unwrap();
  assert_eq!(only!(query).name(), "parts");
  assert_eq!(query.entities().count(), 1)
}

/// No backend sees a constant inside a group, nor a group of one.
#[test]
fn what_a_replaced_condition_decides_folds_away() {
  let (no, done) = (|| Issue::NO.eq(1), || Issue::STATE.eq(State::Done));
  let none = || Issue::NO.is_in([]);
  let put = |old: Filter<Issue>, new: Filter<Issue>| filter(&with(&job(old), new).unwrap());
  assert_eq!(put(labels(), none()), "never");
  assert_eq!(put(!labels(), none()), "always");
  assert_eq!(put(labels().and(no()), none()), "never");
  assert_eq!(put(labels().or(no()), none()), "In 1");
  assert_eq!(put((!labels()).and(no()), none()), "In 1");
  assert_eq!(put((!labels()).or(no()), none()), "always");
  let three = Filter::any([done(), labels(), no()]);
  assert_eq!(put(three, none()), "or(In 1, In 1)");
  // what decides a group goes on as a constant in the next one
  let inner = || labels().and(no());
  assert_eq!(put(inner().or(done()), none()), "In 1");
  assert_eq!(
    put(Filter::any([inner(), done(), no()]), none()),
    "or(In 1, In 1)"
  );
  assert_eq!(
    put(inner().or(done()).and(Issue::NO.gt(0)), none()),
    "and(In 1, Range 1)"
  );
  // a group that is left alone is taken whole, with what is inside it
  let group = no().or(Issue::TAGS.has("a".into()));
  assert_eq!(put(group.and(!labels()), none()), "or(In 1, Any(In 1))");
  assert!(with(&job(labels()), none()).unwrap().is_never())
}

/// Where the sign of the old one stands before it, a row without an answer would be lost.
#[test]
fn a_replaced_condition_under_a_sign_is_never_null() {
  let refused = |old: Filter<Issue>, new: Filter<Issue>| match with(&job(old), new).map(drop) {
    Ok(()) => String::new(),
    Err(Rejection::NullUnderNot(why)) => format!("{}", why.field()),
    Err(why) => panic!("{why:?}"),
  };
  let text = || String::from("a");
  let cases = [
    // a member that can be null, or one beneath something that can be
    (Issue::TITLE.eq(text()), "Issue.title"),
    (Issue::TITLE.ne(text()), "Issue.title"),
    (!Issue::TITLE.is_in([text(), text()]), "Issue.title"),
    (Issue::SHIFT.eq(Shift::default()), "Issue.shift"),
    (Issue::SHIFT.then(Shift::START).eq(1), "Issue.shift.start"),
    (Issue::NO.eq(1).or(Issue::TITLE.eq(text())), "Issue.title"),
    // a path through a reference
    (
      Issue::PROJECT.then(Project::NAME).ne(text()),
      "Issue.project.name",
    ),
    // the row of a reference
    (Issue::PROJECT.is(Project::ID.eq(1)), "Issue.project"),
    (!Issue::PROJECT.is(Filter::always()), "Issue.project"),
    (
      Issue::FILED.to(Place::KEEPER).is(User::ID.eq(1)),
      "Issue.filed.keeper",
    ),
    // a collection that can be null
    (Issue::TAGS.has(text()), "Issue.tags"),
    (Issue::TAGS.is_empty(), "Issue.tags"),
    (Issue::TAGS.count().eq(0), "Issue.tags"),
    // one that never is, of a row that may not be there
    (
      Issue::PARENT.then(Issue::LABEL_IDS).has(1),
      "Issue.parent.label_ids",
    ),
    (
      Issue::PARENT.then(Issue::LABEL_IDS).is_empty(),
      "Issue.parent.label_ids",
    ),
    // which is asked of what was said: its operand decides the first two, and the group the third
    (Issue::TITLE.contains(""), "Issue.title"),
    (!Issue::TITLE.starts_with(""), "Issue.title"),
    (
      Issue::NO.is_in([]).and(Issue::TITLE.eq(text())),
      "Issue.title",
    ),
    // and nothing else is asked
    (Issue::TITLE.is_null(), ""),
    (Issue::TAGS.is_null(), ""),
    (Issue::SHIFT.is_present(), ""),
    (Issue::TITLE.is_in([]), ""),
    (Issue::NO.ne(1).and(Issue::LABEL_IDS.has(1)), ""),
    (Issue::PROJECT.then(Project::NAME).is_null(), ""),
    (Issue::PROJECT.is_found(), ""),
    (Issue::TIED.any(Issue::TITLE.eq(text())), ""),
    (Issue::TIED.none(Issue::PROJECT.is(Project::ID.eq(1))), ""),
    (Issue::TIED.count().gt(1), ""),
    (Issue::TIES.any(Tie::NOTE.eq(text())), ""),
    // after a scope the rule holds again
    (
      Issue::TIES
        .any(Tie::NOTE.eq(text()))
        .or(Issue::TITLE.eq(text())),
      "Issue.title",
    ),
  ];
  let (mut dice, mut met) = (Dice(0x4E1), [0; 2]);
  let world = World::new(&mut dice, 24);
  let by = MadeFrom::<&dyn Any>::Context(&world.viewer);
  for (new, why) in cases {
    assert_eq!(refused(!labels(), new.clone()), why, "{new:?}");
    assert_eq!(refused(Issue::NO.gt(0).and(!labels()), new.clone()), why);
    assert_eq!(refused(labels(), new.clone()), "", "{new:?}");
    if !why.is_empty() {
      continue;
    }
    // and what is taken holds for every row for which the new one does not
    let mut plan = trusted::<Issue>(!labels()).unwrap();
    plan.fill(by).unwrap();
    let made = new.clone().into_raw().into_made().unwrap();
    let plan = plan.replace(0, made, by).unwrap();
    let case = Case::of(new);
    for row in world.of(Meta::of::<Issue>()) {
      let says = case.says(&world, Meta::of::<Issue>(), row);
      let holds = world.holds(&plan, &plan.filter, 0, Cell::Row(row), true);
      assert_eq!(Some(!holds), says, "{case:?}");
      met[usize::from(holds)] += 1
    }
  }
  assert!(met.iter().all(|n| *n > 50), "{met:?}")
}

/// Its other parts stay, and what nobody reads any more goes with its guard.
#[test]
fn a_replacement_changes_the_filter_and_the_guards_alone() {
  let settings = Settings::new();
  let request = Request::by_ids(&[(1, 1), (1, 2)])
    .filter(Issue::NO.gt(0).and(Issue::PROJECT.is_found()))
    .order([Issue::NO.desc()])
    .take(Take::last(2));
  let query = Gate::trusted(&settings).check(request).unwrap();
  let query = query.guard(&Viewer { tenant: 1 }).unwrap();
  let query = query.narrow(Issue::PARTS.is_empty()).unwrap();
  let made = query.replace(&only!(query), Issue::NAMESAKES.any(User::ID.eq(1)));
  let made = made.unwrap();
  assert_eq!(filter(&made), "and(Range 1, namesakes Any(In 1))");
  let rest = |query: &Checked<Issue>| {
    let plan = query.plan();
    let keys = plan.keys.as_ref().map(|keys| keys.len());
    format!(
      "{:?} {:?} {keys:?} {:?} {:?} {:?} {:?}",
      plan.scope,
      plan.order,
      plan.seek,
      plan.take,
      plan.sealing,
      query.cost()
    )
  };
  assert_eq!(rest(&made), rest(&query));
  let guarded = |query: &Checked<Issue>| {
    let entries = query.plan().guards.entries.iter();
    entries.map(|entry| entry.of.name()).collect::<Vec<_>>()
  };
  assert_eq!(guarded(&query), ["Issue", "Project"]);
  assert_eq!(guarded(&made), ["Issue", "User"]);
  assert_eq!(filter(&query), "and(Range 1, project Found(always))")
}

/// No operand of the old one is left, and the ends of a range are its own.
#[test]
fn a_replacement_moves_the_operands_behind_it() {
  let old = Filter::all([
    Issue::NO.eq(1),
    Issue::LABELS.any(Label::ID.is_in([7, 8, 9])),
    Issue::NO.in_range(2..5),
    Issue::BATCH.then(Batch::LABEL_IDS).has(6),
  ]);
  let query = job(old);
  for (new, n) in [(Issue::NO.is_in([3, 4]), 6), (Issue::NO.not_in([]), 4)] {
    let query = with(&query, new).unwrap();
    let tree = &query.plan().filter;
    assert_eq!(tree.operands.len(), n);
    let range = tree.nodes.iter().find_map(|node| match node {
      Node::Test(test) if test.op == Op::Range => Some(tree.ends(test)),
      _ => None,
    });
    let end = |n| ValueRef::Number(crate::Number::int(n));
    let want = (Bound::Included(end(2)), Bound::Excluded(end(5)));
    assert_eq!(range, Some(want))
  }
}

/// The members of a set of keys lie beside the tree, as its operands do.
#[test]
fn a_part_of_a_filter_takes_the_members_of_its_keys_along() {
  let keys = |no: i64| {
    let key = |no| IssueKey { project_id: 1, no };
    Issue::TIES.any(Tie::KEY.is_in([key(no), key(no + 1)]))
  };
  /// Of each set of keys its members, and the values of its keys.
  fn sets(plan: &Plan) -> Vec<(Vec<Steps>, Vec<String>)> {
    let tree = &plan.filter;
    let sets = tree.nodes.iter().filter_map(|node| match node {
      Node::Keys(keys) => Some(keys),
      _ => None,
    });
    let told = |keys: &Keys| {
      let values = &tree.operands[keys.operands.start as usize..keys.operands.end as usize];
      let values = values.iter().map(|v| match v.get() {
        ValueRef::Number(n) => format!("{}", n.integer().unwrap()),
        v => panic!("{v:?}"),
      });
      (tree.members(keys).to_vec(), values.collect())
    };
    sets.map(told).collect()
  }
  let set = |no: i64| {
    let parts = [IssueKey::PROJECT_ID, IssueKey::NO];
    let members = parts.map(|part| Tie::KEY.then(part).at()).to_vec();
    let values = [1, no, 1, no + 1].map(|n| format!("{n}"));
    (members, values.to_vec())
  };
  // behind the one that goes, and inside it
  let old = Filter::all([keys(10), Issue::PARTS.any(keys(20)), keys(30)]);
  let query = job(old);
  assert_eq!(sets(query.plan()), [10, 20, 30].map(set));
  let nested = query.nested::<Issue>(&only!(query)).unwrap();
  assert_eq!(sets(nested.plan()), [20].map(set));
  let new = with(&query, Issue::NO.eq(1)).unwrap();
  assert_eq!(sets(new.plan()), [10, 30].map(set));
  let new = with(&query, keys(40)).unwrap();
  assert_eq!(sets(new.plan()), [10, 40, 30].map(set))
}

/// The groups around it count, or what reads a tree would call itself without end.
#[test]
fn a_chain_of_replacements_ends_at_its_depth() {
  let (mut query, mut n) = (job(labels()), 0);
  let why = loop {
    let more = Issue::NO.ne(n).and(Issue::NO.eq(n).or(labels()));
    match with(&query, more) {
      Ok(next) => query = next,
      Err(why) => break why,
    }
    n += 1;
    assert!(n <= 16, "it goes on")
  };
  assert_eq!((why, n), (Rejection::over(Limit::Depth), 16));
  // one that has no group still fits
  assert!(with(&query, Issue::NO.eq(1)).is_ok())
}

/// The whole filter is, and not the new condition by itself.
#[test]
fn a_replacement_is_held_to_the_work_and_the_size_of_all() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let ids = || Filter::any((0..9_000).map(|n| Label::ID.eq(n)));
  let query = gate.check(Label::ALIKE.any(Filter::always())).unwrap();
  let put = |query: &Checked<Label>, more| query.replace(&only!(query), more);
  let heavy = Label::ALIKE.any(Label::ALIKE.any(Label::ALIKE.any(ids())));
  let over = |which| Err(Rejection::over(which));
  assert_eq!(put(&query, heavy).map(drop), over(Limit::Work));
  assert!(put(&query, Label::ALIKE.any(Label::ALIKE.any(ids()))).is_ok());
  // two that are well by themselves
  let most = Limit::Operands.cap() as i64;
  let half = |from: i64| {
    let parts = (0..2).map(|i| Label::ID.is_in(from + i * most / 4..from + (i + 1) * most / 4));
    Filter::any(parts)
  };
  let query = gate.check(half(0).or(Label::ALIKE.any(Filter::always())));
  let query = query.unwrap();
  assert!(put(&query, half(most)).is_ok());
  let more = half(most).or(Label::ID.eq(-1));
  assert_eq!(put(&query, more).map(drop), over(Limit::Operands));
  // and so their bytes
  const MIB: usize = 1 << 20;
  let most = Limit::Bytes.cap() as usize / MIB;
  let texts = |from: u8, n: usize| {
    let text = |i| String::from(char::from(from + i as u8)).repeat(MIB);
    Label::NAME.is_in((0..n).map(text))
  };
  let half = texts(b'a', most / 2);
  let query = gate.check(half.or(Label::ALIKE.any(Filter::always())));
  let query = query.unwrap();
  assert!(put(&query, texts(b'A', most - most / 2)).is_ok());
  let more = texts(b'A', most - most / 2).or(Label::NAME.eq("a".into()));
  assert!(gate.check(more.clone()).is_ok());
  assert_eq!(put(&query, more).map(drop), over(Limit::Bytes))
}

/// Cups that stand in a tray, each at a place of some size.
mod trays {
  use crate::{fixture::entities::*, guard::*, path::*, *};
  use std::vec::Vec;

  members!(Cup: Ready {
    0 ID id: i64 => i64, Never;
    1 SIZE size: Option<i64> => i64, Maybe;
  } []);
  keyed!(Cup, i64, (ID: i64));
  members!(Slot: Anywhere {
    0 CUP_ID cup_id: i64 => i64, Never;
    1 SIZE size: Option<i64> => i64, Maybe;
  } []);
  impl Composite for Slot {
    type Ops = ops::Equal;
  }
  members!(Tray: Ready {
    0 ID id: i64 => i64, Never;
    1 SLOTS slots: Vec<Slot> => List<Whole<Slot>>, Never;
  } [Tray::CUPS]);
  keyed!(Tray, i64, (ID: i64));

  impl Tray {
    /// The key, and a member that can be null beside it.
    pub(crate) const CUPS: Link<Tray, Cup, Many> = Link::references(
      0,
      "cups",
      Tray::SLOTS,
      &[pair(Slot::CUP_ID, Cup::ID), pair(Slot::SIZE, Cup::SIZE)],
    );
  }
}

#[test]
fn rows_under_a_parent_are_those_that_its_relation_names() {
  fn under<S: crate::Members, E: Entity>(
    link: Link<S, E, Many>,
    parent: &impl Row<Of = S>,
  ) -> String {
    let mut plan = trusted::<E>(Filter::always()).unwrap();
    plan
      .under(
        Meta::of::<S>(),
        link.at(),
        parent,
        MadeFrom::Waived("a test"),
      )
      .unwrap();
    assert_eq!(told(&plan, &plan.filter), "always");
    told(&plan, &plan.scope)
  }
  let issue = |label_ids: &[Option<i64>], ties: &[(i64, i64)]| Issue {
    project_id: 1,
    no: 2,
    label_ids: label_ids.to_vec(),
    ties: ties
      .iter()
      .map(|(project_id, no)| Tie {
        key: IssueKey {
          project_id: *project_id,
          no: *no,
        },
        note: None,
      })
      .collect(),
    ..Issue::default()
  };
  let one = issue(&[], &[]);
  // no key is no row, and never every row
  assert_eq!(under(Issue::LABELS, &one), "never");
  assert_eq!(under(Issue::NAMESAKES, &one), "never");
  assert_eq!(under(Issue::LABELS, &issue(&[None, None], &[])), "never");
  // a key of one part, and of two
  assert_eq!(
    under(Issue::LABELS, &issue(&[Some(3), None, Some(3)], &[])),
    "In 1"
  );
  assert_eq!(under(Issue::PARTS, &one), "and(In 1, In 1)");
  assert_eq!(
    under(Issue::TIED, &issue(&[], &[(1, 1), (1, 1)])),
    "and(In 1, In 1)"
  );
  // several, which a list alone has
  assert_eq!(
    under(Issue::LABELS, &issue(&[Some(3), Some(5), Some(3)], &[])),
    "In 2"
  );
  assert_eq!(
    under(Issue::TIED, &issue(&[], &[(1, 1), (1, 2), (1, 1)])),
    "keys 2"
  );
  // one element meets all parts
  assert_eq!(under(Issue::TIED_FROM, &one), "Any(and(In 1, In 1))");
  assert_eq!(under(Label::BADGES, &Label::default()), "Any(In 1)");
  // a set of keys has no member that can be null
  let slot = |cup_id, size| trays::Slot { cup_id, size };
  let tray = trays::Tray {
    id: 1,
    slots: vec![slot(1, Some(1)), slot(2, None), slot(3, Some(3))],
  };
  assert_eq!(
    under(trays::Tray::CUPS, &tray),
    "or(and(In 1, In 1), and(In 1, In 1))"
  )
}

#[test]
fn rows_under_a_parent_are_asked_for_besides() {
  let parent = Project {
    id: 1,
    ..Project::default()
  };
  let query = job(Issue::NO.eq(1)).narrow(Issue::PROJECT.is_found());
  let query = query.unwrap().under(Project::ISSUES, &parent).unwrap();
  assert_eq!(filter(&query), "In 1");
  assert_eq!(scope(&query), "and(project Found(always), In 1)");
  // and nothing is left to be read where no row can be
  let none = query.under(Issue::TIED, &Issue::default()).unwrap();
  assert!(none.is_never() && none.entities().count() == 1);
  // a value without a stored form names none
  let note = Note {
    state: State::Other(7),
    ..Note::default()
  };
  let settings = Settings::new();
  let notes = || {
    Gate::trusted(&settings)
      .check(Filter::<Note>::always())
      .unwrap()
  };
  let why = notes().under(Note::ALIKE, &note).map(drop);
  assert!(matches!(why, Err(Rejection::Unstorable(_))), "{why:?}");
  // before the guard is given, and after it
  let gate = Gate::trusted(&settings);
  let asked = gate.check(Filter::<Issue>::always()).unwrap();
  let query = asked.under(Project::ISSUES, &parent).unwrap();
  let query = query.guard(&Viewer { tenant: 1 }).unwrap();
  assert_eq!(scope(&query), "In 1")
}

/// A path by hand can have the number of another relation: then the keys are those of other rows.
#[test]
fn rows_under_a_parent_are_those_of_the_entity_that_is_asked_for() {
  const NAMED: Link<Issue, Label, Many> =
    Link::join(6, "named", &[pair(Issue::TITLE, Label::NAME)]);
  let settings = Settings::new();
  let labels = || {
    Gate::trusted(&settings)
      .check(Filter::<Label>::always())
      .unwrap()
  };
  let parent = Issue {
    title: Some("a".into()),
    ..Issue::default()
  };
  let why = NotThisEntityRejection::new(Meta::of::<User>(), Meta::of::<Label>());
  assert_eq!(
    labels().under(NAMED, &parent).map(drop),
    Err(Rejection::NotThisEntity(why))
  );
  assert!(labels().under(Issue::NAMED, &parent).is_ok())
}

/// What a list names is held to the most that a query may hold.
#[test]
fn rows_under_a_parent_are_held_to_the_limits() {
  let settings = Settings::new();
  let most = i64::from(Limit::Items.cap());
  let labels = |n: i64| Issue {
    label_ids: (0..n).map(Some).collect(),
    ..Issue::default()
  };
  let under = |parent: &Issue| {
    let all = Gate::trusted(&settings).check(Filter::<Label>::always());
    all.unwrap().under(Issue::LABELS, parent).map(drop)
  };
  assert_eq!(under(&labels(most)), Ok(()));
  assert_eq!(under(&labels(most + 1)), Err(Rejection::over(Limit::Items)));
  let ties = |n: i64| Issue {
    ties: (0..n)
      .map(|no| Tie {
        key: IssueKey { project_id: 1, no },
        note: None,
      })
      .collect(),
    ..Issue::default()
  };
  let under = |parent: &Issue| job(Filter::always()).under(Issue::TIED, parent).map(drop);
  let most = i64::from(Limit::Operands.cap()) / 2;
  assert_eq!(under(&ties(most)), Ok(()));
  assert_eq!(
    under(&ties(most + 1)),
    Err(Rejection::over(Limit::Operands))
  )
}

/// A condition on the key of the rows, as an answer that was found elsewhere is given.
trait Named: Entity {
  fn named(rows: &[&dyn Row]) -> Filter<Self>
  where
    Self: Sized;
}

fn number(row: &dyn Row, member: u16) -> i64 {
  match row.cell(member) {
    Cell::Value(ValueRef::Number(n)) => n.integer().unwrap() as i64,
    _ => panic!(),
  }
}

macro_rules! named {
  ($($T:ident)*) => { $(impl Named for $T {
    fn named(rows: &[&dyn Row]) -> Filter<Self> {
      <$T as Entity>::KEY.0.is_in(rows.iter().map(|row| number(*row, 0)))
    }
  })* };
}

named!(Project Desk User Label Memo Badge Vault Key);

impl Named for Issue {
  fn named(rows: &[&dyn Row]) -> Filter<Self> {
    let one = |row: &&dyn Row| {
      let (project, no) = (number(*row, 0), number(*row, 1));
      Issue::PROJECT_ID.eq(project).and(Issue::NO.eq(no))
    };
    Filter::any(rows.iter().map(one))
  }
}

#[derive(Debug, Default)]
struct Seen {
  /// Without the sign, and with it.
  own: [usize; 2],
  other: [usize; 2],
  refused: usize,
  rows: [usize; 2],
}

fn law<E: Named>(world: &World, dice: &mut Dice, n: usize, seen: &mut Seen) {
  let of = Meta::of::<E>();
  let by = MadeFrom::<&dyn Any>::Context(&world.viewer);
  for _ in 0..n {
    let [asked, other] = core::array::from_fn(|_| Case::new(of, dice));
    let Some(mut plan) = trusted::<E>(asked.filter()) else {
      continue;
    };
    plan.fill(by).unwrap();
    let before = told(&plan, &plan.filter);
    let places: Vec<_> = plan.relations().map(|(at, _)| at).collect();
    for at in places {
      let Node::Related(related) = &plan.filter.nodes[at] else {
        panic!()
      };
      let sign = related.negated;
      let holds =
        |row: &dyn Row| world.holds(&plan, &plan.filter, at, Cell::Row(row), true) != sign;
      // its own answer changes nothing
      let all: Vec<_> = world.of(of).collect();
      let met: Vec<_> = all.iter().copied().filter(|row| holds(*row)).collect();
      let own = E::named(&met).into_raw().into_made().unwrap();
      match plan.replace(at, own, by) {
        Ok(new) => {
          neat(&new.filter);
          for row in &all {
            let holds = |plan| world.holds(plan, &plan.filter, 0, Cell::Row(*row), true);
            assert_eq!(holds(&new), holds(&plan), "{at} of {plan:#?}")
          }
          seen.own[usize::from(sign)] += 1
        }
        Err(Rejection::Limit(_)) => {}
        Err(why) => panic!("{why:?}"),
      }
      // and another one has its place and its sign
      let made = other.raw.clone().into_made().unwrap();
      match plan.replace(at, made, by) {
        Ok(new) => {
          neat(&new.filter);
          for row in &all {
            let says = other.says(world, of, *row);
            assert!(!sign || says.is_some(), "{other:?} is null under a sign");
            let says = (says == Some(true)) != sign;
            let want = world.holds_but((&plan, &plan.filter), 0, (at, says), *row);
            let holds = world.holds(&new, &new.filter, 0, Cell::Row(*row), true);
            assert_eq!(holds, want, "{other:?} at {at} of {plan:#?}");
            seen.rows[usize::from(want)] += 1
          }
          seen.other[usize::from(sign)] += 1
        }
        Err(Rejection::NullUnderNot(_)) => {
          assert!(sign);
          seen.refused += 1
        }
        Err(Rejection::Limit(_)) => {}
        Err(why) => panic!("{why:?}"),
      }
    }
    assert_eq!(told(&plan, &plan.filter), before)
  }
}

#[test]
fn a_condition_replaced_by_its_own_answer_changes_nothing() {
  let (mut dice, mut seen) = (Dice(0x12E9), Seen::default());
  for _ in 0..times() {
    let world = &World::new(&mut dice, 5);
    law::<Project>(world, &mut dice, 40, &mut seen);
    law::<Issue>(world, &mut dice, 80, &mut seen);
    law::<Desk>(world, &mut dice, 40, &mut seen);
    law::<User>(world, &mut dice, 60, &mut seen);
    law::<Label>(world, &mut dice, 40, &mut seen);
    law::<Memo>(world, &mut dice, 40, &mut seen);
    law::<Badge>(world, &mut dice, 20, &mut seen);
    law::<Vault>(world, &mut dice, 20, &mut seen);
    law::<Key>(world, &mut dice, 20, &mut seen)
  }
  let all = [seen.own, seen.other, seen.rows];
  let all = all.as_flattened().iter().chain([&seen.refused]);
  assert!(all.copied().all(|n| n > 100), "{seen:?}")
}
