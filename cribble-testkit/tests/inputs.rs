//! What a client sends, as a service takes it in: in structs of its own, and out of a message that
//! no struct is built of.
//!
//! case_a_member_that_can_be_null: E0277, "does not hold the operators of this member", at "title) // no twin"
//! case_a_member_that_is_never_null: E0277, "this member is never null", at "name) // a twin"
//! case_operands_of_another_type: E0277, "this operand cannot be borrowed for `i64`", at "no) // of texts"
//! case_a_search_in_a_number: E0277, "this type's operators do not include text search", at "no) // a search"
//! case_a_range_without_an_order: E0277, "this type's operators do not include an order", at "done) // a range"
//! case_an_input_of_another_entity: E0271, "type mismatch resolving", at "owner) // an issue"
//! case_many_for_one: E0277, "does not hold the operators of this member", at "owner) // of many"
//! case_a_member_of_another_entity: E0277, "this does not lead from `User`", at "Issue::NO, no) // of an issue"
//! case_a_codec_that_lends_nothing: E0277, "this operand cannot be borrowed for `Upper`", at "name) // no value"
//! case_a_composite_by_another_filter: E0271, "type mismatch resolving", at "place) // a user"
//! case_elements_that_can_be_null: E0277, "this member is never null", at "tags) // of nulls"
//! case_a_scalar_by_a_filter: E0277, "does not hold the operators of this member", at "name) // no composite"
//! case_a_group_of_others: E0271, "type mismatch resolving", at "and) // of issues"
//! case_an_option_for_a_presence: E0308, "mismatched types", at "no) // an option"
//! case_a_composite_without_a_filter: E0277, "a composite has one if `impl Filterable for ..` names it", at "InputFor<Spot>); // no filter"
//! case_a_collection_without_a_filter: E0277, "a composite has one if `impl Filterable for ..` names it", at "InputFor<Vec<Spot>>); // no filter"
//! case_a_list_of_lists: E0277, "does not say how a row lends it", at "InputFor<Vec<Vec<i64>>>); // of lists"
//! case_borrows_inner_generic_input_for: E0277, "this operand cannot be borrowed for `i64`", at "InputFor<Tagged<i64>>); // borrows inner"
#![allow(dead_code, unexpected_cfgs)]

use cribble::{
  Ask, FilterInput, Filterable, Gate, InputFor, Limit, Limits, Path, Rejection, Request, Settings,
  SortKey, Sortable,
  input::{
    Direction, Each, Items, Nulls, Ordered, OrderedOrNull, Presence, Textual, TextualOrNull, To,
  },
  path::{Maybe, NullState},
  read::Reader,
};
use packvec::Utf8Bytes;
use std::alloc::{Allocator, Global};

#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
struct Code(String);

/// Its names have no order that means anything.
#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
enum State {
  Open,
  Done,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, backref(issues = Issue::OWNER))]
struct User {
  #[cribble(key)]
  id: i64,
  name: String,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
#[cribble(ops = equal)]
struct Place {
  city: String,
  floor: Option<i64>,
}

/// Nobody says what a client may ask of it.
#[derive(Clone, Debug, PartialEq, cribble::Composite)]
struct Spot {
  row: i64,
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Issue {
  #[cribble(key)]
  no: i64,
  #[cribble(client_nulls, max = 200)]
  title: Option<String>,
  name: String,
  code: Code,
  tags: Vec<String>,
  place: Option<Place>,
  places: Vec<Place>,
  spot: Spot,
  #[cribble(ref(owner = User))]
  owner_id: i64,
}

/// What a client may ask of an issue.
#[derive(Default)]
struct IssueFilter {
  and: Presence<Vec<IssueFilter>>,
  or: Presence<Vec<IssueFilter>>,
  not: Presence<Box<IssueFilter>>,
  no: Presence<Ordered<i64>>,
  title: Presence<InputFor<Option<String>>>,
  tags: Presence<InputFor<Vec<String>>>,
  place: Presence<InputFor<Option<Place>>>,
  places: Presence<InputFor<Vec<Place>>>,
  owner: Presence<Box<To<<User as Filterable>::Filter>>>,
}

impl FilterInput for IssueFilter {
  type Of = Issue;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
    r.and(&self.and);
    r.or(&self.or);
    r.not(&self.not);
    r.member(Issue::NO, &self.no);
    r.member(Issue::TITLE, &self.title);
    r.member(Issue::TAGS, &self.tags);
    r.member(Issue::PLACE, &self.place);
    r.member(Issue::PLACES, &self.places);
    r.member(Issue::OWNER, &self.owner)
  }
}

impl Filterable for Issue {
  type Filter = IssueFilter;
}

#[derive(Default)]
struct UserFilter {
  name: Presence<InputFor<String>>,
  issues: Presence<Each<IssueFilter>>,
}

impl FilterInput for UserFilter {
  type Of = User;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, User, A>) {
    r.member(User::NAME, &self.name);
    r.member(User::ISSUES, &self.issues)
  }
}

