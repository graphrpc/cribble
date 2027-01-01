use super::*;
use crate::{
  Answer, Cell, Composite, Entity, FieldRef, Link, Loaded, Matcher, Members, Nanos, NullOrder, One,
  Parts, Path, Policy, Reason, Request, Row, Scalar, Settings, Take, TokenFault, Verdict, Whole,
  fixture::entities::*,
  guard::{Anywhere, Ready},
  input::{Direction, Nulls, Presence},
  kind, ops, pair,
  path::Never,
  plan::{MadeFrom, orders::*},
  policy::TestUse,
  rejection::*,
};
use core::{cell::RefCell, marker::PhantomData};
use cribble_model::PolicyWord;
use std::{format, string::String, vec};

fn check<E: Entity>(
  gate: &Gate<'_>,
  request: impl Into<Request<E>>,
) -> Result<(Plan, Cost), Rejection> {
  Plan::check(request.into().into_asked()?, gate)
}

use crate::Cost;

/// Refuses one name for one use, and keeps what it was asked.
#[derive(Default)]
struct But {
  not: Option<(&'static str, &'static str, Use)>,
  asked: RefCell<Vec<(&'static str, &'static str, Use)>>,
}

impl Policy for But {
  fn check(&self, field: &FieldRef<'_>, usage: Use) -> Verdict {
    let one = (field.of(), field.name(), usage);
    self.asked.borrow_mut().push(one);
    match self.not == Some(one) {
      true => Verdict::Refuse,
      false => Verdict::Allow,
    }
  }
}

/// Every name on a way and what it is asked for, if its end is asked for that.
fn names(of: &'static Meta, at: Steps, usage: Use) -> Vec<(&'static str, &'static str, Use)> {
  let last = |hop: &Hop| matches!(hop, Hop::Relation(_));
  let beyond = at.iter().collect::<Vec<_>>().iter().rposition(last);
  let (mut has, mut out) = (Some(of), vec![]);
  for (i, hop) in at.iter().enumerate() {
    let of = has.unwrap();
    // a composite before a relation is asked as that is
    let passes = beyond.is_some_and(|n| i <= n);
    let usage = if passes {
      Use::Inside(InsideUse::new(Quant::Is, false))
    } else {
      usage
    };
    let name = match hop {
      Hop::Member(n) => {
        let m = &of.members()[usize::from(n)];
        has = m.inside();
        m.name()
      }
      Hop::Relation(n) => {
        let link = &of.relations()[usize::from(n)];
        has = Some(link.far());
        link.name()
      }
    };
    out.push((of.name(), name, usage))
  }
  out
}

const HIDING: Stamp = Stamp {
  hides: true,
  overhead: 8,
};
const SIGNING: Stamp = Stamp {
  hides: false,
  overhead: 8,
};

