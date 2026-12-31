use super::*;
use crate::{
  Answer, BadValue, FieldPath, FieldRef, Filter, KindName, Path, Policy, Profile, Reason, Request,
  Settings, Unstorable, Use, Verdict, filter::some::through, fixture::entities::*, path::*,
  plan::world::*, policy::TestUse, value::BadKind,
};
use std::{format, string::String, vec::Vec};

fn check<E: Entity>(
  gate: &Gate<'_>,
  request: impl Into<Request<E>>,
) -> Result<(Plan, Cost), Rejection> {
  Plan::check(request.into().into_asked()?, gate)
}

fn why<E: Entity>(request: impl Into<Request<E>>) -> Rejection {
  check(&Gate::trusted(&Settings::new()), request).unwrap_err()
}

/// Lets everything pass, and keeps the names that it was asked and how.
#[derive(Default)]
struct All(core::cell::RefCell<Vec<String>>);

impl Policy for All {
  fn check(&self, field: &FieldRef<'_>, usage: Use) -> Verdict {
    let name = format!(
      "{}.{} {usage} via {:?}",
      field.of(),
      field.name(),
      field.via()
    );
    self.0.borrow_mut().push(name);
    Verdict::Allow
  }
}

/// Answers everything but one name, and keeps the names that it was asked and how.
#[derive(Default)]
struct But {
  not: Option<FieldPath>,
  asked: core::cell::RefCell<Vec<(FieldPath, String)>>,
}

impl Profile for But {
  fn answers(&self, via: &[FieldPath], field: FieldPath, usage: Use) -> Answer {
    let one = (field, format!("{field} {usage} via {via:?}"));
    self.asked.borrow_mut().push(one);
    if self.not == Some(field) {
      Answer::Refused(Reason::Element)
    } else {
      Answer::Exact
    }
  }
}

/// Rows that are named by keys are those that a condition on the same members finds.
#[test]
fn keys_say_what_a_condition_on_their_members_says() {
  let mut dice = Dice(0x4E7);
  let settings = Settings::new();
  for _ in 0..20 {
    let world = World::new(&mut dice, 6);
    let rows: Vec<Issue> = dice.of(5);
    let keys: Vec<_> = rows.iter().map(|row| (row.project_id, row.no)).collect();
    let one = |(project, no): &(i64, i64)| Issue::PROJECT_ID.eq(*project).and(Issue::NO.eq(*no));
    let same = trusted(Filter::any(keys.iter().map(one))).unwrap();
    let (plan, cost) = check(&Gate::trusted(&settings), Request::<Issue>::by_ids(&keys)).unwrap();
    assert_eq!((cost.rows(), plan.take.size()), (5, Some(5)));
    let named = plan.keys.as_ref().unwrap();
    for row in world.of(Meta::of::<Issue>()) {
      let parts = |i| named.get(i).unwrap().zip(named.members());
      let is = |i: &usize| {
        parts(*i)
          .all(|(v, at)| matches!(crate::Cell::Row(row).at(*at), crate::Cell::Value(w) if w == v))
      };
      let holds = world.holds(&same, &same.filter, 0, crate::Cell::Row(row), true);
      assert_eq!((0..named.len()).any(|i| is(&i)), holds)
    }
  }
}