impl Filterable for User {
  type Filter = UserFilter;
}

#[derive(Default)]
struct PlaceFilter {
  is_null: Presence<bool>,
  eq: Presence<Place>,
  city: Presence<InputFor<String>>,
  floor: Presence<InputFor<Option<i64>>>,
}

impl FilterInput for PlaceFilter {
  type Of = Place;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Place, A>) {
    r.is_null(&self.is_null);
    r.eq(&self.eq);
    r.member(Place::CITY, &self.city);
    r.member(Place::FLOOR, &self.floor)
  }
}

impl Filterable for Place {
  type Filter = PlaceFilter;
}

/// One key of an order. A client names the member by a word, and there is no other.
#[derive(Clone, Copy)]
enum IssueField {
  No,
  Title,
}

#[derive(Clone, Copy)]
struct IssueOrder {
  field: IssueField,
  direction: Presence<Direction>,
  nulls: Presence<Nulls>,
}

impl From<IssueOrder> for SortKey<Issue> {
  fn from(by: IssueOrder) -> Self {
    let key = match by.field {
      IssueField::No => Issue::NO.asc(),
      IssueField::Title => Issue::TITLE.asc(),
    };
    key.sorted(by.direction, by.nulls)
  }
}

impl Sortable for Issue {
  type Order = IssueOrder;
}

fn issues() -> [Issue; 4] {
  let place = |city: &str, floor| Place {
    city: city.into(),
    floor,
  };
  let issue = |no, title: Option<&str>, tags: &[&str], place, places| Issue {
    no,
    title: title.map(Into::into),
    name: format!("issue {no}"),
    code: Code(format!("C{no}")),
    tags: tags.iter().map(|tag| (*tag).into()).collect(),
    place,
    places,
    spot: Spot { row: no },
    owner_id: 1,
  };
  [
    issue(1, Some("Doors stick"), &["ui"], None, vec![]),
    issue(
      2,
      None,
      &["ui", "web"],
      Some(place("Oslo", Some(3))),
      vec![place("Oslo", None)],
    ),
    issue(
      3,
      Some("doors creak"),
      &[],
      Some(place("Bergen", None)),
      vec![place("Oslo", Some(1)), place("Bergen", Some(2))],
    ),
    issue(
      4,
      Some("a wall"),
      &["web"],
      Some(place("Oslo", None)),
      vec![],
    ),
  ]
}

/// The numbers of the issues that a request asks for.
fn found(request: Request<Issue>) -> Result<Vec<i64>, Rejection> {
  let settings = Settings::new();
  let query = Gate::untrusted(&settings).check(request)?;
  let of = query.matcher()?;
  let issues = issues();
  let found = issues.iter().filter(|issue| of.matches(*issue));
  Ok(found.map(|issue| issue.no).collect())
}