/// Whoever is asked sees each key that was said, one that is left out too, before each value of the
/// finished order; and of a name that it refuses nothing else is told.
fn law<E: Entity>(dice: &mut Dice, met: &mut [usize; 3]) {
  let of = Meta::of::<E>();
  for setting in SETTINGS {
    let case = orders::Case::new(of, setting, dice);
    let settings = Settings::new().with_null_order(setting);
    let keys = || case.asked.iter().map(|(key, _)| sort_key::<E>(*key));
    let (gate, hidden) = match dice.roll(3) {
      0 => (Gate::trusted(&settings), false),
      1 => (Gate::trusted(&settings).with_seal(&SIGNING, b"x"), false),
      _ => (Gate::trusted(&settings).with_seal(&HIDING, b"x"), true),
    };
    let all = But::default();
    let list = || Request::<E>::list().order(keys());
    let guarded = !of.is_guarded() && case.links.iter().any(|link| link.far().is_guarded());
    match check(&gate.with_policy(&all), list()) {
      Ok(_) => assert!(!guarded),
      Err(Rejection::NoGuard(_)) => assert!(guarded),
      Err(why) => panic!("{why:?}"),
    }
    let asked = all.asked.into_inner();
    let cursor = Use::Cursor(CursorUse::new(hidden));
    let first: Vec<_> = case
      .asked
      .iter()
      .flat_map(|(key, _)| names(of, key.at(), Use::Order))
      .collect();
    let then: Vec<_> = case
      .order
      .keys()
      .iter()
      .flat_map(|key| names(of, key.member().way(&case.links), cursor))
      .collect();
    let ends = asked.iter().position(|(.., usage)| *usage == cursor);
    let ends = ends.unwrap();
    assert!(first.iter().all(|one| asked[..ends].contains(one)));
    assert!(then.iter().all(|one| asked.contains(one)));
    assert!(!asked[ends..].iter().any(|(.., usage)| *usage == Use::Order));
    met[0] += usize::from(case.order.keys().len() < case.asked.len());
    // one of them is refused, and whatever else is wrong nobody hears of it
    let all: Vec<_> = first.into_iter().chain(then).collect();
    let not = Some(all[dice.roll(all.len() as u64) as usize]);
    let explicit = settings.with_null_order(NullOrder::Explicit);
    let is_order = not.is_some_and(|(.., usage)| usage != cursor);
    let strict = match gate.is_untrusted() {
      false if is_order => Gate::trusted(&explicit),
      _ => Gate::trusted(&settings),
    };
    let strict = match gate.seal() {
      Some((seal, bind)) => strict.with_seal(seal, bind),
      None => strict,
    };
    let page = || list().take(Take::first(3).after("no token"));
    for (gate, request) in [(gate, list()), (gate, page()), (strict, page())] {
      let but = But {
        not,
        ..But::default()
      };
      let why = check(&gate.with_policy(&but), request).map(drop);
      let Err(Rejection::Refused(why)) = why else {
        panic!("{case:?} {not:?}: {why:?}")
      };
      met[1 + usize::from(is_order)] += 1;
      assert_eq!(Some(why.usage()), not.map(|(.., usage)| usage))
    }
  }
}

#[test]
fn every_key_is_asked_for_before_anything_is_said_of_it() {
  let (mut dice, mut met) = (Dice(0x1A5), [0; 3]);
  for _ in 0..times() {
    law::<Issue>(&mut dice, &mut met);
    law::<Project>(&mut dice, &mut met);
    law::<User>(&mut dice, &mut met);
    law::<Desk>(&mut dice, &mut met);
    law::<Note>(&mut dice, &mut met);
    law::<Word>(&mut dice, &mut met);
    law::<Ticket>(&mut dice, &mut met)
  }
  assert!(met.iter().all(|met| *met > 200), "{met:?}")
}

/// A value that no client may read goes into no token, whether somebody sorted by it or not.
#[test]
fn a_restricted_member_is_no_key_of_a_clients() {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let refused = |of: &'static Meta, at: Steps, usage: Use| {
    let field = FieldPath::new(of, at);
    Err(Rejection::Refused(RefusedRejection::new(field, usage)))
  };
  let why = |gate: Gate<'_>, request: Request<Desk>| check(&gate, request).map(drop);
  let (desk, owner) = (Meta::of::<Desk>(), Desk::OWNER_ID);
  let [open, hidden] = [false, true].map(|hidden| Use::Cursor(CursorUse::new(hidden)));
  assert_eq!(
    why(gate, Request::list().order([owner.asc()])),
    refused(desk, owner.at(), Use::Order)
  );
  // the key of its rows is one, and is in each order. A seal alone does not open it
  assert_eq!(why(gate, Request::list()), refused(desk, owner.at(), open));
  let sealed = gate.with_seal(&HIDING, b"");
  assert_eq!(
    why(sealed, Request::list()),
    refused(desk, owner.at(), hidden)
  );
  // a service may let it through where nobody can read it
  struct Unread;
  impl Policy for Unread {
    fn check(&self, field: &FieldRef<'_>, usage: Use) -> Verdict {
      match usage {
        Use::Cursor(cursor) if cursor.is_hidden() => Verdict::Allow,
        _ if field.is_restricted() => Verdict::Refuse,
        _ => Verdict::Allow,
      }
    }
  }
  assert_eq!(why(sealed.with_policy(&Unread), Request::list()), Ok(()));
  let signed = gate.with_seal(&SIGNING, b"").with_policy(&Unread);
  assert_eq!(
    why(signed, Request::list()),
    refused(desk, owner.at(), open)
  );
  // nor beyond a reference
  let tenant = Issue::PROJECT.then(Project::TENANT);
  let list = Request::list().order([tenant.asc()]);
  let at = Project::TENANT.at();
  let why = check(&gate, list).map(drop);
  assert_eq!(why, refused(Meta::of::<Project>(), at, Use::Order))
}