#[test]
fn the_members_of_a_list_of_keys_are_asked_for() {
  let settings = Settings::new();
  let asked = |request: Request<Issue>| {
    let all = All::default();
    check(&Gate::untrusted(&settings).with_policy(&all), request).unwrap();
    all.0.into_inner()
  };
  let by_id = asked(Request::by_id(&(1, 2)));
  assert_eq!(
    by_id,
    [
      "Issue.project_id equality via []",
      "Issue.no equality via []",
      // each list has an order that ends in the key
      "Issue.project_id a value in a page token via []",
      "Issue.no a value in a page token via []"
    ]
  );
  // of an element, its collection first
  let back = asked(Request::targets(Issue::TIED, &[Issue::default()]));
  assert_eq!(back, by_id);
  let tied = asked(Request::targets(Issue::TIED_FROM, &[Issue::default()]));
  assert_eq!(tied[0], "Issue.ties `any` via []");
  assert!(
    tied[1..5]
      .iter()
      .all(|one| one.ends_with("via [Issue.ties]")),
    "{tied:?}"
  );
  assert_eq!(tied[5..], by_id[2..]);
  // a client may not name rows by a member that is restricted
  let desk = check(&Gate::untrusted(&settings), Request::<Desk>::by_id(&1)).unwrap_err();
  let usage = Use::Test(TestUse::new(Op::In, false, false));
  let owner = FieldPath::new(Meta::of::<Desk>(), Desk::OWNER_ID.at());
  assert_eq!(
    desk,
    Rejection::Refused(RefusedRejection::new(owner, usage))
  );
  // the data source is asked for the same, and one name that it does not answer refuses the request
  let tied = Request::targets(Issue::TIED_FROM, &[Issue::default()]);
  let requests = [Request::by_id(&(1, 2)), tied];
  let want: [&[&str]; 2] = [
    &[
      "Issue.project_id equality via []",
      "Issue.no equality via []",
      "Issue.project_id a sort via []",
      "Issue.no a sort via []",
    ],
    &[
      "Issue.ties `any` via []",
      "Tie.key.project_id equality via [Issue.ties]",
      "Tie.key.no equality via [Issue.ties]",
      "Issue.project_id a sort via []",
      "Issue.no a sort via []",
    ],
  ];
  for (request, want) in requests.into_iter().zip(want) {
    let all = But::default();
    check(
      &Gate::trusted(&settings).with_profile(&all),
      request.clone(),
    )
    .unwrap();
    let asked = all.asked.into_inner();
    assert!(asked.iter().map(|(_, one)| one).eq(want), "{asked:?}");
    for (field, _) in asked {
      let but = But {
        not: Some(field),
        ..But::default()
      };
      let why = check(
        &Gate::trusted(&settings).with_profile(&but),
        request.clone(),
      );
      let Err(Rejection::Unanswered(why)) = why.map(drop) else {
        panic!("{field}")
      };
      assert_eq!((why.field(), why.reason()), (field, Reason::Element))
    }
  }
}

/// A filter without its type may name a relation that no path of the entity reaches.
#[test]
fn an_entity_without_a_guard_reaches_no_guarded_one() {
  let keeper = Open::PLACE.at().then(Place::KEEPER.at());
  let filter = Filter::<Open>::from(through(keeper, Quant::Found, None));
  let none = NoGuardRejection::new(Meta::of::<User>());
  assert_eq!(why(filter), Rejection::NoGuard(none));
}

#[test]
fn an_answer_has_as_many_rows_as_its_page_or_its_keys() {
  let settings = Settings::new().with_page_size(7);
  let rows = |request: Request<Issue>| {
    let (plan, cost) = check(&Gate::untrusted(&settings), request).unwrap();
    assert_eq!(plan.take.size(), Some(cost.rows()));
    cost.rows()
  };
  let keys = [(1, 1), (1, 2), (1, 3)];
  assert_eq!(rows(Request::list()), 7);
  assert_eq!(rows(Request::list().take(Take::first(9))), 9);
  assert_eq!(rows(Request::by_ids(&keys)), 3);
  assert_eq!(rows(Request::by_ids(&keys).take(Take::last(2))), 2);
  assert_eq!(rows(Request::by_ids(&keys).take(Take::first(9))), 3);
  assert_eq!(rows(Request::by_ids(&[])), 0);
  // a key may find many rows by a way back, and one by a reference
  let one = [Issue::default()];
  assert_eq!(
    rows(Request::targets(Issue::PARTS, &one).take(Take::first(5))),
    5
  );
  assert_eq!(
    rows(Request::targets(
      Issue::PARENT,
      &[Issue {
        parent_no: Some(1),
        ..Issue::default()
      }]
    )),
    1
  );
  assert_eq!(rows(Request::targets(Issue::TIED_FROM, &one)), 7);
  // where nobody says a size, no more than one may ask
  let few = settings.with_limits(Limits::untrusted().with(Limit::PageSize, 4));
  assert_eq!(
    check::<Issue>(&Gate::untrusted(&few), Request::list())
      .unwrap()
      .1
      .rows(),
    4
  );
  // a page without room is no empty answer, whoever made it so
  let limits = Limits::untrusted().with(Limit::PageSize, 0);
  let without = [
    (few, Request::list().take(Take::first(0))),
    (settings.with_page_size(0), Request::list()),
    (settings.with_limits(limits), Request::list()),
  ];
  for (settings, request) in without {
    let none = check::<Issue>(&Gate::untrusted(&settings), request);
    assert!(matches!(none, Err(Rejection::Paging(_))));
  }
}

