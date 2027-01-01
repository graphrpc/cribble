use super::*;
use crate::{
  Entity, FieldPath, Filter, Gate, Link, Many, One, Request, Settings,
  fixture::entities::*,
  plan::{MadeFrom, world::*},
  rejection::UnpairedRejection,
};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::{format, string::String, vec};

mod foreign;

fn viewer() -> Viewer {
  Viewer { tenant: 1 }
}

/// What the viewer of tenant 1 gets of these rows.
fn seen<E>(filter: Filter<E>, loaded: &Loaded<'_>, rows: &[E]) -> Vec<bool>
where
  E: Entity<Guarding = crate::guard::NeedsGuard<Viewer>> + Row<Of = E>,
{
  let query = Gate::trusted(&Settings::new()).check(filter).unwrap();
  let query = query.guard(&viewer()).unwrap();
  let of = query.matcher_with(loaded).unwrap();
  rows.iter().map(|row| of.matches(row)).collect()
}

/// The same of an entity without a guard, though those behind it have theirs.
fn open<E: Entity + Row<Of = E>>(filter: Filter<E>, loaded: &Loaded<'_>, rows: &[E]) -> Vec<bool> {
  let mut plan = trusted::<E>(filter).unwrap();
  plan.fill(MadeFrom::Context(viewer()).erased()).unwrap();
  let of = Matcher::<E>::new(&plan, loaded).unwrap();
  rows.iter().map(|row| of.matches(row)).collect()
}

/// Each quantifier over a relation to many, in both signs. `behind` says of each row which of those
/// that may be seen behind it meet `p`.
fn many<S: Entity + Row<Of = S>, T: Entity>(
  link: Link<S, T, Many>,
  p: Filter<T>,
  loaded: &Loaded<'_>,
  rows: &[S],
  behind: &[&[bool]],
) {
  assert_eq!(rows.len(), behind.len());
  let holds = |what: &str, filter: Filter<S>, want: &dyn Fn(&[bool]) -> bool| {
    let want: Vec<_> = behind.iter().map(|of| want(of)).collect();
    let not: Vec<_> = want.iter().map(|want| !want).collect();
    assert_eq!(open(filter.clone(), loaded, rows), want, "{what}");
    assert_eq!(open(!filter, loaded, rows), not, "not {what}")
  };
  holds("any", link.any(p.clone()), &|of| of.contains(&true));
  holds("all", link.all(p.clone()), &|of| !of.contains(&false));
  holds("none", link.none(p.clone()), &|of| !of.contains(&true));
  holds("not any", link.any(!p), &|of| of.contains(&false));
  holds("empty", link.is_empty(), &|of| of.is_empty());
  for n in 0..5 {
    holds("count", link.count().eq(n), &|of| of.len() as u64 == n);
    holds("more", link.count().gt(n), &|of| of.len() as u64 > n)
  }
}

/// The same of a relation to one: whether the row behind meets `p`, if one may be seen.
fn one<S: Entity + Row<Of = S>, T: Entity>(
  link: Link<S, T, One>,
  p: Filter<T>,
  loaded: &Loaded<'_>,
  rows: &[S],
  behind: &[Option<bool>],
) {
  let is = |of: Option<bool>| behind.iter().map(|one| *one == of).collect::<Vec<_>>();
  assert_eq!(open(link.is(p.clone()), loaded, rows), is(Some(true)));
  assert_eq!(open(!link.is(p.clone()), loaded, rows), is(Some(false)));
  assert_eq!(open(link.is(!p.clone()), loaded, rows), is(Some(false)));
  assert_eq!(open(!link.is(!p), loaded, rows), is(Some(true)));
  assert_eq!(open(!link.is_found(), loaded, rows), is(None));
  let found: Vec<_> = behind.iter().map(Option::is_some).collect();
  assert_eq!(open(link.is_found(), loaded, rows), found)
}

fn project(id: i64, tenant: i64, name: &str) -> Project {
  Project {
    id,
    tenant,
    name: name.into(),
    lead_id: None,
  }
}

fn issue(project_id: i64, no: i64, tenant: i64) -> Issue {
  Issue {
    project_id,
    no,
    tenant,
    ..Issue::default()
  }
}

fn label(id: i64, name: &str) -> Label {
  Label {
    id,
    name: name.into(),
    span: None,
  }
}

fn user(id: i64, tenant: i64) -> User {
  User {
    id,
    tenant,
    ..User::default()
  }
}

fn key(id: i64, vault_id: Option<i64>, tenant: i64, sealed: bool) -> Key {
  Key {
    id,
    vault_id,
    tenant,
    sealed,
  }
}

// ---- each shape, in both directions

#[test]
fn a_reference_and_its_way_back() {
  let projects = [project(1, 1, "a"), project(2, 1, "b"), project(3, 2, "a")];
  let issues = [
    issue(1, 1, 1),
    issue(1, 2, 1),
    issue(1, 3, 2),
    issue(2, 1, 1),
    // it is hidden, and is none
    issue(3, 1, 1),
    issue(4, 1, 1),
  ];
  let all = Loaded::new().with(&projects).with(&issues);
  let a = || Project::NAME.eq("a".into());
  // the hidden issue is no row of the answer
  let rows: Vec<_> = issues
    .iter()
    .filter(|row| row.tenant == 1)
    .cloned()
    .collect();
  let behind = [Some(true), Some(true), Some(false), None, None];
  one(Issue::PROJECT, a(), &all, &rows, &behind);
  let first = Issue::NO.eq(1);
  many(
    Project::ISSUES,
    first,
    &all,
    &projects[..2],
    &[&[true, false], &[true]],
  )
}

/// A key of two parts, both of which have to meet, and one of which may be null.
#[test]
fn a_reference_of_two_parts_and_its_way_back() {
  let child = |project_id, no, parent_no, tenant| Issue {
    parent_no,
    ..issue(project_id, no, tenant)
  };
  let issues = [
    child(1, 1, None, 1),
    child(1, 2, Some(1), 1),
    child(1, 3, Some(1), 2),
    child(2, 1, Some(1), 1),
    child(2, 2, Some(3), 1),
    child(2, 3, None, 2),
    child(3, 1, Some(9), 1),
  ];
  let all = Loaded::new().with(&issues);
  let rows: Vec<_> = issues
    .iter()
    .filter(|row| row.tenant == 1)
    .cloned()
    .collect();
  let first = || Issue::PARENT_NO.is_null();
  let behind = [None, Some(true), Some(false), None, None];
  one(Issue::PARENT, first(), &all, &rows, &behind);
  let itself = || Issue::PROJECT_ID.eq(2);
  many(
    Issue::PARTS,
    itself(),
    &all,
    &rows,
    &[&[false], &[], &[true], &[], &[]],
  )
}

/// A list gives a row for each element, though two of them have one key. Its way back gives each
/// holder once.
#[test]
fn a_list_of_references_and_its_way_back() {
  let labels = [label(1, "a"), label(2, "b"), label(3, "a")];
  let badge = |id, label_ids: &[i64]| Badge {
    id,
    label_ids: label_ids.into(),
    ..Badge::default()
  };
  let badges = [
    badge(1, &[3, 3]),
    badge(2, &[1, 2, 9, 3, 1]),
    badge(3, &[]),
    badge(4, &[2, 3, 2, 3]),
  ];
  let all = Loaded::new().with(&labels).with(&badges);
  let a = || Label::NAME.eq("a".into());
  let behind: [&[bool]; 4] = [
    &[true, true],
    &[true, false, true, true],
    &[],
    &[false, true, false, true],
  ];
  many(Badge::LABELS, a(), &all, &badges, &behind);
  let low = Badge::ID.lt(3);
  let behind: [&[bool]; 3] = [&[true], &[true, false], &[true, true, false]];
  many(Label::BADGES, low, &all, &labels, &behind)
}

/// Its elements may be null, and the list lies in a guarded row.
#[test]
fn a_null_element_names_nothing() {
  let labels = [label(0, "a"), label(1, "b")];
  let issue = |no, of: &[Option<i64>]| Issue {
    label_ids: of.into(),
    ..issue(1, no, 1)
  };
  let issues = [issue(1, &[None, Some(1), None, Some(0)]), issue(2, &[None])];
  let all = Loaded::new().with(&labels);
  let a = Label::NAME.eq("a".into());
  many(Issue::LABELS, a, &all, &issues, &[&[false, true], &[]])
}

/// Elements of several members, whose reference has two parts: one element meets both.
#[test]
fn a_reference_in_an_element_and_its_way_back() {
  let tied = |no, to: &[(i64, i64)], tenant| Issue {
    ties: to
      .iter()
      .map(|(project_id, no)| Tie {
        key: IssueKey {
          project_id: *project_id,
          no: *no,
        },
        note: None,
      })
      .collect(),
    ..issue(1, no, tenant)
  };
  let issues = [
    tied(1, &[(1, 2), (1, 2), (1, 3)], 1),
    // no element of it is (1, 1): the parts are there, each in another one
    tied(2, &[(1, 9), (9, 1)], 1),
    tied(3, &[(1, 1), (1, 1)], 2),
    tied(4, &[(1, 1), (1, 4), (1, 1)], 1),
  ];
  let all = Loaded::new().with(&issues);
  let rows: Vec<_> = issues
    .iter()
    .filter(|row| row.tenant == 1)
    .cloned()
    .collect();
  let second = || Issue::NO.eq(2);
  let behind: [&[bool]; 3] = [&[true, true], &[], &[false, false, false]];
  many(Issue::TIED, second(), &all, &rows, &behind);
  let last = || Issue::NO.eq(4);
  let behind: [&[bool]; 3] = [&[true], &[false], &[true]];
  many(Issue::TIED_FROM, last(), &all, &rows, &behind)
}

#[test]
fn equal_members_that_may_be_null_to_one() {
  let desk = |owner_id, pass, tenant| Desk {
    owner_id,
    pass,
    tenant,
    ..Desk::default()
  };
  let desks = [desk(1, Some(5), 1), desk(2, None, 1), desk(3, Some(6), 1)];
  let all = Loaded::new().with(&desks);
  let behind = [Some(true), None, Some(false)];
  one(Desk::TWIN, Desk::OWNER_ID.eq(1), &all, &desks, &behind)
}

#[test]
fn a_reference_back_to_one() {
  let desk = |owner_id, tenant, mark| Desk {
    owner_id,
    tenant,
    mark,
    ..Desk::default()
  };
  let desks = [desk(1, 1, 7), desk(2, 2, 7), desk(3, 1, 8)];
  let users = [user(1, 1), user(2, 1), user(3, 1), user(4, 1)];
  let all = Loaded::new().with(&desks);
  let behind = [Some(true), None, Some(false), None];
  one(User::DESK, Desk::MARK.eq(7), &all, &users, &behind)
}

/// A reference that lies in a composite, one that may be null: each place has its own way back.
#[test]
fn a_reference_in_a_composite_and_its_way_back() {
  let place = |keeper_id| Place {
    keeper_id,
    ..Place::default()
  };
  let user = |id, tenant, home, work: Option<Option<i64>>| User {
    home: place(home),
    work: work.map(place),
    ..user(id, tenant)
  };
  let users = [
    user(1, 1, Some(2), None),
    user(2, 1, None, Some(Some(1))),
    user(3, 2, Some(2), Some(Some(2))),
    user(4, 1, Some(2), Some(None)),
    user(5, 1, Some(3), Some(Some(3))),
  ];
  let all = Loaded::new().with(&users);
  let rows: Vec<_> = users
    .iter()
    .filter(|row| row.tenant == 1)
    .cloned()
    .collect();
  let second = || User::ID.eq(2);
  let behind = [Some(true), None, Some(true), None];
  one(User::HOME.to(Place::KEEPER), second(), &all, &rows, &behind);
  let behind = [None, Some(false), None, None];
  one(User::WORK.to(Place::KEEPER), second(), &all, &rows, &behind);
  let behind: [&[bool]; 4] = [&[], &[false, false], &[], &[]];
  many(User::KEEPS, second(), &all, &rows, &behind);
  let behind: [&[bool]; 4] = [&[true], &[], &[], &[]];
  many(User::WORKED_BY, second(), &all, &rows, &behind)
}

/// Many rows behind one key, and none behind a null.
#[test]
fn equal_members() {
  let issue = |no, title: Option<&str>| Issue {
    title: title.map(String::from),
    ..issue(1, no, 1)
  };
  let issues = [issue(1, Some("a")), issue(2, None), issue(3, Some("c"))];
  let labels = [label(1, "a"), label(2, "a"), label(3, "b"), label(4, "a")];
  let all = Loaded::new().with(&labels);
  let first = Label::ID.eq(1);
  many(
    Issue::NAMED,
    first,
    &all,
    &issues,
    &[&[true, false, false], &[], &[]],
  )
}

/// Of two composites each part is compared, and a null in one of them meets nothing.
#[test]
fn whole_composites() {
  let label = |id, span: Option<(Option<i64>, i64)>| Label {
    span: span.map(|(from, to)| Span { from, to }),
    ..label(id, "")
  };
  let labels = [
    label(1, Some((Some(1), 2))),
    label(2, Some((Some(1), 2))),
    label(3, Some((Some(1), 3))),
    label(4, Some((None, 2))),
    label(5, None),
  ];
  let all = Loaded::new().with(&labels);
  let behind: [&[bool]; 5] = [&[true, false], &[true, false], &[false], &[], &[]];
  many(Label::SPANS, Label::ID.eq(1), &all, &labels, &behind)
}

/// Two states that nobody knows have one placeholder, and are not equal for that.
#[test]
fn a_value_without_a_stored_form_meets_nothing() {
  let note = |start, state| Note {
    state,
    shift: Shift { start, end: 0 },
    ..Note::default()
  };
  let notes = [
    note(1, State::Other(7)),
    note(2, State::Other(7)),
    note(3, State::Done),
    note(4, State::Done),
  ];
  let all = Loaded::new().with(&notes);
  let behind: [&[bool]; 4] = [&[], &[], &[true, false], &[true, false]];
  many(Note::ALIKE, Note::FROM.eq(3), &all, &notes, &behind)
}

// ---- how many rows there are

/// Whoever loads them has broken the relation's word, and each of the two is asked.
#[test]
fn two_rows_behind_a_relation_to_one() {
  let two = ["a", "b"].map(|name| project(1, 1, name));
  let turned = [two[1].clone(), two[0].clone()];
  let rows = [issue(1, 1, 1)];
  let a = || Project::NAME.eq("a".into());
  for two in [&two, &turned] {
    let all = Loaded::new().with(two);
    let says = |filter| seen(filter, &all, &rows)[0];
    assert!(says(Issue::PROJECT.is(a())) && says(!Issue::PROJECT.is(a())));
    assert!(says(Issue::PROJECT.is_found()) && !says(!Issue::PROJECT.is_found()));
    assert!(!says(Issue::PROJECT.is(Project::NAME.eq("c".into()))))
  }
}

#[test]
fn a_row_that_is_given_twice_counts_twice() {
  let labels = [label(1, "a")];
  let badges = [Badge {
    id: 1,
    label_ids: vec![1, 1],
    ..Badge::default()
  }];
  let all = Loaded::new().with(&labels).with(&labels);
  let all = all.with(&badges).with(&badges);
  assert_eq!(open(Badge::LABELS.count().eq(4), &all, &badges), [true]);
  // each time it is one holder
  assert_eq!(open(Label::BADGES.count().eq(2), &all, &labels), [true])
}

// ---- what may be seen

#[test]
fn several_hops_ask_each_guard() {
  let lead = |id, tenant, lead_id| Project {
    lead_id: Some(lead_id),
    ..project(id, tenant, "")
  };
  let projects = [lead(1, 1, 1), lead(2, 1, 2), lead(3, 2, 1)];
  let users = [user(1, 1), user(2, 2)];
  let issues = [
    issue(1, 1, 1),
    issue(2, 1, 1),
    issue(3, 1, 1),
    issue(1, 2, 2),
  ];
  let all = Loaded::new().with(&projects).with(&users).with(&issues);
  let found = || Issue::PROJECT.is(Project::LEAD.is_found());
  assert_eq!(seen(found(), &all, &issues), [true, false, false, false]);
  assert_eq!(seen(!found(), &all, &issues), [false, true, false, false]);
  // each of the two links to one entity, and a sign around them
  let twice = || User::LEADS.any(Project::ISSUES.any(Issue::PROJECT.is(Project::LEAD.is_found())));
  assert_eq!(seen(twice(), &all, &users), [true, false]);
  assert_eq!(seen(!twice(), &all, &users), [false, false]);
  let count = User::LEADS.count().eq(1);
  assert_eq!(seen(count, &all, &users), [true, false])
}

/// Two relations lead to one entity, and both to a row that is hidden.
#[test]
fn each_relation_to_an_entity_passes_its_guard() {
  let users = [
    User {
      home: Place {
        keeper_id: Some(2),
        ..Place::default()
      },
      work: Some(Place {
        keeper_id: Some(2),
        ..Place::default()
      }),
      ..user(1, 1)
    },
    user(2, 2),
  ];
  let all = Loaded::new().with(&users);
  let home = || User::HOME.to(Place::KEEPER).is_found();
  let work = || User::WORK.to(Place::KEEPER).is_found();
  for filter in [home().or(work()), work().or(home())] {
    assert_eq!(seen(filter, &all, &users), [false, false])
  }
}

/// They lead to one entity, and are not one relation.
#[test]
fn each_relation_to_an_entity_finds_its_own_rows() {
  let users = [
    User {
      home: Place {
        keeper_id: Some(2),
        ..Place::default()
      },
      ..user(1, 1)
    },
    user(2, 1),
  ];
  let all = Loaded::new().with(&users);
  let home = || User::HOME.to(Place::KEEPER).is_found();
  let work = || User::WORK.to(Place::KEEPER).is_found();
  assert_eq!(seen(home().and(!work()), &all, &users), [true, false]);
  assert_eq!(seen(work().or(!home()), &all, &users), [false, true])
}

/// Each says by another member whose a row is.
mod shops {
  use crate::{fixture::entities::*, guard::*, path::*, *};

  members!(Shop: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
    1 TENANT tenant: i64 => i64, Never;
  } [Shop::TAGS, Shop::LOTS, Shop::STALLS]);
  members!(Tag: Ready {
    0 ID id: i64 => i64, Never;
  } []);
  members!(Lot: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
    1 SHOP shop: i64 => i64, Never;
    2 TENANT tenant: i64 => i64, Never;
  } []);
  members!(Stall: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
    1 TENANT tenant: i64 => i64, Never;
    2 SHOP shop: i64 => i64, Never;
  } []);
  keyed!(Shop, i64, (ID: i64));
  keyed!(Tag, i64, (ID: i64));
  keyed!(Lot, i64, (ID: i64));
  keyed!(Stall, i64, (ID: i64));
  by_tenant!(Shop Lot Stall);

  impl Shop {
    pub(crate) const TAGS: Link<Shop, Tag, Many> =
      Link::join(0, "tags", &[pair(Shop::ID, Tag::ID)]);
    pub(crate) const LOTS: Link<Shop, Lot, Many> =
      Link::join(1, "lots", &[pair(Shop::ID, Lot::SHOP)]);
    pub(crate) const STALLS: Link<Shop, Stall, Many> =
      Link::join(2, "stalls", &[pair(Shop::ID, Stall::SHOP)]);
  }
}