/// As they are said: what is left out later counts too, and what the key of the entity adds does not.
#[test]
fn an_order_is_held_to_its_limits_as_it_is_said() {
  let project = |at: Path<Project, String>| Issue::PROJECT.then(at);
  let lead = Issue::PROJECT.then(Project::LEAD.then(User::NAME));
  let keys = [
    project(Project::NAME).asc(),
    Issue::NO.asc(),
    project(Project::NAME).desc(),
    lead.asc(),
    Issue::NO.desc(),
  ];
  let ask = |keys: &[SortKey<Issue>], limit: Limit, n: u32| {
    let limits = Limits::untrusted()
      .with(Limit::SortKeys, 8)
      .with(Limit::Joins, 8)
      .with(limit, n);
    let settings = Settings::new().with_limits(limits);
    // a name without a longest value is not what this is about
    let gate = Gate::untrusted(&settings).with_untrusted(false);
    let list = Request::list().order(keys.iter().copied());
    check(&gate, list).map(|(_, cost)| (cost.sort_keys(), cost.joins(), cost.unindexed()))
  };
  let over = |limit, n| Err(Rejection::Limit(LimitRejection::new(limit, n)));
  assert_eq!(ask(&keys, Limit::SortKeys, 5), Ok((5, 2, 2)));
  assert_eq!(ask(&keys, Limit::SortKeys, 4), over(Limit::SortKeys, 4));
  assert_eq!(ask(&keys, Limit::Joins, 2), Ok((5, 2, 2)));
  assert_eq!(ask(&keys, Limit::Joins, 1), over(Limit::Joins, 1));
  // one way inside the other passes both, in either order
  assert_eq!(ask(&keys[3..4], Limit::Joins, 2), Ok((1, 2, 1)));
  assert_eq!(ask(&keys[3..4], Limit::Joins, 1), over(Limit::Joins, 1));
  assert_eq!(ask(&[keys[3], keys[0]], Limit::Joins, 2), Ok((2, 2, 2)));
  // the whole key makes the rest say nothing, and it counts all the same
  let whole = [Issue::PROJECT_ID.asc(), Issue::NO.asc(), keys[0]];
  assert_eq!(ask(&whole, Limit::Joins, 1), Ok((3, 1, 0)));
  assert_eq!(ask(&whole, Limit::Joins, 0), over(Limit::Joins, 0));
  assert_eq!(ask(&[], Limit::SortKeys, 0), Ok((0, 0, 0)))
}

/// A client hears of a page that cannot go on before a row is read, and the server's own code may
/// ask for it.
#[test]
fn a_clients_order_has_a_longest_token() {
  let settings = Settings::new();
  let [client, server] = [Gate::untrusted(&settings), Gate::trusted(&settings)];
  let why = |gate: &Gate<'_>, key: SortKey<Issue>| {
    let list = Request::list().order([key]);
    check(gate, list).map(drop)
  };
  let title = FieldPath::new(Meta::of::<Issue>(), Issue::TITLE.at());
  let none = Rejection::NoLargest(NoLargestRejection::new(title));
  assert_eq!(why(&client, Issue::TITLE.asc()), Err(none));
  assert_eq!(why(&server, Issue::TITLE.asc()), Ok(()));
  // what makes a client is neither the policy nor the limits
  let judged = But::default();
  assert_eq!(
    why(&server.with_policy(&judged), Issue::TITLE.asc()),
    Ok(())
  );
  let name = Issue::PROJECT.then(Project::NAME).asc();
  assert_eq!(why(&client, name), Ok(()));
  // a value that would be refused when it comes back does not go out
  let held = |limit, n| {
    let settings = settings.with_limits(Limits::untrusted().with(limit, n));
    why(&Gate::untrusted(&settings), name)
  };
  let over = |limit, n| Err(Rejection::Limit(LimitRejection::new(limit, n)));
  assert_eq!(held(Limit::OperandBytes, 200), Ok(()));
  assert_eq!(
    held(Limit::OperandBytes, 199),
    over(Limit::OperandBytes, 199)
  );
  assert_eq!(held(Limit::NumberBytes, 8), Ok(()));
  assert_eq!(held(Limit::NumberBytes, 7), over(Limit::NumberBytes, 7));
  assert_eq!(why(&client.with_seal(&HIDING, b""), name), Ok(()));
  // what a seal adds counts
  let wide = Stamp {
    hides: true,
    overhead: 1 << 10,
  };
  let long = why(&client.with_seal(&wide, b""), Issue::NO.asc());
  assert!(matches!(long, Err(Rejection::TooLong(_))), "{long:?}")
}