/// At its border it passes, and one past it not.
#[test]
fn a_request_is_held_to_the_limits_of_its_gate() {
  let own = |limit, n| Settings::new().with_limits(Limits::untrusted().with(limit, n));
  let ask = |limit, n, request: Request<Word>| {
    let all = All::default();
    let fits = |n| {
      // its key has no longest value, which is not what this is about
      let gate = Gate::untrusted(&own(limit, n)).with_untrusted(false);
      check(&gate.with_policy(&all), request.clone()).map(drop)
    };
    assert_eq!(fits(n), Ok(()), "{limit}");
    let over = LimitRejection::new(limit, n - 1);
    assert_eq!(fits(n - 1), Err(Rejection::Limit(over)), "{limit}")
  };
  let text = |n: usize| "t".repeat(n);
  let key = |n| (Loose { n: Shaky(1) }, Size::default(), text(n));
  let bytes = |keys: &[(Loose, Size, String)]| {
    let list = Request::<Word>::by_ids(keys)
      .into_asked()
      .ok()
      .unwrap()
      .into_parts()
      .1;
    list.unwrap().bytes() as u32
  };
  ask(Limit::Items, 3, Word::TEXT.is_in((0..3).map(text)).into());
  ask(
    Limit::OperandBytes,
    9,
    Word::TEXT.is_in([text(9), text(1)]).into(),
  );
  ask(
    Limit::NumberBytes,
    2,
    Word::OF.then(Loose::N).eq(300).into(),
  );
  ask(Limit::Items, 3, Request::by_ids(&[key(1), key(2), key(3)]));
  ask(Limit::OperandBytes, 90, Request::by_ids(&[key(90), key(1)]));
  let two = [key(20), key(30)];
  ask(Limit::KeyBytes, bytes(&two), Request::by_ids(&two));
  ask(Limit::PageSize, 5, Request::list().take(Take::first(5)));
  // the keys are no operands of the condition beside them
  let both = Request::by_ids(&two).filter(Word::TEXT.eq(text(7)));
  ask(Limit::Bytes, 7, both.clone());
  ask(Limit::Operands, 1, both.clone());
  let (_, cost) = check(&Gate::trusted(&Settings::new()), both).unwrap();
  assert_eq!((cost.bytes(), cost.key_bytes()), (7, bytes(&two)));
}

/// A filter is held as it was said. Its tree may have more nodes, as many as a service lets.
#[test]
fn a_tree_has_a_limit_of_its_own() {
  // one node as it is said, and four in the tree: three references and the test
  let far = Issue::PARENT.then(Issue::PARENT.then(Issue::PARENT.then(Issue::NO)));
  let filter = Filter::any((1..128).map(|n| far.eq(n)));
  let nodes = |limits: Limits| {
    let settings = Settings::new().with_limits(limits);
    let (_, cost) = check(&Gate::untrusted(&settings), filter.clone())?;
    Ok((cost.nodes(), cost.tree_nodes()))
  };
  let (ours, both) = (Limits::untrusted(), (128, 1 + 4 * 127));
  assert_eq!(nodes(ours), Ok(both));
  assert_eq!(nodes(ours.with(Limit::TreeNodes, both.1)), Ok(both));
  let over = LimitRejection::new(Limit::TreeNodes, both.1 - 1);
  let less = nodes(ours.with(Limit::TreeNodes, both.1 - 1));
  assert_eq!(less, Err(Rejection::Limit(over)));
}