/// Whatever is passed before it, with a guard or without one.
#[test]
fn each_entity_has_the_guard_of_its_own() {
  use shops::*;
  // the viewer sees the shop, its lot and its second stall. The lot by a stall's guard is hidden, and
  // so is that stall by a lot's
  let shops = [Shop { id: 5, tenant: 1 }];
  let lot = |id, tenant| Lot {
    id,
    shop: 5,
    tenant,
  };
  let stall = |id, tenant| Stall {
    id,
    tenant,
    shop: 5,
  };
  let (tags, lots) = ([Tag { id: 5 }], [lot(1, 1), lot(2, 2)]);
  let stalls = [stall(1, 2), stall(2, 1)];
  let all = Loaded::new().with(&tags).with(&lots).with(&stalls);
  let tag = || Shop::TAGS.count().eq(1);
  let lot = || Shop::LOTS.any(Lot::ID.eq(1)).and(Shop::LOTS.count().eq(1));
  let stall = || {
    let second = Shop::STALLS.any(Stall::ID.eq(2));
    second.and(Shop::STALLS.count().eq(1))
  };
  for filter in [
    tag().and(lot()).and(stall()),
    tag().and(stall()).and(lot()),
    lot().and(tag()).and(stall()),
    stall().and(tag()).and(lot()),
  ] {
    assert_eq!(seen(filter, &all, &shops), [true])
  }
}