/// What a service does with any of its entities.
fn wanted<E: Filterable + Sortable>(filter: &E::Filter, by: Vec<E::Order>) -> Request<E> {
  let settings = Settings::new();
  Gate::untrusted(&settings).read(filter).order(by)
}

fn text(v: &str) -> Utf8Bytes {
  Utf8Bytes::copy_from_str(v)
}

#[test]
fn a_client_finds_what_its_filter_says() {
  let none = IssueFilter::default;
  let titled = |title| IssueFilter {
    title: Presence::Value(title),
    ..none()
  };
  let placed = |place| IssueFilter {
    place: Presence::Value(place),
    ..none()
  };
  let doors = || {
    TextualOrNull::default()
      .with_starts_with(text("DOORS"))
      .with_ascii_ci(true)
  };
  let oslo = || PlaceFilter {
    city: Textual::default().with_eq(String::from("Oslo")).into(),
    ..PlaceFilter::default()
  };
  let cases = [
    (none(), &[1, 2, 3, 4][..]),
    (
      IssueFilter {
        no: Ordered::default().with_gt(1).with_not_in(vec![3, 9]).into(),
        ..none()
      },
      &[2, 4],
    ),
    (titled(doors()), &[1, 3]),
    // what is null is not another text, unless it is asked
    (
      titled(TextualOrNull::default().with_ne(String::from("a wall"))),
      &[1, 3],
    ),
    (
      titled(TextualOrNull::default().with_differs_from(String::from("a wall"))),
      &[1, 2, 3],
    ),
    (
      IssueFilter {
        or: vec![
          titled(TextualOrNull::default().with_is_null(true)),
          titled(doors()),
        ]
        .into(),
        not: Box::new(IssueFilter {
          no: Ordered::default().with_eq(1).into(),
          ..none()
        })
        .into(),
        ..none()
      },
      &[2, 3],
    ),
    (
      IssueFilter {
        tags: Items::default()
          .with_has_any(vec!["web".into(), "ui".into()])
          .with_count(Ordered::default().with_lt(2))
          .into(),
        ..none()
      },
      &[1, 4],
    ),
    (placed(oslo()), &[2, 4]),
    (
      placed(PlaceFilter {
        floor: OrderedOrNull::default().with_is_null(true).into(),
        ..oslo()
      }),
      &[4],
    ),
    (
      placed(PlaceFilter {
        is_null: true.into(),
        ..PlaceFilter::default()
      }),
      &[1],
    ),
    (
      placed(PlaceFilter {
        eq: Presence::Value(Place {
          city: "Bergen".into(),
          floor: None,
        }),
        ..PlaceFilter::default()
      }),
      &[3],
    ),
    (
      IssueFilter {
        places: Each::default().with_any(oslo()).into(),
        and: vec![IssueFilter {
          places: Each::default()
            .with_none(PlaceFilter {
              floor: OrderedOrNull::default().with_eq(2).into(),
              ..PlaceFilter::default()
            })
            .into(),
          ..none()
        }]
        .into(),
        ..none()
      },
      &[2],
    ),
  ];
  for (filter, numbers) in cases {
    assert_eq!(
      found(wanted::<Issue>(&filter, vec![])).as_deref(),
      Ok(numbers)
    )
  }
}

/// Two filters may name each other, and what lies beyond a relation is held to the same limits.
#[test]
fn a_relation_is_asked_through_the_filter_of_its_target() {
  let gate = |scopes| Settings::new().with_limits(Limits::untrusted().with(Limit::Scopes, scopes));
  let by_owner = IssueFilter {
    owner: Presence::Value(Box::new(
      To::default().with_is(UserFilter {
        name: Textual::default().with_contains(text("a")).into(),
        issues: Each::default()
          .with_any(IssueFilter {
            no: Ordered::default().with_eq(3).into(),
            ..IssueFilter::default()
          })
          .into(),
      }),
    )),
    ..IssueFilter::default()
  };
  let ask = |scopes| {
    let settings = gate(scopes);
    let gate = Gate::untrusted(&settings);
    gate.check(gate.read(&by_owner)).map(|_| ())
  };
  assert_eq!(ask(2), Ok(()));
  let why = ask(1).unwrap_err();
  assert!(why.to_string().contains('1'), "{why}");
  assert!(matches!(why, Rejection::Limit(why) if why.which() == Limit::Scopes));
  // the rows of a relation are not at hand
  let why = found(wanted::<Issue>(&by_owner, vec![])).unwrap_err();
  assert!(matches!(why, Rejection::NeedsRows(_)), "{why}")
}