/// A filter without its type may come from anywhere: it is held against the metadata like one that a
/// client has written.
#[test]
fn a_condition_that_its_type_does_not_have_is_refused() {
  let of = Meta::of::<Issue>();
  let at = |steps| FieldPath::new(of, steps);
  let unknown = |steps| Rejection::Unknown(UnknownRejection::new(at(steps)));
  // no such member, one that has no such operator, one of another shape
  let nowhere = Path::<Issue, String>::new(99);
  assert_eq!(why(nowhere.eq("a".into())), unknown(nowhere.at()));
  assert_eq!(why(nowhere.is_in([])), unknown(nowhere.at()));
  let secret = (0..)
    .zip(of.members())
    .find(|(_, m)| m.kind().is_some() && !m.ops().eq());
  let secret = Path::<Issue, String>::new(secret.unwrap().0);
  assert_eq!(why(secret.eq("a".into())), unknown(secret.at()));
  // a value of another kind, and a fold on what is no text
  let number = Path::<Issue, String>::new(1);
  assert_eq!(number.at(), Issue::NO.at());
  let kind = BadValue::Kind(BadKind::new(KindName::Number, KindName::Text));
  let no = OperandRejection::new(at(number.at()), Some(crate::Ask::Eq), kind);
  assert_eq!(why(number.eq("a".into())), Rejection::Operand(no));
  assert_eq!(why(number.ascii_ci().eq("a".into())), unknown(number.at()));
  // a collection where one value is meant
  let Some(Hop::Member(n)) = Issue::LABEL_IDS.at().get(0) else {
    panic!()
  };
  let list = Path::<Issue, i64>::new(n);
  assert_eq!(
    why(list.eq(1)),
    Rejection::NotOne(NotOneRejection::new(at(list.at())))
  );
  // values that no operator can mean
  let state = Rejection::Unstorable(UnstorableRejection::new(
    at(Issue::STATE.at()),
    Unstorable::no_name("state", 7),
  ));
  assert_eq!(why(Issue::STATE.eq(State::Other(7))), state);
  let bits = Rejection::UndeclaredBits(UndeclaredBitsRejection::new(at(Issue::RIGHTS.at())));
  assert_eq!(why(Issue::RIGHTS.has_all(Rights(0b1001))), bits);
  assert_eq!(why(Issue::RIGHTS.eq(Rights(0b1001))), bits);
  assert_eq!(why(Issue::RIGHTS.ne(Rights(0b1001))), bits);
  assert_eq!(why(Issue::RIGHTS.is_in([Rights(1), Rights(0b1000)])), bits);
  assert_eq!(why(Issue::RIGHTS.not_in([Rights(0b1000)])), bits);
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  assert!(
    check(&gate, Issue::RIGHTS.eq(Rights(0)))
      .and_then(|_| check(&gate, Issue::RIGHTS.has_all(Rights(0))))
      .is_ok()
  );
  let range = Rejection::ReversedRange(ReversedRangeRejection::new(at(Issue::NO.at())));
  #[expect(
    clippy::reversed_empty_ranges,
    reason = "tests that a reversed range is refused"
  )]
  let reversed = Issue::NO.in_range(5..4);
  assert_eq!(why(reversed), range);
}

/// It would find nothing by `eq`, and by `ne` let rows pass, in silence.
#[test]
fn a_null_where_a_member_has_none_is_refused() {
  let of = Meta::of::<Strange>();
  let at = |of_n: Steps, ask| {
    let at = FieldPath::new(of, of_n);
    Rejection::Null(NullRejection::new(at, Some(ask)))
  };
  let null = |ask| at(Strange::OF.then(Loose::N).at(), ask);
  let loose = |n| Loose { n: Shaky(n) };
  assert_eq!(why(Strange::OF.eq(loose(-1))), null(crate::Ask::Eq));
  assert_eq!(why(Strange::OF.ne(loose(-1))), null(crate::Ask::Ne));
  assert_eq!(
    why(Strange::OF.is_in([loose(1), loose(-1)])),
    null(crate::Ask::In)
  );
  assert_eq!(
    why(Strange::OF.not_in([loose(1), loose(-1)])),
    null(crate::Ask::NotIn)
  );
  // and beside what may be null, where each part is a test of its own
  let null = |ask| at(Strange::BY.then(Loose::N).at(), ask);
  assert_eq!(why(Strange::BY.eq(loose(-1))), null(crate::Ask::Eq));
  assert_eq!(
    why(Strange::BY.differs_from(loose(-1))),
    null(crate::Ask::Ne)
  );
}