/// A guard reads rows that its viewer does not see, and the question does not.
#[test]
fn a_guard_reads_rows_as_they_are() {
  let vaults = [1, 2, 3].map(|id| Vault { id });
  let keys = [
    // it is sealed and another's, so the first vault is hidden, though the viewer does not see why
    key(1, Some(1), 2, true),
    key(2, Some(1), 1, false),
    // another's too, but open: the second is seen, and this key is not
    key(3, Some(2), 2, false),
    key(4, Some(2), 1, true),
  ];
  let all = Loaded::new().with(&keys).with(&vaults);
  assert_eq!(seen(Filter::always(), &all, &vaults), [false, true, true]);
  // one relation in the guard and in the filter: each finds its own rows
  let count = |n| seen(Vault::KEYS.count().eq(n), &all, &vaults);
  assert_eq!(count(1), [false, true, false]);
  assert_eq!(count(0), [false, false, true]);
  assert_eq!(count(2), [false; 3]);
  let foreign = Vault::KEYS.any(Key::TENANT.eq(2));
  assert_eq!(seen(foreign, &all, &vaults), [false; 3]);
  // and from the other side, where the guard of the vault asks for the keys
  let found = seen(Key::VAULT.is_found(), &all, &keys);
  assert_eq!(found, [false, false, false, true])
}