#[test]
fn an_order_comes_in_as_the_client_wrote_it() {
  let by = |field, direction, nulls| IssueOrder {
    field,
    direction,
    nulls,
  };
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let order = |by: IssueOrder| gate.check(Request::<Issue>::list().order([by])).map(drop);
  let (last, desc) = (
    Presence::Value(Nulls::Last),
    Presence::Value(Direction::Desc),
  );
  assert_eq!(order(by(IssueField::Title, desc, last)), Ok(()));
  assert_eq!(
    order(by(IssueField::No, Presence::Absent, Presence::Absent)),
    Ok(())
  );
  let null = order(by(IssueField::No, Presence::Null, Presence::Absent)).unwrap_err();
  assert!(
    matches!(null, Rejection::Null(why) if why.ask().is_none()),
    "{null}"
  );
  // a number of an issue is never null, so nobody may say where its nulls go
  let place = order(by(IssueField::No, desc, last)).unwrap_err();
  assert!(matches!(place, Rejection::NullPlace(_)), "{place}");
  // what a service writes itself is one of the client's keys
  let hand: SortKey<Issue> = Issue::TITLE.desc().nulls_last();
  let sent = SortKey::from(by(IssueField::Title, desc, last));
  assert_eq!(hand.raw().at(), sent.raw().at());
  assert_eq!(hand.raw().is_descending(), sent.raw().is_descending());
  assert_eq!(hand.raw().nulls(), sent.raw().nulls())
}

// ---- a message

/// A part of a message whose members and operators have numbers. What holds others is closed by an
/// end.
#[derive(Clone, Debug)]
enum Sent {
  /// What follows belongs to that number, up to its end.
  Open(u8),
  End,
  Null(u8),
  Int(u8, i64),
  Text(u8, &'static str),
  Bool(u8, bool),
}

use Sent::*;

/// The message is no message, whatever the filter asks.
#[derive(Debug, PartialEq)]
struct Cut;

type Read = Result<(), Cut>;

struct Message<'m>(std::slice::Iter<'m, Sent>);