/// Of a key that is refused a client does not hear that it has no longest value.
#[test]
fn a_refused_key_comes_before_its_missing_longest_value() {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let list = || Request::<Issue>::list().order([Issue::TITLE.asc()]);
  assert!(matches!(
    check(&gate, list()).map(drop),
    Err(Rejection::NoLargest(_))
  ));
  let title = FieldPath::new(Meta::of::<Issue>(), Issue::TITLE.at());
  for usage in [Use::Order, Use::Cursor(CursorUse::new(false))] {
    let but = But {
      not: Some(("Issue", "title", usage)),
      ..But::default()
    };
    let refused = Rejection::Refused(RefusedRejection::new(title, usage));
    let why = check(&gate.with_policy(&but), list()).map(drop);
    assert_eq!(why, Err(refused))
  }
}

/// Any text is a place in the order, or is refused as a token: nothing panics, whatever stands there.
#[test]
fn any_text_is_a_place_or_is_refused() {
  const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_=+/ ";
  let (settings, mut dice, mut met) = (Settings::new(), Dice(0x70C), [0; 2]);
  let gate = Gate::untrusted(&settings);
  let keys = [
    Issue::PARENT_NO.desc(),
    Issue::SHIFT.then(Shift::START).asc(),
  ];
  let list = |token: &str| {
    let list = Request::list().order(keys);
    match token.len() % 2 {
      0 => list.take(Take::first(3).after(token)),
      _ => list.take(Take::last(3).before(token)),
    }
  };
  let mut query = check(&gate, Request::list().order(keys)).unwrap().0;
  query.waive("a test").unwrap();
  let of = Matcher::<Issue>::new(&query, &Loaded::new()).unwrap();
  for _ in 0..300 * times() {
    let row: Issue = Held::some(&mut dice);
    let mut text: Vec<u8> = of.token(&gate, &row).unwrap().as_str().into();
    for _ in 0..dice.roll(4) {
      let at = dice.roll(text.len() as u64) as usize;
      let letter = LETTERS[dice.roll(LETTERS.len() as u64) as usize];
      match dice.roll(4) {
        0 => text.truncate(at + 1),
        1 => text.push(letter),
        2 => text.insert(at, letter),
        _ => text[at] = letter,
      }
    }
    let text = String::from_utf8(text).unwrap();
    match check(&gate, list(&text)) {
      Ok((plan, _)) => {
        // one place has one token
        let seek = plan.seek.as_ref().unwrap();
        let form = plan.order.form(plan.meta, &plan.links, &gate);
        let back = form.write(seek.from().values().collect::<Vec<_>>());
        assert_eq!(&*back.unwrap(), &*text);
        met[0] += 1
      }
      Err(Rejection::Token(_)) => met[1] += 1,
      Err(why) => panic!("{text}: {why:?}"),
    }
  }
  assert!(met.iter().all(|met| *met > 1_000), "{met:?}");
  // of another order, or another type
  let row = Issue::default();
  let token = of.token(&gate, &row).unwrap();
  let other = Request::<Issue>::list().take(Take::first(3).after(token.as_str()));
  let fault = |request| check::<Issue>(&gate, request).map(drop);
  assert_eq!(fault(other), Err(Rejection::Token(TokenFault::OtherOrder)));
  let other = Request::<User>::list().take(Take::first(3).after(token.as_str()));
  let other = check(&gate, other).map(drop);
  assert_eq!(other, Err(Rejection::Token(TokenFault::OtherOrder)));
  let long = "A".repeat(1_025);
  let over = LimitRejection::new(Limit::Token, 1_024);
  assert_eq!(fault(list(&long)), Err(Rejection::Limit(over)))
}