/// The server's own condition is held to the same.
#[test]
fn a_scope_reads_what_may_be_seen() {
  let vaults = [Vault { id: 2 }];
  let keys = [key(3, Some(2), 2, false), key(4, Some(2), 1, true)];
  let all = Loaded::new().with(&keys).with(&vaults);
  let query = Gate::trusted(&Settings::new()).check(Filter::<Vault>::always());
  let query = query.unwrap().guard(&viewer()).unwrap();
  let one = query.clone().narrow(Vault::KEYS.count().eq(1)).unwrap();
  let two = query.narrow(Vault::KEYS.count().eq(2)).unwrap();
  assert!(one.matcher_with(&all).unwrap().matches(&vaults[0]));
  assert!(!two.matcher_with(&all).unwrap().matches(&vaults[0]))
}

// ---- what is refused

/// Wherever a relation stands, the entity behind it needs its guard before a row is read, and whether
/// its rows are at hand or not.
#[test]
fn a_guard_that_was_left_out_is_refused() {
  let named = || Project::NAME.eq("a".into());
  let lead = || Issue::PROJECT.is(Project::LEAD.is(User::ID.eq(1)));
  let tied = Issue::TIES.any(Tie::ISSUE.is(Issue::PROJECT.is(named())));
  let ordered = || {
    let order = [Issue::PROJECT.then(Project::NAME).asc()];
    Request::<Issue>::list().order(order)
  };
  let always = Filter::always;
  let plain = |filter| Request::<Issue>::from(filter);
  let (of_issue, of_project) = (Meta::of::<Issue>(), Meta::of::<Project>());
  let cases = [
    ("the row's own", plain(Issue::NO.eq(1)), always(), of_issue),
    (
      "a filter's",
      plain(Issue::PROJECT.is(named())),
      always(),
      of_project,
    ),
    (
      "a scope's",
      plain(always()),
      Issue::PROJECT.is(named()),
      of_project,
    ),
    ("in a collection", plain(tied), always(), of_project),
    ("two hops deep", plain(lead()), always(), Meta::of::<User>()),
    ("on the way there", plain(lead()), always(), of_project),
    ("an order's", ordered(), always(), of_project),
  ];
  let reads = AtomicUsize::new(0);
  let issues = [Counted(issue(1, 1, 1), &reads)];
  let projects = [Counted(project(1, 1, "a"), &reads)];
  let users = [Counted(user(1, 1), &reads)];
  let all = Loaded::new().with(&issues).with(&projects).with(&users);
  let gate = Settings::new();
  for (what, asked, more, of) in cases {
    let asked = asked.into_asked().unwrap();
    let mut plan = Plan::check(asked, &Gate::trusted(&gate)).unwrap().0;
    let by = MadeFrom::Context(viewer());
    let more = more.into_raw().into_made().unwrap();
    plan.fill(by.erased()).unwrap();
    plan.narrow(more, by.erased()).unwrap();
    let whole = Matcher::<Issue>::new(&plan, &all).map(drop);
    assert!(!matches!(whole, Err(Rejection::NoGuard(_))), "{what}");
    let plan = without(plan, of);
    reads.store(0, Relaxed);
    for loaded in [&all, &Loaded::new()] {
      let why = Matcher::<Issue>::new(&plan, loaded).map(drop);
      assert_eq!(
        why,
        Err(Rejection::NoGuard(NoGuardRejection::new(of))),
        "{what}"
      )
    }
    assert_eq!(reads.load(Relaxed), 0, "{what}")
  }
}