impl Message<'_> {
  /// Each part up to the end of what is open.
  fn each(&mut self, mut part: impl FnMut(&mut Self, &Sent) -> Read) -> Read {
    loop {
      match self.0.next() {
        None => return Err(Cut),
        Some(End) => return Ok(()),
        Some(sent) => part(self, sent)?,
      }
    }
  }

  /// An operator that nobody knows is passed over, and refused.
  fn unknown<At, A: Allocator + Clone>(&mut self, r: &mut Reader<'_, At, A>, sent: &Sent) -> Read {
    r.unknown();
    match sent {
      Open(_) => self.each(|me, sent| me.unknown(r, sent)),
      _ => Ok(()),
    }
  }

  fn issue<A: Allocator + Clone>(&mut self, r: &mut Reader<'_, Issue, A>) -> Read {
    self.each(|me, sent| {
      let read = match sent {
        Open(1) => r.at(Issue::NO, |r| me.number(r)),
        Open(2) => r.at(Issue::TITLE, |r| me.title(r)),
        Open(3) => r.open_or().entry(|r| me.issue(r)),
        Open(4) => r.open_not(|r| me.issue(r)),
        Open(5) => r
          .at(Issue::PLACE, |r| r.open_members(|r| me.place(r)))
          .flatten(),
        Null(3) => {
          r.null(Some(Ask::Or));
          return Ok(());
        }
        sent => return me.unknown(r, sent),
      };
      // behind a limit nothing is read, and there is no need to go on
      read.unwrap_or(Err(Cut))
    })
  }

  fn place<A: Allocator + Clone>(&mut self, r: &mut Reader<'_, Place, A>) -> Read {
    self.each(|me, sent| match sent {
      Open(1) => r.at(Place::FLOOR, |r| me.number(r)).unwrap_or(Err(Cut)),
      sent => me.unknown(r, sent),
    })
  }

  /// A number, of whatever has one.
  fn number<R, N: NullState, A: Allocator + Clone>(
    &mut self,
    r: &mut Reader<'_, Path<R, i64, N>, A>,
  ) -> Read {
    self.each(|me, sent| {
      match sent {
        Int(1, v) => r.eq(&Presence::Value(*v)),
        Int(2, v) => r.lt(&Presence::Value(*v)),
        Int(3, v) => r.open_in().push(v),
        Null(1) => r.null(Some(Ask::Eq)),
        sent => return me.unknown(r, sent),
      }
      Ok(())
    })
  }

  fn title<A: Allocator + Clone>(
    &mut self,
    r: &mut Reader<'_, Path<Issue, String, Maybe>, A>,
  ) -> Read {
    self.each(|me, sent| {
      match sent {
        // the bytes of the message are lent: no `String` is made of them
        Text(1, v) => r.eq(&Presence::Value(*v)),
        Text(2, v) => r.open_in().push(*v),
        Text(3, v) => r.starts_with(&Presence::Value(*v)),
        Bool(4, v) => r.ascii_ci(&Presence::Value(*v)),
        Bool(5, v) => r.is_null(&Presence::Value(*v)),
        sent => return me.unknown(r, sent),
      }
      Ok(())
    })
  }
}

/// What a gate makes of a message, and what was wrong with the message itself.
fn read(limits: Limits, sent: &[Sent]) -> (Request<Issue>, Read) {
  let settings = Settings::new().with_limits(limits);
  let gate = Gate::untrusted(&settings);
  gate.read_with(Global, |r| Message(sent.iter()).issue(r))
}

#[test]
fn a_message_is_read_without_a_struct() {
  let cases: [(&[Sent], &[i64]); 7] = [
    (&[End], &[1, 2, 3, 4]),
    (
      &[Open(1), Int(3, 2), Int(3, 4), Int(3, 9), End, End],
      &[2, 4],
    ),
    // `lt` stands between two values of one list
    (&[Open(1), Int(3, 4), Int(2, 4), Int(3, 1), End, End], &[1]),
    (
      &[Open(2), Text(3, "DOORS"), Bool(4, true), End, End],
      &[1, 3],
    ),
    (
      &[Open(2), Text(2, "a wall"), Text(2, "Doors stick"), End, End],
      &[1, 4],
    ),
    // an `or` in two parts, and something else between them
    (
      &[
        Open(3),
        Open(1),
        Int(1, 1),
        End,
        End,
        Open(4),
        Open(2),
        Bool(5, true),
        End,
        End,
        Open(3),
        Open(5),
        Open(1),
        Int(1, 3),
        End,
        End,
        End,
        End,
      ],
      &[1],
    ),
    (&[Open(4), End, End], &[]),
  ];
  for (sent, numbers) in cases {
    let (request, read) = read(Limits::untrusted(), sent);
    assert_eq!(read, Ok(()));
    assert_eq!(found(request).as_deref(), Ok(numbers), "{sent:?}")
  }
}