/// It is a client's, as any other operand is.
#[test]
fn a_value_in_a_token_is_held_as_an_operand_is() {
  let settings = Settings::new();
  let server = Gate::trusted(&settings);
  let list = || Request::<Issue>::list().order([Issue::TITLE.asc()]);
  let mut plan = check(&server, list()).unwrap().0;
  plan.waive("a test").unwrap();
  let of = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
  let row = Issue {
    title: Some("a".repeat(100)),
    ..Issue::default()
  };
  let token = of.token(&server, &row).unwrap();
  let ask = |limit, n| {
    let settings = settings.with_limits(Limits::untrusted().with(limit, n));
    let gate = Gate::untrusted(&settings).with_untrusted(false);
    let back = check(&gate, list().take(Take::first(1).after(token.as_str()))).map(drop);
    // it is not given away where it would not be taken back
    assert_eq!(of.token(&gate, &row).map(drop), back);
    back
  };
  let over = |limit, n| Err(Rejection::Limit(LimitRejection::new(limit, n)));
  assert_eq!(ask(Limit::OperandBytes, 100), Ok(()));
  assert_eq!(ask(Limit::OperandBytes, 99), over(Limit::OperandBytes, 99))
}

/// It is asked for the order as it is finished: for the ways to a key, and by what it sorts.
#[test]
fn the_data_source_is_asked_for_each_key_that_sorts() {
  #[derive(Default)]
  struct Source {
    not: Option<FieldPath>,
    asked: RefCell<Vec<String>>,
  }
  impl Profile for Source {
    fn answers(&self, via: &[FieldPath], field: FieldPath, usage: Use) -> Answer {
      let one = format!("{field} {usage} via {via:?}");
      self.asked.borrow_mut().push(one);
      match self.not == Some(field) {
        true => Answer::Refused(Reason::Order),
        false => Answer::Exact,
      }
    }
  }
  let settings = Settings::new();
  let name = Issue::PROJECT.then(Project::LEAD.then(User::NAME));
  let keys = [name.asc(), name.desc(), Issue::NO.asc()];
  let ask = |not| {
    let source = Source {
      not,
      ..Source::default()
    };
    let gate = Gate::trusted(&settings).with_profile(&source);
    let said = check(&gate, Request::list().order(keys)).map(drop);
    (said, source.asked.into_inner())
  };
  let (said, asked) = ask(None);
  assert_eq!(said, Ok(()));
  assert_eq!(
    asked,
    [
      "Issue.project `is` via []",
      "Project.lead `is` via [Issue.project]",
      "User.name a sort via [Issue.project, Project.lead]",
      "Issue.no a sort via []",
      "Issue.project_id a sort via []"
    ]
  );
  let fields = [
    (Meta::of::<Project>(), Project::LEAD.at()),
    (Meta::of::<User>(), User::NAME.at()),
    (Meta::of::<Issue>(), Issue::PROJECT_ID.at()),
  ];
  for (of, at) in fields {
    let field = FieldPath::new(of, at);
    let (said, _) = ask(Some(field));
    let Err(Rejection::Unanswered(why)) = said else {
      panic!("{said:?}")
    };
    assert_eq!((why.field(), why.reason()), (field, Reason::Order))
  }
}