/// With its path, one in a guard too. An empty slice is an answer.
#[test]
fn rows_that_were_not_given_are_asked_for() {
  let (projects, users) = ([project(1, 1, "a")], [user(1, 1)]);
  let gate = Settings::new();
  let why = |filter: Filter<Issue>, loaded: &Loaded<'_>| {
    let query = Gate::trusted(&gate).check(filter).unwrap();
    let query = query.guard(&viewer()).unwrap();
    query
      .matcher_with(loaded)
      .map(drop)
      .map_err(|why| format!("{why}"))
  };
  let lead = || Issue::PROJECT.is(Project::LEAD.is_found());
  let needs = |why: Result<(), String>, path: &str| {
    let why = why.unwrap_err();
    assert!(why.contains(path), "{why}")
  };
  needs(why(lead(), &Loaded::new()), "Issue.project");
  needs(why(lead(), &Loaded::new().with(&projects)), "Project.lead");
  needs(why(lead(), &Loaded::new().with(&users)), "Issue.project");
  assert_eq!(
    why(lead(), &Loaded::new().with(&projects).with(&users)),
    Ok(())
  );
  let none = Loaded::new().with::<Project>(&[]).with::<User>(&[]);
  assert_eq!(why(lead(), &none), Ok(()));
  // the rows that are asked about are not taken for those behind a relation to their own entity
  needs(why(Issue::PARENT.is_found(), &none), "Issue.parent");

  // a guard's own, whether the question passes it or its entity
  let memo = Gate::trusted(&gate).check(Memo::ID.eq(1)).unwrap();
  let memo = memo.guard(&viewer()).unwrap();
  let field = FieldPath::new(Meta::of::<Memo>(), Memo::PROJECT.at());
  let needs = Rejection::NeedsRows(NeedsRowsRejection::new(field));
  assert_eq!(memo.matcher().map(drop), Err(needs));
  assert!(memo.matcher_with(&none).is_ok());
  let key = Gate::trusted(&gate).check(Key::VAULT.is_found()).unwrap();
  let key = key.guard(&viewer()).unwrap();
  let vaults = [Vault { id: 1 }];
  let field = FieldPath::new(Meta::of::<Vault>(), Vault::KEYS.at());
  let needs = Rejection::NeedsRows(NeedsRowsRejection::new(field));
  let why = key.matcher_with(&Loaded::new().with(&vaults)).map(drop);
  assert_eq!(why, Err(needs))
}

/// It would send the caller for rows that are there.
#[test]
fn an_order_through_a_relation_is_not_there_yet() {
  let projects = [project(1, 1, "a")];
  let list = Request::<Issue>::list().order([Issue::PROJECT.then(Project::NAME).asc()]);
  let query = Gate::trusted(&Settings::new()).check(list).unwrap();
  let query = query.guard(&viewer()).unwrap();
  assert!(matches!(
    query.matcher().map(drop),
    Err(Rejection::NeedsRows(_))
  ));
  let why = query.matcher_with(&Loaded::new().with(&projects)).map(drop);
  assert!(matches!(why, Err(Rejection::NotYet(_))), "{why:?}")
}