#[test]
fn what_is_wrong_with_a_message_is_not_what_is_wrong_with_a_filter() {
  let why = |sent: &[Sent]| {
    let (request, read) = read(Limits::untrusted(), sent);
    (found(request).unwrap_err().to_string(), read)
  };
  let (unknown, read_all) = why(&[Open(1), Int(1, 1), Open(9), Int(1, 1), End, End, End]);
  assert!(
    unknown.contains("Issue.no") && unknown.contains("operator"),
    "{unknown}"
  );
  assert_eq!(read_all, Ok(()));
  let (unknown, _) = why(&[Open(9), Int(1, 1), End, End]);
  assert!(
    unknown.contains("Issue") && unknown.contains("member"),
    "{unknown}"
  );
  let (null, _) = why(&[Null(3), End]);
  assert!(null.contains("or"), "{null}");
  // it breaks off, and what was asked until then may still be fine
  let (request, cut) = read(Limits::untrusted(), &[Open(1), Int(1, 1)]);
  assert_eq!((found(request), cut), (Ok(vec![1]), Err(Cut)));
  // a list that is too long is told, and its end is not read
  let mut sent = vec![Open(1)];
  sent.extend((0..200).map(|n| Int(3, n)));
  sent.extend([End, Open(1), End, End]);
  let (request, cut) = read(Limits::untrusted(), &sent);
  assert_eq!(cut, Err(Cut));
  let why = found(request).unwrap_err();
  assert!(
    matches!(why, Rejection::Limit(why) if why.which() == Limit::Items),
    "{why}"
  )
}

// ---- an input beside a member that it does not belong to

#[cfg(case_a_member_that_can_be_null)]
fn wrong(r: &mut Reader<'_, Issue>, title: &Presence<Textual<String>>) {
  r.member(Issue::TITLE, title) // no twin
}

#[cfg(case_a_member_that_is_never_null)]
fn wrong(r: &mut Reader<'_, Issue>, name: &Presence<TextualOrNull<String>>) {
  r.member(Issue::NAME, name) // a twin
}

#[cfg(case_operands_of_another_type)]
fn wrong(r: &mut Reader<'_, Issue>, no: &Presence<Ordered<String>>) {
  r.member(Issue::NO, no) // of texts
}

#[cfg(case_a_search_in_a_number)]
fn wrong(r: &mut Reader<'_, Issue>, no: &Presence<Textual<i64>>) {
  r.member(Issue::NO, no) // a search
}

#[cfg(case_a_range_without_an_order)]
fn wrong(r: &mut Reader<'_, Issue>, at: Path<Issue, State>, done: &Presence<Ordered<State>>) {
  r.member(at, done) // a range
}

#[cfg(case_an_input_of_another_entity)]
fn wrong(r: &mut Reader<'_, Issue>, owner: &Presence<To<IssueFilter>>) {
  r.member(Issue::OWNER, owner) // an issue
}

#[cfg(case_many_for_one)]
fn wrong(r: &mut Reader<'_, Issue>, owner: &Presence<Each<UserFilter>>) {
  r.member(Issue::OWNER, owner) // of many
}

#[cfg(case_a_member_of_another_entity)]
fn wrong(r: &mut Reader<'_, User>, no: &Presence<Ordered<i64>>) {
  r.member(Issue::NO, no) // of an issue
}

#[cfg(case_a_codec_that_lends_nothing)]
struct Upper;

#[cfg(case_a_codec_that_lends_nothing)]
impl cribble::Scalar for Upper {
  type Value = String;
  type Kind = cribble::kind::Text;
  type Ops = cribble::ops::Equal;

  fn lower(v: &String) -> &str {
    v
  }
}

#[cfg(case_a_codec_that_lends_nothing)]
fn wrong(
  r: &mut Reader<'_, Issue>,
  at: Path<Issue, Upper>,
  name: &Presence<cribble::input::Equal<String>>,
) {
  r.member(at, name) // no value
}

#[cfg(case_a_composite_by_another_filter)]
fn wrong(r: &mut Reader<'_, Issue>, place: &Presence<UserFilter>) {
  r.member(Issue::PLACE, place) // a user
}

#[cfg(case_elements_that_can_be_null)]
fn wrong(r: &mut Reader<'_, Issue>, tags: &Presence<Items<String, TextualOrNull<String>>>) {
  r.member(Issue::TAGS, tags) // of nulls
}