#[test]
fn what_is_not_answered_yet_says_so() {
  let name = Issue::PROJECT.then(Project::NAME);
  let all = [
    Request::list().with(name),
    Request::list().order([name.asc()]).with(name),
  ];
  for request in all {
    assert!(matches!(why(request), Rejection::NotYet(_)))
  }
}

/// Each path is held by itself: that of a test, of a relation, of a key, and of what stands inside a
/// scope. How long it is comes before whether it may be asked.
#[test]
fn no_path_is_longer_than_its_limit() {
  fn held<E: Entity>(steps: u32, request: impl Into<Request<E>>) {
    let request = request.into();
    let ask = |n| {
      let limits = Limits::untrusted().with(Limit::Steps, n);
      let (settings, all) = (Settings::new().with_limits(limits), All::default());
      let gate = Gate::untrusted(&settings).with_policy(&all);
      // nor is this about the longest value of a key
      let gate = gate.with_untrusted(false);
      let said = check(&gate, request.clone()).map(drop);
      (said, all.0.into_inner().len())
    };
    assert_eq!(ask(steps).0, Ok(()));
    let over = LimitRejection::new(Limit::Steps, steps - 1);
    let (said, asked) = ask(steps - 1);
    assert_eq!(said, Err(Rejection::Limit(over)));
    // of the first name alone nothing was asked
    assert!(steps > 1 || asked == 0)
  }
  held(1, Issue::NO.eq(1));
  held(1, Issue::PROJECT.is_found());
  held(1, Issue::LABEL_IDS.has(1));
  held(1, Request::<Issue>::by_id(&(1, 2)));
  held(2, Issue::PROJECT.then(Project::ID).eq(1));
  held(2, User::HOME.to(Place::KEEPER).is_found());
  held(2, Issue::PARTS.any(Issue::PROJECT.then(Project::ID).eq(1)));
  // a whole composite is asked for by its parts
  held(2, Word::OF.eq(Loose { n: Shaky(1) }));
  let key = (Loose { n: Shaky(1) }, Size::default(), String::new());
  held(2, Request::<Word>::by_id(&key));
  held(2, Request::targets(Issue::TIED_FROM, &[Issue::default()]))
}

/// A key among the elements of a collection is found as `any` finds it, and costs the same scope.
#[test]
fn a_key_among_elements_opens_a_scope() {
  let scopes = |most, request: Request<Issue>| {
    let limits = Limits::untrusted().with(Limit::Scopes, most);
    let settings = Settings::new().with_limits(limits);
    let all = All::default();
    let said = check(&Gate::untrusted(&settings).with_policy(&all), request);
    said.map(|(_, cost)| cost.scopes())
  };
  let over = |n| Err(Rejection::Limit(LimitRejection::new(Limit::Scopes, n)));
  let tied = || Request::targets(Issue::TIED_FROM, &[Issue::default()]);
  let has = || Request::from(Issue::LABEL_IDS.has(1));
  assert_eq!([scopes(0, has()), scopes(0, tied())], [over(0), over(0)]);
  assert_eq!([scopes(1, has()), scopes(1, tied())], [Ok(1), Ok(1)]);
  assert_eq!(scopes(0, Request::by_id(&(1, 2))), Ok(0));
  // it stands beside those of the condition, and not inside them
  let two = Issue::PARTS.any(Issue::LABEL_IDS.has(1));
  assert_eq!(scopes(2, tied().filter(two)), Ok(2));
}