/// Rows of the far entity stand in the order, so its guard is there, whatever comes later.
#[test]
fn an_order_brings_the_guards_of_what_it_passes() {
  let viewer = Viewer { tenant: 1 };
  let settings = Settings::new();
  let name = Issue::PROJECT.then(Project::LEAD.then(User::NAME));
  let list = || Request::list().order([name.asc()]);
  let mut plan = check::<Issue>(&Gate::trusted(&settings), list()).unwrap().0;
  let all = [
    Meta::of::<Issue>(),
    Meta::of::<Project>(),
    Meta::of::<User>(),
  ];
  assert!(plan.entities().eq(all));
  let has = |plan: &Plan| all.map(|of| matches!(plan.guards().of(of), Ok(Guard::By(_))));
  assert_eq!(has(&plan), [false; 3]);
  plan.guard(&viewer).unwrap();
  assert_eq!(has(&plan), [true; 3]);
  // what the server adds reaches nothing, and takes no guard away
  let more = Issue::NO.gt(1).into_raw().into_made();
  plan
    .narrow(more.unwrap(), MadeFrom::Context(&viewer))
    .unwrap();
  assert_eq!(has(&plan), [true; 3]);
  assert_eq!(has(&plan.copy_in(&Global).unwrap()), [true; 3]);
  // what has no guard of its own does not sort by what has one
  let keeper = Path::<Open, String>::over(
    Open::PLACE
      .at()
      .then(Place::KEEPER.at())
      .then(User::NAME.at()),
  );
  let open = Request::<Open>::list().order([keeper.asc()]);
  let none = NoGuardRejection::new(Meta::of::<User>());
  let why = check(&Gate::trusted(&settings), open).map(drop);
  assert_eq!(why, Err(Rejection::NoGuard(none)))
}

/// Where the nulls go is a client's to say only of a member that leaves it to clients. What the key
/// says of itself is the service's own word, whoever the gate is for.
#[test]
fn a_client_places_the_nulls_only_where_it_may() {
  use Presence::{Absent, Value};
  let settings = Settings::new();
  let why = |gate: Gate<'_>, key: SortKey<Issue>| {
    let list = Request::list().order([key]);
    check(&gate, list).map(drop).err()
  };
  let field = FieldPath::new(Meta::of::<Issue>(), Issue::PARENT_NO.at());
  let not_there = Some(Rejection::NullPlace(NullPlaceRejection::new(field)));
  for gate in [Gate::untrusted(&settings), Gate::trusted(&settings)] {
    for key in [Issue::PARENT_NO.asc(), Issue::PARENT_NO.desc().nulls_last()] {
      assert_eq!(why(gate, key), None);
      assert_eq!(why(gate, key.sorted(Value(Direction::Desc), Absent)), None);
      for place in [Nulls::First, Nulls::Last] {
        assert_eq!(why(gate, key.sorted(Absent, Value(place))), not_there)
      }
    }
  }
  // the title leaves it to them, and has no longest value, which is another matter
  let title = Issue::TITLE.asc().sorted(Absent, Value(Nulls::First));
  assert_eq!(why(Gate::trusted(&settings), title), None)
}

described!(Private: Anywhere { 0 SERIAL serial: i64, Never; } []);

impl Composite for Private {
  type Ops = ops::Equal;
}

described!(Filed: Ready {
  0 PRIVATE private: Whole<Private>, Never, with_policy(PolicyWord::Restricted);
  1 SEEN seen: bool, Never;
} []);

impl Entity for Filed {
  type Key = i64;
  type KeyPaths = (Path<Filed, i64>,);
  const KEY: Self::KeyPaths = (Filed::PRIVATE.then(Private::SERIAL),);
}

/// Nobody named the key of the rows, so its refusal ends at the member that is restricted. One that a
/// client names comes back as it was named.
#[test]
fn a_refused_key_tells_nothing_of_what_lies_in_it() {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let refused = |at, usage| {
    let field = FieldPath::new(Meta::of::<Filed>(), at);
    Err(Rejection::Refused(RefusedRejection::new(field, usage)))
  };
  let open = Use::Cursor(CursorUse::new(false));
  let serial = Filed::PRIVATE.then(Private::SERIAL);
  for list in [
    Request::<Filed>::list(),
    Request::list().order([Filed::SEEN.asc()]),
  ] {
    let why = check(&gate, list).map(drop);
    assert_eq!(why, refused(Filed::PRIVATE.at(), open));
    let said = format!("{}", why.unwrap_err());
    assert!(!said.contains("serial"), "{said}")
  }
  let named = check(&gate, Request::list().order([serial.asc()])).map(drop);
  assert_eq!(named, refused(serial.at(), Use::Order))
}

// It names a row of the one above.
described!(Folder: Ready { 0 SERIAL serial: i64, Never; } [Folder::FILED]);