/// Whether a whole has a path that is too long is the metadata's word, and no row is read for it.
#[test]
fn a_whole_without_an_end_is_refused() {
  let reads = AtomicUsize::new(0);
  for notes in [vec![], vec![Counted(Note::default(), &reads)]] {
    let all = Loaded::new().with(&notes);
    for filter in [Note::AS_DEEP.is_empty(), !Note::AS_DEEP.is_empty()] {
      // beside one that could be read first
      let filter = Note::ALIKE.is_empty().and(filter);
      let plan = trusted::<Note>(filter).unwrap();
      let why = Matcher::<Note>::new(&plan, &all).map(drop);
      assert_eq!(why, Err(Rejection::over(Limit::Steps)))
    }
  }
  assert_eq!(reads.load(Relaxed), 0)
}

// ---- rows that break their word

/// A label whose key is another number each time, or a text, and whose name changes too.
struct Fickle(AtomicUsize);

const NAMES: [&str; 3] = ["a", "b", "c"];

impl Row for Fickle {
  type Of = Label;

  fn cell(&self, member: u16) -> Cell<'_> {
    let n = self.0.fetch_add(7, Relaxed);
    match (member, n % 5) {
      (1, _) => Cell::Value(ValueRef::Text(NAMES[n % 3])),
      (0, 4) => Cell::Value(ValueRef::Text("4")),
      (0, 3) => Cell::Null,
      (0, n) => Cell::Value(Number::int(n as i128).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

/// A badge whose elements go on after they were told to stop, and are of any kind.
struct Stubborn(AtomicUsize);

impl Row for Stubborn {
  type Of = Badge;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Value(ValueRef::Text("1"))
  }

  fn each(&self, _: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    for _ in 0..9 {
      f(match self.0.fetch_add(1, Relaxed) % 4 {
        0 => Cell::Null,
        1 => Cell::Value(ValueRef::Text("1")),
        n => Cell::Value(Number::int(n as i128).into()),
      });
    }
    Some(self.0.load(Relaxed).is_multiple_of(2))
  }
}

/// Some answer, and no panic.
#[test]
fn rows_that_change_have_some_answer() {
  let labels: Vec<_> = (0..50).map(|n| Fickle(AtomicUsize::new(n))).collect();
  let badges: Vec<_> = (0..50).map(|n| Stubborn(AtomicUsize::new(n))).collect();
  let all = Loaded::new().with(&labels).with(&badges);
  let p = || Label::ALIKE.any(Label::SAME.count().gt(1));
  for filter in [p(), !p(), Label::BADGES.any(Badge::LABELS.any(p()))] {
    let plan = trusted::<Label>(filter).unwrap();
    let of = Matcher::<Label>::new(&plan, &all).unwrap();
    labels.iter().for_each(|row| {
      of.matches(row);
    })
  }
  for filter in [Badge::LABELS.any(p()), Badge::LABELS.all(p())] {
    let plan = trusted::<Badge>(filter).unwrap();
    let of = Matcher::<Badge>::new(&plan, &all).unwrap();
    badges.iter().for_each(|row| {
      of.matches(row);
    })
  }
}

/// A text where a number belongs meets nothing, not even the same text on the other side.
#[test]
fn a_value_of_another_kind_is_behind_nothing() {
  struct Text(&'static str);

  impl Row for Text {
    type Of = Label;

    fn cell(&self, _: u16) -> Cell<'_> {
      Cell::Value(ValueRef::Text(self.0))
    }

    fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
      None
    }
  }

  let rows = ["1", "1"].map(Text);
  let all = Loaded::new().with(&rows);
  let count = |link: Link<Label, Label, Many>| {
    let plan = trusted::<Label>(link.count().eq(0)).unwrap();
    Matcher::<Label>::new(&plan, &all)
      .unwrap()
      .matches(&rows[0])
  };
  assert!(count(Label::SAME) && !count(Label::ALIKE))
}

/// It says of the relations in it what a plan does, and shows no value of a row.
#[test]
fn it_shows_no_row() {
  let labels = [label(12345, "hidden")];
  let plan = trusted::<Label>(Label::ALIKE.is_empty()).unwrap();
  let all = Loaded::new().with(&labels);
  let of = Matcher::<Label>::new(&plan, &all).unwrap();
  let said = format!("{of:?}");
  assert!(said.contains("Related") && !said.contains("hidden") && !said.contains("12345"))
}

// ---- rows and paths by hand that break their word

mod shelves {
  use crate::{fixture::entities::*, guard::*, path::*, *};
  use std::vec::Vec;