#[cfg(case_a_scalar_by_a_filter)]
fn wrong(r: &mut Reader<'_, Issue>, name: &Presence<PlaceFilter>) {
  r.member(Issue::NAME, name) // no composite
}

#[cfg(case_a_group_of_others)]
fn wrong(r: &mut Reader<'_, User>, and: &Presence<Vec<IssueFilter>>) {
  r.and(and) // of issues
}

#[cfg(case_an_option_for_a_presence)]
fn wrong(r: &mut Reader<'_, Issue>, no: &Option<Ordered<i64>>) {
  r.member(Issue::NO, no) // an option
}

#[cfg(case_a_composite_without_a_filter)]
struct Wrong(InputFor<Spot>); // no filter

#[cfg(case_a_collection_without_a_filter)]
struct Wrong(InputFor<Vec<Spot>>); // no filter

#[cfg(case_a_list_of_lists)]
struct Wrong(InputFor<Vec<Vec<i64>>>); // of lists

#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
#[cribble(borrows = inner)]
struct Tagged<T: cribble::Scalar<Value = T>>(T);

#[cfg(case_borrows_inner_generic_input_for)]
struct Wrong(InputFor<Tagged<i64>>); // borrows inner

#[test]
fn rc_and_arc_bytes_work_in_filter_inputs_and_borrows_inner_uses_inner_input() {
  use std::{rc::Rc, sync::Arc};

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct RowWithTag {
    #[cribble(key)]
    id: i64,
    tag: Tagged<i64>,
  }

  #[derive(Default)]
  struct TagFilter {
    tag: Presence<Ordered<i64>>,
  }

  impl FilterInput for TagFilter {
    type Of = RowWithTag;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, RowWithTag, A>) {
      r.member(RowWithTag::TAG, &self.tag);
    }
  }

  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let tag_filter = TagFilter {
    tag: Presence::Value(Ordered::default().with_eq(7)),
  };
  let checked = gate.check(gate.read(&tag_filter)).unwrap();
  let tag_matcher = checked.matcher().unwrap();
  assert!(tag_matcher.matches(&RowWithTag {
    id: 1,
    tag: Tagged(7),
  }));
  assert!(!tag_matcher.matches(&RowWithTag {
    id: 2,
    tag: Tagged(8),
  }));

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct BlobRow {
    #[cribble(key)]
    id: i64,
    #[cribble(bytes)]
    rc_raw: Rc<[u8]>,
    #[cribble(bytes)]
    arc_raw: Arc<[u8]>,
  }

  #[derive(Default)]
  struct BlobFilter {
    rc_raw: Presence<Ordered<Rc<[u8]>>>,
    arc_raw: Presence<Ordered<Arc<[u8]>>>,
  }

  impl FilterInput for BlobFilter {
    type Of = BlobRow;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, BlobRow, A>) {
      r.member(BlobRow::RC_RAW, &self.rc_raw);
      r.member(BlobRow::ARC_RAW, &self.arc_raw);
    }
  }

  let blob_filter = BlobFilter {
    rc_raw: Presence::Value(Ordered::default().with_eq(Rc::from(&b"hi"[..]))),
    arc_raw: Presence::Value(Ordered::default().with_eq(Arc::from(&b"yo"[..]))),
  };
  let checked = gate.check(gate.read(&blob_filter)).unwrap();
  let blob_matcher = checked.matcher().unwrap();
  assert!(blob_matcher.matches(&BlobRow {
    id: 1,
    rc_raw: Rc::from(&b"hi"[..]),
    arc_raw: Arc::from(&b"yo"[..]),
  }));
  assert!(!blob_matcher.matches(&BlobRow {
    id: 2,
    rc_raw: Rc::from(&b"no"[..]),
    arc_raw: Arc::from(&b"yo"[..]),
  }));
  assert!(!blob_matcher.matches(&BlobRow {
    id: 3,
    rc_raw: Rc::from(&b"hi"[..]),
    arc_raw: Arc::from(&b"no"[..]),
  }));
}