keyed!(Folder, i64, (SERIAL: i64));

impl Folder {
  const FILED: Link<Folder, Filed, One> = Link::reference(
    0,
    "filed",
    &[pair(Folder::SERIAL, Filed::PRIVATE.then(Private::SERIAL))],
  );
}

/// One row of an entity, whose key is 7.
struct Seven<E>(PhantomData<E>);

impl<E: Members> Row for Seven<E> {
  type Of = E;

  fn cell(&self, n: u16) -> Cell<'_> {
    let m = &Meta::of::<E>().members()[usize::from(n)];
    match m.inside() {
      Some(_) => Cell::Row(&Seven::<Private>(PhantomData)),
      None => Cell::Value(<i64 as Scalar>::lower(&7).into()),
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

/// Nor does whoever asks for a row by its key name the members of that key.
#[test]
fn a_refused_key_of_named_rows_tells_no_more() {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let private = FieldPath::new(Meta::of::<Filed>(), Filed::PRIVATE.at());
  let usage = Use::Test(TestUse::new(Op::In, false, false));
  let refused = Rejection::Refused(RefusedRejection::new(private, usage));
  for request in [
    Request::<Filed>::by_id(&7),
    Request::by_ids(&[7, 8]),
    Request::by_rows([&Seven::<Filed>(PhantomData)]),
    Request::targets(Folder::FILED, [&Seven::<Folder>(PhantomData)]),
  ] {
    let why = check(&gate, request).map(drop).unwrap_err();
    assert_eq!(why, refused);
    let said = format!("{why}");
    assert!(!said.contains("serial"), "{said}")
  }
}

pub(crate) struct When;

impl Scalar for When {
  type Value = Nanos;
  type Kind = kind::Time;
  type Ops = ops::Ordered;

  fn lower(v: &Nanos) -> Nanos {
    *v
  }
}

/// A row of [`Kinds`] with that key.
struct Byte(u8);

impl Row for Byte {
  type Of = Kinds;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Value(<u8 as Scalar>::lower(&self.0).into())
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

described!(Kinds: Ready {
  0 BYTE byte: u8, Never;
  1 YES yes: bool, Never;
  2 HEIGHT height: f64, Never;
  3 AT at: When, Never;
  4 WIDE wide: u64, Never;
  5 SMALL small: i8, Never;
} []);

keyed!(Kinds, u8, (BYTE: u8));

/// An order that a client's gate lets pass has room for the largest value of each key, by both limits
/// of an operand: no row can be one whose token is refused.
#[test]
fn the_largest_value_of_each_kind_is_held() {
  let why = |limit, n, key: SortKey<Kinds>| {
    let settings = Settings::new().with_limits(Limits::untrusted().with(limit, n));
    let gate = Gate::untrusted(&settings);
    check(&gate, Request::list().order([key])).map(drop)
  };
  let (bytes, number) = (Limit::OperandBytes, Limit::NumberBytes);
  for (key, limit, most) in [
    (Kinds::BYTE.asc(), number, 2),
    (Kinds::BYTE.asc(), bytes, 2),
    (Kinds::WIDE.asc(), number, 9),
    (Kinds::WIDE.asc(), bytes, 9),
    (Kinds::HEIGHT.asc(), bytes, 8),
    (Kinds::AT.asc(), bytes, 16),
    // the key of the rows is one more, and needs two bytes
    (Kinds::YES.asc(), bytes, 2),
    (Kinds::SMALL.asc(), number, 2),
  ] {
    assert_eq!(why(limit, most, key), Ok(()));
    let over = LimitRejection::new(limit, most - 1);
    assert_eq!(why(limit, most - 1, key), Err(Rejection::Limit(over)))
  }
  // and what passes has a token for each row
  let settings = Settings::new().with_limits(Limits::untrusted().with(number, 2));
  let gate = Gate::untrusted(&settings);
  let plan = check(&gate, Request::<Kinds>::list()).unwrap().0;
  let of = Matcher::<Kinds>::new(&plan, &Loaded::new()).unwrap();
  for byte in [0, 127, 128, 255] {
    assert!(of.token(&gate, &Byte(byte)).is_ok(), "{byte}")
  }
}