  // it is hidden where one of its labels is `secret`
  members!(Doc: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
    1 LABEL_IDS label_ids: Vec<i64> => List<i64>, Never;
  } [Doc::LABELS]);
  // it is seen where one of its labels is `open`
  members!(Folder: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
    1 LABEL_IDS label_ids: Vec<i64> => List<i64>, Never;
  } [Folder::LABELS]);
  // it is seen where its doc exists
  members!(Shelf: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
    1 DOC_ID doc_id: i64 => i64, Never;
  } [Shelf::DOC]);
  keyed!(Doc, i64, (ID: i64));
  keyed!(Folder, i64, (ID: i64));
  keyed!(Shelf, i64, (ID: i64));

  impl Doc {
    pub(crate) const LABELS: Link<Doc, Label, Many> = Link::references(
      0,
      "labels",
      Doc::LABEL_IDS,
      &[pair(Doc::LABEL_IDS.item(), Label::ID)],
    );
  }

  impl Folder {
    pub(crate) const LABELS: Link<Folder, Label, Many> = Link::references(
      0,
      "labels",
      Folder::LABEL_IDS,
      &[pair(Folder::LABEL_IDS.item(), Label::ID)],
    );
  }

  impl Shelf {
    pub(crate) const DOC: Link<Shelf, Doc, One> =
      Link::reference(0, "doc", &[pair(Shelf::DOC_ID, Doc::ID)]);
  }

  impl Guarded for Doc {
    type By = Viewer;

    fn guard(_: &Viewer) -> Filter<Self> {
      Doc::LABELS.none(Label::NAME.eq("secret".into()))
    }
  }

  impl Guarded for Folder {
    type By = Viewer;

    fn guard(_: &Viewer) -> Filter<Self> {
      Folder::LABELS.any(Label::NAME.eq("open".into()))
    }
  }

  impl Guarded for Shelf {
    type By = Viewer;

    fn guard(_: &Viewer) -> Filter<Self> {
      Shelf::DOC.is_found()
    }
  }
}

/// Whether the viewer gets that row, which may be one by hand.
fn gets<E>(filter: Filter<E>, loaded: &Loaded<'_>, row: &impl Row<Of = E>) -> bool
where
  E: Entity<Guarding = crate::guard::NeedsGuard<Viewer>>,
{
  let query = Gate::trusted(&Settings::new()).check(filter).unwrap();
  let query = query.guard(&viewer()).unwrap();
  query.matcher_with(loaded).unwrap().matches(row)
}

#[test]
fn no_loop_opens_a_guard() {
  use shelves::*;
  let labels = [label(1, "secret"), label(2, "open"), label(3, "c")];
  let shelf = Shelf { id: 1, doc_id: 1 };
  for how in Loop::ALL {
    for (ids, hidden) in [(&[1, 2][..], true), (&[2, 3], false)] {
      let docs = [Listed::<Doc>::new(ids, how)];
      let all = Loaded::new().with(&labels).with(&docs);
      assert_eq!(gets(Filter::always(), &all, &docs[0]), !hidden, "{how:?}");
      let behind = gets(Shelf::DOC.is_found(), &all, &shelf);
      assert_eq!(behind, !hidden, "{how:?}")
    }
    for (ids, seen) in [(&[1, 2][..], true), (&[1, 3], false), (&[], false)] {
      let all = Loaded::new().with(&labels);
      let folder = Listed::<Folder>::new(ids, how);
      assert_eq!(gets(Filter::always(), &all, &folder), seen, "{how:?}")
    }
  }
}

#[test]
fn a_question_goes_by_the_elements_and_not_by_the_loop() {
  let labels = [label(1, "a"), label(2, "b"), label(3, "c")];
  let a = || Label::NAME.eq("a".into());
  for how in Loop::ALL {
    let badges = [Listed::<Badge>::new(&[1, 2, 1], how)];
    let all = Loaded::new().with(&labels).with(&badges);
    let near = |filter: Filter<Badge>| {
      let plan = trusted::<Badge>(filter).unwrap();
      let of = Matcher::<Badge>::new(&plan, &all).unwrap();
      of.matches(&badges[0])
    };
    for holds in [
      Badge::LABELS.any(a()),
      !Badge::LABELS.none(a()),
      !Badge::LABELS.all(a()),
      !Badge::LABELS.is_empty(),
      Badge::LABELS.count().eq(3),
      Badge::LABEL_IDS.has(2),
      !Badge::LABEL_IDS.is_empty(),
    ] {
      assert!(near(holds.clone()), "{how:?} {holds:?}");
      assert!(!near(!holds.clone()), "{how:?} not {holds:?}")
    }
    let far = |filter: Filter<Label>| open(filter, &all, &labels);
    let any = far(Label::BADGES.any(Badge::ID.eq(1)));
    assert_eq!(any, [true, true, false], "{how:?}");
    let one = far(Label::BADGES.count().eq(1));
    assert_eq!(one, [true, true, false], "{how:?}");
    let none = far(Label::BADGES.is_empty());
    assert_eq!(none, [false, false, true], "{how:?}")
  }
}

/// The metadata know it, so no row is read for it, and none makes it panic.
#[test]
fn a_relation_whose_sides_differ_is_refused() {
  use crate::fixture::entities::odd::*;
  fn refused<S: Entity, T: Entity>(link: Link<S, T, Many>, all: &Loaded<'_>) {
    for filter in [link.count().gt(0), link.is_empty()] {
      let plan = trusted::<S>(filter).unwrap();
      let why = Matcher::<S>::new(&plan, all).map(drop);
      let field = FieldPath::new(Meta::of::<S>(), link.at());
      let unpaired = Rejection::Unpaired(UnpairedRejection::new(field));
      assert_eq!(why, Err(unpaired))
    }
  }
  let reads = AtomicUsize::new(0);
  let odd = |id| {
    let name = String::new();
    let ids = vec![id];
    Counted(
      Odd {
        id,
        at: id,
        name,
        ids,
        ..Odd::default()
      },
      &reads,
    )
  };
  let near = |id| Counted(Near { id, span: None }, &reads);
  let (odds, nears) = ([odd(1), odd(2)], [near(1), near(2)]);
  for n in 0..3 {
    let all = Loaded::new().with(&odds[..n]).with(&nears[..n]);
    refused(Near::MORE, &all);
    refused(Near::OTHER, &all);
    refused(Near::NOWHERE, &all);
    refused(Near::ALIKE, &all);
    refused(Near::IN_LIST, &all);
    refused(Odd::FEWER, &all);
    refused(Odd::LISTED, &all);
    refused(Odd::PASSED, &all);
    refused(Odd::HIDDEN, &all);
    refused(Odd::HIDES, &all)
  }
  assert_eq!(reads.load(Relaxed), 0);
  let fault = crate::check_row(&nears[0].0).unwrap_err().fault();
  assert_eq!(fault, crate::RowFault::Pair)
}

/// Each guard names rows by a list as if it were one value, so nothing would stand behind its relation.
mod cases {
  use crate::{fixture::entities::*, guard::*, path::*, *};
  use std::vec::Vec;

  // it is hidden where one of its labels is `secret`
  members!(Case: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
    1 LABEL_IDS label_ids: Vec<i64> => List<i64>, Never;
  } [Case::LABELS]);
  // it is hidden where the first case names it
  members!(Mark: NeedsGuard<Viewer> {
    0 ID id: i64 => i64, Never;
  } [Mark::CASES]);
  keyed!(Case, i64, (ID: i64));
  keyed!(Mark, i64, (ID: i64));

  const ONE: Path<Case, i64> = Path::new(1);

  impl Case {
    pub(crate) const LABELS: Link<Case, Label, Many> =
      Link::join(0, "labels", &[pair(ONE, Label::ID)]);
  }

  impl Mark {
    pub(crate) const CASES: Link<Mark, Case, Many> = Link::join(0, "cases", &[pair(Mark::ID, ONE)]);
  }

  impl Guarded for Case {
    type By = Viewer;

    fn guard(_: &Viewer) -> Filter<Self> {
      Case::LABELS.none(Label::NAME.eq("secret".into()))
    }
  }

  impl Guarded for Mark {
    type By = Viewer;

    fn guard(_: &Viewer) -> Filter<Self> {
      Mark::CASES.none(Case::ID.eq(1))
    }
  }
}

/// No matcher says of a row that it may be seen.
#[test]
fn a_guard_by_sides_that_differ_shows_no_row() {
  use cases::*;
  /// Which of these rows are shown, or why there is no matcher.
  fn shown<E>(loaded: &Loaded<'_>, rows: &[E]) -> Result<Vec<bool>, Rejection>
  where
    E: Entity<Guarding = crate::guard::NeedsGuard<Viewer>> + Row<Of = E>,
  {
    let query = Gate::trusted(&Settings::new()).check(Filter::<E>::always())?;
    let query = query.guard(&viewer())?;
    let of = query.matcher_with(loaded)?;
    Ok(rows.iter().map(|row| of.matches(row)).collect())
  }
  let unpaired = |of, at| {
    let field = FieldPath::new(of, at);
    Err(Rejection::Unpaired(UnpairedRejection::new(field)))
  };
  let labels = [label(1, "secret")];
  let cases = [Case {
    id: 1,
    label_ids: vec![1],
  }];
  let all = Loaded::new().with(&labels).with(&cases);
  let why = unpaired(Meta::of::<Case>(), Case::LABELS.at());
  assert_eq!(shown(&all, &cases), why);
  let why = unpaired(Meta::of::<Mark>(), Mark::CASES.at());
  assert_eq!(shown(&all, &[Mark { id: 1 }]), why)
}

// ---- what a matcher keeps

/// The rows that only the guards behind it have read are not kept for its own.
#[test]
fn the_guards_of_others_leave_nothing() {
  use shelves::*;
  let labels = [label(1, "secret"), label(2, "open")];
  let docs = [(1, 1), (2, 2)].map(|(id, label)| Doc {
    id,
    label_ids: vec![label],
  });
  let all = Loaded::new().with(&labels).with(&docs);
  let query = Gate::trusted(&Settings::new()).check(Shelf::DOC.is_found());
  let query = query.unwrap().guard(&viewer()).unwrap();
  let of = query.matcher_with(&all).unwrap();
  // the shelf's guard asks for docs, and the doc's for labels
  assert_eq!((of.guard.trees.len(), of.guard.indexes.len()), (1, 1));
  let shelves = [1, 2, 3].map(|doc_id| Shelf { id: doc_id, doc_id });
  let said = shelves.each_ref().map(|row| of.matches(row));
  assert_eq!(said, [false, true, false]);

  let (keys, vaults) = ([key(1, Some(1), 1, false)], [Vault { id: 1 }]);
  let all = Loaded::new().with(&keys).with(&vaults);
  let query = Gate::trusted(&Settings::new()).check(Key::VAULT.is_found());
  let query = query.unwrap().guard(&viewer()).unwrap();
  let of = query.matcher_with(&all).unwrap();
  assert_eq!((of.guard.trees.len(), of.guard.indexes.len()), (1, 0));
  assert!(of.matches(&keys[0]))
}

/// Whether it may be seen is asked once, and what it holds each time.
#[test]
fn a_row_that_changes_keeps_what_its_guard_said() {
  struct Moves(AtomicUsize);

  impl Row for Moves {
    type Of = Project;

    fn cell(&self, member: u16) -> Cell<'_> {
      let now = self.0.load(Relaxed);
      match member {
        0 => Cell::Value(Number::int(1).into()),
        1 => Cell::Value(Number::int(now as i128).into()),
        2 => Cell::Value(ValueRef::Text(["", "a", "b"][now])),
        _ => Cell::Null,
      }
    }

    fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
      None
    }
  }

  let projects = [Moves(AtomicUsize::new(1))];
  let row = issue(1, 1, 1);
  let all = Loaded::new().with(&projects);
  let query = Gate::trusted(&Settings::new());
  let query = query.check(Issue::PROJECT.is(Project::NAME.eq("b".into())));
  let query = query.unwrap().guard(&viewer()).unwrap();
  let of = query.matcher_with(&all).unwrap();
  assert!(!of.matches(&row));
  projects[0].0.store(2, Relaxed);
  assert!(of.matches(&row));
  assert!(!query.matcher_with(&all).unwrap().matches(&row))
}
