//! What a client sends, held against the filter that a hand writes for the same.
use super::*;
use crate::{
  filter::tests::{alike, unordered},
  fixture::entities::*,
  guard::*,
  input::{Span, *},
  path::*,
  *,
};
use packvec::Utf8Bytes;
use std::{cell::RefCell, format, string::String, vec};

/// A filter with one field.
struct Only<M, I>(M, Presence<I>);

impl<E: Members, S: Shape, N, I> FilterInput for Only<Path<E, S, N>, I>
where
  I: for<'t> Operators<'t, Path<E, S, N>>,
{
  type Of = E;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, E, A>) {
    r.member(self.0, &self.1)
  }
}

impl<E: Members, T, M, I> FilterInput for Only<Link<E, T, M>, I>
where
  Link<E, T, M>: Leads<E>,
  I: for<'t> Operators<'t, Link<E, T, M>>,
{
  type Of = E;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, E, A>) {
    r.member(self.0, &self.1)
  }
}

/// What a gate makes of an input, where no limit of a client's stands in the way.
#[track_caller]
fn read<I: FilterInput<Of: Entity>>(input: &I) -> Filter<I::Of> {
  let request = Gate::trusted(&Settings::new()).read(input);
  let (made, ..) = request.into_asked().unwrap().into_parts();
  RawFilter(Ok(made)).into()
}

/// Keeps what it is asked, and refuses all of it or none.
struct Heard {
  asked: RefCell<Vec<String>>,
  refuses: bool,
}

impl Policy for Heard {
  fn check(&self, field: &FieldRef<'_>, usage: Use) -> Verdict {
    let (of, name, via) = (field.of(), field.name(), field.via());
    let asked = format!("{of}.{name}: {usage:?}, via {via:?}");
    self.asked.borrow_mut().push(asked);
    if self.refuses {
      Verdict::Refuse
    } else {
      Verdict::Allow
    }
  }
}

/// Why it is refused, and what the policy was asked before.
fn heard<E: Entity>(
  request: impl Into<Request<E>>,
  refuses: bool,
) -> (Option<Rejection>, Vec<String>) {
  let asked = RefCell::default();
  let policy = Heard { asked, refuses };
  let gate = Gate::trusted(&Settings::new()).with_policy(&policy);
  let why = gate.check(request.into()).err();
  (why, policy.asked.into_inner())
}

fn at<E: Entity>(at: impl Leads<E>) -> FieldPath {
  FieldPath::new(Meta::of::<E>(), at.way())
}

/// The start of what [`Heard`] keeps of that question.
fn question(of: &str, usage: Use) -> String {
  format!("{of}: {usage:?}, via ")
}

fn null(field: FieldPath, ask: impl Into<Option<Ask>>) -> Rejection {
  Rejection::Null(NullRejection::new(field, ask.into()))
}

/// One operator of an input at that member is what a hand writes there. And a null in its place is
/// refused by its name, once the policy has heard of it what it hears of the operator first.
///
/// An input is large, and is made here, so that a test with many of them holds none of them itself.
#[track_caller]
fn one<E: Entity, M, I>(
  member: M,
  value: impl FnOnce() -> I,
  no_value: impl FnOnce() -> I,
  ask: Ask,
  hand: Filter<E>,
) where
  M: Copy + Leads<E>,
  Only<M, I>: FilterInput<Of = E>,
{
  let [value, no_value] = [value(), no_value()].map(|input| Only(member, Presence::Value(input)));
  alike(&read(&value), &hand);
  let gate = Gate::trusted(&Settings::new());
  let (why, asked) = heard(gate.read(&no_value), false);
  assert_eq!(why, Some(null(at(member), ask)));
  let (_, all) = heard(hand.clone(), false);
  assert!(
    !asked.is_empty() && all.starts_with(&asked),
    "{asked:?}\n{all:?}"
  );
  let refused = [heard(gate.read(&no_value), true), heard(hand, true)];
  let [one, other] = refused.map(|(why, asked)| {
    assert!(matches!(why, Some(Rejection::Refused(_))), "{why:?}");
    asked
  });
  assert_eq!(one, other)
}

/// Operators of one input, each with its operand and the same by hand.
macro_rules! each {
  (|$at:ident| $($of:expr => $input:ty),+; $($with:ident $ask:ident ($v:expr) => $hand:expr;)+) => {
    each!(@ $at [$($of, $input;)+] [$($with $ask ($v) => $hand;)+])
  };
  (@ $at:ident [$($of:expr, $input:ty;)+] $rows:tt) => {
    $(each!(@@ $at $of, $input; $rows);)+
  };
  (@@ $at:ident $of:expr, $input:ty; [$($with:ident $ask:ident ($v:expr) => $hand:expr;)+]) => {
    let $at = $of;
    $(one(
      $at,
      || <$input>::default().$with($v),
      || <$input>::default().$with(Presence::Null),
      Ask::$ask,
      $hand,
    );)+
  };
}

fn text(t: &str) -> Utf8Bytes {
  Utf8Bytes::try_copy_from_str(t).unwrap()
}

/// A text that takes regular expressions.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Slug(String);

impl Scalar for Slug {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Ops<true, true, true, false, true>;
  const LENGTH: Length = Length::at_most(64);

  fn lower(v: &Self) -> &str {
    &v.0
  }
}

impl Borrows<Slug> for Slug {
  fn lower_borrowed(v: &Slug) -> &str {
    &v.0
  }

  fn storable_borrowed(_: &Slug) -> Result<(), Unstorable> {
    Ok(())
  }
}

macro_rules! lent {
  ($($t:ident)*) => { $(impl Borrows<$t> for $t {
    fn lower_borrowed(v: &$t) -> <Self::Kind as Kind>::Ref<'_> {
      Self::lower(v)
    }

    fn storable_borrowed(v: &$t) -> Result<(), Unstorable> {
      Self::storable(v)
    }
  })* };
}

lent!(Rights);

impl Held for Slug {
  fn cell(&self) -> Cell<'_> {
    Cell::Value(ValueRef::Text(&self.0))
  }

  fn some(dice: &mut Dice) -> Self {
    Self(String::some(dice))
  }
}

// What the shared entities lack.
members!(Rare: Ready {
  0 ID id: i64 => i64, Never;
  1 RIGHTS rights: Option<Rights> => Rights, Maybe;
  2 SLUG slug: Slug => Slug, Never;
  3 ALIAS alias: Option<Slug> => Slug, Maybe;
  4 SHIFT shift: Shift => Whole<Shift>, Never;
  5 SHIFTS shifts: Option<Vec<Shift>> => List<Whole<Shift>>, Maybe;
  6 KEYS keys: Vec<IssueKey> => List<Whole<IssueKey>>, Never;
} []);

keyed!(Rare, i64, (ID: i64));

#[test]
fn an_operator_on_a_value_is_the_one_that_a_hand_writes() {
  each! { |at| Issue::NO => Ordered<i64>, Issue::PARENT_NO => OrderedOrNull<i64>;
    with_eq Eq (3) => at.eq(3);
    with_ne Ne (3) => at.ne(3);
    with_is_in In (vec![1, 2]) => at.is_in([1, 2]);
    with_not_in NotIn (vec![1, 2]) => at.not_in([1, 2]);
    with_lt Lt (3) => at.lt(3);
    with_le Le (3) => at.le(3);
    with_gt Gt (3) => at.gt(3);
    with_ge Ge (3) => at.ge(3);
  }
  each! { |at| Issue::PARENT_NO => OrderedOrNull<i64>;
    with_is_null IsNull (true) => at.is_null();
    with_differs_from DiffersFrom (3) => at.differs_from(3);
  }
  let state = Issue::FILED.then(Place::STATE);
  each! { |at| Issue::STATE => Equal<State>, state => EqualOrNull<State>;
    with_eq Eq (State::Done) => at.eq(State::Done);
    with_ne Ne (State::Done) => at.ne(State::Done);
    with_is_in In (vec![State::Done]) => at.is_in([State::Done]);
    with_not_in NotIn (vec![State::Done, State::Todo]) => at.not_in([State::Done, State::Todo]);
  }
  each! { |at| state => EqualOrNull<State>;
    with_is_null IsNull (true) => at.is_null();
    with_differs_from DiffersFrom (State::Todo) => at.differs_from(State::Todo);
  }
  each! { |at| Issue::RIGHTS => Flags<Rights>;
    with_eq Eq (Rights(1)) => at.eq(Rights(1));
    with_has_all HasAll (Rights(3)) => at.has_all(Rights(3));
    with_has_any HasAny (Rights(3)) => at.has_any(Rights(3));
    with_has_none HasNone (Rights(3)) => at.has_none(Rights(3));
  }
  each! { |at| Rare::RIGHTS => FlagsOrNull<Rights>;
    with_is_null IsNull (true) => at.is_null();
    with_differs_from DiffersFrom (Rights(1)) => at.differs_from(Rights(1));
    with_has_none HasNone (Rights(4)) => at.has_none(Rights(4));
  }
}

#[test]
fn an_operator_on_a_text_is_the_one_that_a_hand_writes() {
  each! { |at| Project::NAME => Textual<String>;
    with_eq Eq (String::from("a")) => at.eq("a".into());
    with_ge Ge (String::from("a")) => at.ge("a".into());
    with_starts_with StartsWith (text("ab")) => at.starts_with("ab");
    with_ends_with EndsWith (text("ab")) => at.ends_with("ab");
    with_contains Contains (text("ab")) => at.contains("ab");
  }
  // beyond a reference it is null where no row is
  let name = Issue::PROJECT.then(Project::NAME);
  each! { |at| Issue::TITLE => TextualOrNull<String>, name => TextualOrNull<String>;
    with_is_null IsNull (true) => at.is_null();
    with_differs_from DiffersFrom (String::from("a")) => at.differs_from("a".into());
    with_not_in NotIn (vec![String::from("a")]) => at.not_in(["a".into()]);
    with_starts_with StartsWith (text("ab")) => at.starts_with("ab");
  }
  each! { |at| Rare::SLUG => Matching<Slug>, Rare::ALIAS => MatchingOrNull<Slug>;
    with_ne Ne (Slug("a".into())) => at.ne(Slug("a".into()));
    with_lt Lt (Slug("a".into())) => at.lt(Slug("a".into()));
    with_contains Contains (text("ab")) => at.contains("ab");
    with_matches Matches (text("a+")) => pattern(at, "a+");
  }
}

/// No operator by hand makes one yet.
fn pattern<E, S, N>(at: Path<E, S, N>, text: &str) -> Filter<E> {
  RawFilter::text(Subject::Member(at.at()), Op::Matches, text, false, Global).into()
}

#[test]
fn an_operator_on_a_composite_is_the_one_that_a_hand_writes() {
  let key = |no| IssueKey { project_id: 1, no };
  each! { |at| Note::ABOUT => Equal<IssueKey>;
    with_eq Eq (key(3)) => at.eq(key(3));
    with_not_in NotIn (vec![key(3), key(4)]) => at.not_in([key(3), key(4)]);
  }
  let place = || Place {
    city: Some("a".into()),
    ..Place::default()
  };
  each! { |at| Issue::FILED => EqualOrNull<Place>;
    with_is_null IsNull (true) => at.is_null();
    with_differs_from DiffersFrom (place()) => at.differs_from(place());
    with_ne Ne (place()) => at.ne(place());
  }
  each! { |at| Rare::SHIFT => Stretch<i64>, Issue::SHIFT => StretchOrNull<i64>;
    with_overlaps Overlaps (Span::new(1, 5)) => at.overlaps(1..5);
    with_overlaps Overlaps (Span::new(3, 3)) => at.overlaps(3..3);
    with_encloses Encloses (Span::new(1, 5)) => at.encloses(1..5);
    with_encloses Encloses (Span::new(3, 3)) => at.encloses(3..3);
    with_enclosed_by EnclosedBy (Span::new(1, 5)) => at.enclosed_by(1..5);
  }
  each! { |at| Issue::SHIFT => StretchOrNull<i64>;
    with_is_null IsNull (true) => at.is_null();
  }
}

/// A collection or a relation: `any` and what goes with it, for a filter of one element.
macro_rules! quantifiers {
  ($($of:expr => $input:ty),+; $f:expr => $hand:expr) => {
    each! { |at| $($of => $input),+;
      with_any Any ($f) => at.any($hand);
      with_all All ($f) => at.all($hand);
      with_none None ($f) => at.none($hand);
      with_is_empty IsEmpty (true) => at.is_empty();
      with_count Count (Ordered::default().with_eq(3)) => at.count().eq(3);
      with_count Count (Ordered::default().with_ne(3)) => at.count().ne(3);
      with_count Count (Ordered::default().with_is_in(vec![1, 2])) => at.count().is_in([1, 2]);
      with_count Count (Ordered::default().with_not_in(vec![1])) => at.count().not_in([1]);
      with_count Count (Ordered::default().with_lt(3)) => at.count().lt(3);
      with_count Count (Ordered::default().with_le(3)) => at.count().le(3);
      with_count Count (Ordered::default().with_gt(3)) => at.count().gt(3);
      with_count Count (Ordered::default().with_ge(3)) => at.count().ge(3);
    }
  };
}

#[test]
fn an_operator_on_a_collection_is_the_one_that_a_hand_writes() {
  each! { |at| Issue::LABEL_IDS => Items<i64, OrderedOrNull<i64>>;
    with_has Has (3) => at.has(3);
    with_has_all HasAll (vec![1, 2]) => at.has_all([1, 2]);
    with_has_any HasAny (vec![1, 2]) => at.has_any([1, 2]);
    with_within_set WithinSet (vec![1, 2]) => at.within_set([1, 2]);
  }
  quantifiers! { Issue::LABEL_IDS => Items<i64, OrderedOrNull<i64>>;
    OrderedOrNull::default().with_is_null(true) => Issue::LABEL_IDS.item().is_null()
  }
  let a = || String::from("a");
  each! { |at| Issue::TAGS => ItemsOrNull<String, Textual<String>>;
    with_is_null IsNull (true) => at.is_null();
    with_has Has (a()) => at.has(a());
    with_has_all HasAll (vec![a()]) => at.has_all([a()]);
    with_has_any HasAny (vec![]) => at.has_any([]);
    with_within_set WithinSet (vec![]) => at.within_set([]);
  }
  quantifiers! { Issue::TAGS => ItemsOrNull<String, Textual<String>>;
    Textual::default().with_contains(text("ab")) => Issue::TAGS.item().contains("ab")
  }
  quantifiers! { Issue::TIES => Each<TieFilter>;
    TieFilter { note: TextualOrNull::default().with_lt(a()).into() } => Tie::NOTE.lt(a())
  }
  quantifiers! { Rare::SHIFTS => EachOrNull<Box<ShiftFilter>>;
    Box::new(ShiftFilter { start: Ordered::default().with_lt(3).into(), ..ShiftFilter::default() }) => Shift::START.lt(3)
  }
  each! { |at| Rare::SHIFTS => EachOrNull<ShiftFilter>;
    with_is_null IsNull (true) => at.is_null();
  }
}

/// A null for an operator on how many there are: the policy hears of the count, as it does of the
/// operator.
#[test]
fn a_null_in_a_count_is_about_the_count() {
  macro_rules! counted {
    ($($with:ident $ask:ident $by:ident ($v:expr);)+) => { $(
      one(
        Issue::LABEL_IDS,
        || Items::<i64, OrderedOrNull<i64>>::default().with_count(Ordered::default().$with($v)),
        || Items::default().with_count(Ordered::default().$with(Presence::Null)),
        Ask::$ask,
        Issue::LABEL_IDS.count().$by($v),
      );
      one(
        Issue::PARTS,
        || Each::<IssueFilter>::default().with_count(Ordered::default().$with($v)),
        || Each::default().with_count(Ordered::default().$with(Presence::Null)),
        Ask::$ask,
        Issue::PARTS.count().$by($v),
      );
    )+ };
  }
  counted! {
    with_eq Eq eq (3);
    with_ne Ne ne (3);
    with_is_in In is_in (vec![1, 2]);
    with_not_in NotIn not_in (vec![1, 2]);
    with_lt Lt lt (3);
    with_le Le le (3);
    with_gt Gt gt (3);
    with_ge Ge ge (3);
  }
}

#[test]
fn an_operator_on_a_relation_is_the_one_that_a_hand_writes() {
  let named = || ProjectFilter {
    name: Textual::default().with_eq(String::from("a")).into(),
  };
  each! { |at| Issue::PROJECT => To<ProjectFilter>;
    with_is Is (named()) => at.is(Project::NAME.eq("a".into()));
    with_is_found IsFound (true) => at.is_found();
  }
  let third = || IssueFilter {
    no: Ordered::default().with_eq(3).into(),
    ..IssueFilter::default()
  };
  quantifiers! { Issue::PARTS => Each<IssueFilter>; third() => Issue::NO.eq(3) }
  // of a composite, and of the elements of a collection
  let keeper = Issue::FILED.to(Place::KEEPER);
  each! { |at| keeper => To<UserFilter>;
    with_is Is (UserFilter::default()) => at.is(Filter::always());
  }
  quantifiers! { Issue::TIED => Each<IssueFilter>; third() => Issue::NO.eq(3) }
}

/// `true` is the operator, `false` is its opposite.
#[test]
fn a_word_of_two_answers_has_both() {
  let not = |input: Presence<_>| read(&Only(Issue::PARENT_NO, input));
  let no_null: OrderedOrNull<i64> = OrderedOrNull::default().with_is_null(false);
  alike(&not(no_null.into()), &Issue::PARENT_NO.is_present());
  let some: Each<IssueFilter> = Each::default().with_is_empty(false);
  alike(
    &read(&Only(Issue::PARTS, some.into())),
    &Issue::PARTS.is_empty().not(),
  );
  let lost: To<ProjectFilter> = To::default().with_is_found(false);
  alike(
    &read(&Only(Issue::PROJECT, lost.into())),
    &Issue::PROJECT.is_found().not(),
  );
}

/// What a client writes beside `asciiCi` is said of the folded text, or refused where that cannot
/// be.
#[test]
fn a_text_is_folded_by_what_stands_beside_it() {
  let (title, input) = (Issue::TITLE, TextualOrNull::<String>::default);
  let a = || String::from("aB");
  let folded = [
    (input().with_eq(a()), title.ascii_ci().eq(a())),
    (input().with_ne(a()), title.ascii_ci().ne(a())),
    (input().with_is_in(vec![a()]), title.ascii_ci().is_in([a()])),
    (
      input().with_not_in(vec![a(), a()]),
      title.ascii_ci().not_in([a(), a()]),
    ),
    (
      input().with_starts_with(text("aB")),
      title.ascii_ci().starts_with("aB"),
    ),
    (
      input().with_ends_with(text("aB")),
      title.ascii_ci().ends_with("aB"),
    ),
    (
      input().with_contains(text("aB")),
      title.ascii_ci().contains("aB"),
    ),
    (
      input().with_differs_from(a()),
      title.ascii_ci().ne(a()).or(title.is_null()),
    ),
    // by itself it asks nothing, and a null is none of either case
    (input(), Filter::always()),
    (input().with_is_null(true), title.is_null()),
  ];
  for (input, hand) in folded {
    alike(&read(&Only(title, input.with_ascii_ci(true).into())), &hand)
  }
  let as_it_is = input().with_lt(a()).with_ascii_ci(false);
  alike(&read(&Only(title, as_it_is.into())), &title.lt(a()))
}

#[test]
fn an_order_and_a_pattern_do_not_fold() {
  let input = MatchingOrNull::<Slug>::default;
  let a = || Slug("a".into());
  let cannot = [
    (input().with_lt(a()), Ask::Lt, Op::Range),
    (input().with_le(a()), Ask::Le, Op::Range),
    (input().with_gt(a()), Ask::Gt, Op::Range),
    (input().with_ge(a()), Ask::Ge, Op::Range),
    (input().with_matches(text("a")), Ask::Matches, Op::Matches),
  ];
  let gate = Gate::trusted(&Settings::new());
  for (input, ask, op) in cannot {
    let input = Only(Rare::ALIAS, input.with_ascii_ci(true).into());
    let field = at(Rare::ALIAS);
    let usage = Use::Test(TestUse::new(op, false, false));
    let (why, asked) = heard(gate.read(&input), false);
    assert_eq!(
      why,
      Some(Rejection::Unfolded(UnfoldedRejection::new(field, ask)))
    );
    assert_eq!(asked, [format!("Rare.alias: {usage:?}, via []")]);
    let (why, _) = heard(gate.read(&input), true);
    assert_eq!(
      why,
      Some(Rejection::Refused(RefusedRejection::new(field, usage)))
    )
  }
  let input = Only(Rare::ALIAS, input().with_ascii_ci(Presence::Null).into());
  let (why, asked) = heard(gate.read(&input), false);
  assert_eq!(why, Some(null(at(Rare::ALIAS), Ask::AsciiCi)));
  // behind the filter comes the key of the rows, for the page tokens
  let (_, folded) = heard(Rare::ALIAS.ascii_ci().eq(a()), false);
  let (filter, key) = folded.split_at(1);
  assert_eq!(asked, filter);
  assert!(
    key.len() == 1 && key[0].contains("Rare.id: Cursor"),
    "{key:?}"
  )
}

#[derive(Default)]
struct IssueFilter {
  and: Presence<Vec<IssueFilter>>,
  or: Presence<Vec<IssueFilter>>,
  not: Presence<Box<IssueFilter>>,
  no: Presence<Ordered<i64>>,
  title: Presence<TextualOrNull<String>>,
  tags: Presence<ItemsOrNull<String, Textual<String>>>,
  filed: Presence<PlaceFilter>,
  shift: Presence<StretchOrNull<i64>>,
  project: Presence<To<ProjectFilter>>,
  parts: Presence<Box<Each<IssueFilter>>>,
  /// A word of the service's own.
  overdue: Presence<i64>,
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
    r.member(Issue::FILED, &self.filed);
    r.member(Issue::SHIFT, &self.shift);
    r.member(Issue::PROJECT, &self.project);
    r.member(Issue::PARTS, &self.parts);
    if let Presence::Value(now) = &self.overdue {
      r.filter(|alloc| Issue::SHIFT.then(Shift::END).within(alloc).lt(*now))
    }
  }
}

#[derive(Default)]
struct PlaceFilter {
  or: Presence<Vec<PlaceFilter>>,
  not: Presence<Box<PlaceFilter>>,
  is_null: Presence<bool>,
  eq: Presence<Place>,
  ne: Presence<Place>,
  is_in: Presence<Vec<Place>>,
  not_in: Presence<Vec<Place>>,
  differs_from: Presence<Place>,
  city: Presence<TextualOrNull<String>>,
  keeper: Presence<Box<To<UserFilter>>>,
}

impl FilterInput for PlaceFilter {
  type Of = Place;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Place, A>) {
    r.or(&self.or);
    r.not(&self.not);
    r.is_null(&self.is_null);
    r.eq(&self.eq);
    r.ne(&self.ne);
    r.is_in(&self.is_in);
    r.not_in(&self.not_in);
    r.differs_from(&self.differs_from);
    r.member(Place::CITY, &self.city);
    r.member(Place::KEEPER, &self.keeper)
  }
}

/// The words of a range beside its members.
#[derive(Default)]
struct ShiftFilter {
  overlaps: Presence<Span<i64>>,
  encloses: Presence<Span<i64>>,
  enclosed_by: Presence<Span<i64>>,
  start: Presence<Ordered<i64>>,
}

impl FilterInput for ShiftFilter {
  type Of = Shift;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Shift, A>) {
    r.overlaps(&self.overlaps);
    r.encloses(&self.encloses);
    r.enclosed_by(&self.enclosed_by);
    r.member(Shift::START, &self.start)
  }
}

#[derive(Default)]
struct ProjectFilter {
  name: Presence<Textual<String>>,
}

impl FilterInput for ProjectFilter {
  type Of = Project;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Project, A>) {
    r.member(Project::NAME, &self.name)
  }
}

#[derive(Default)]
struct UserFilter {
  home: Presence<Box<PlaceFilter>>,
}

impl FilterInput for UserFilter {
  type Of = User;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, User, A>) {
    r.member(User::HOME, &self.home)
  }
}

struct TieFilter {
  note: Presence<TextualOrNull<String>>,
}

impl FilterInput for TieFilter {
  type Of = Tie;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Tie, A>) {
    r.member(Tie::NOTE, &self.note)
  }
}

/// It holds itself, and so has no longest path.
#[derive(Default)]
struct DeepFilter {
  inner: Presence<Box<DeepFilter>>,
  n: Presence<Ordered<i64>>,
}

impl FilterInput for DeepFilter {
  type Of = Deep;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Deep, A>) {
    r.member(Deep::INNER, &self.inner);
    r.member(Deep::N, &self.n)
  }
}

fn no(n: i64) -> IssueFilter {
  IssueFilter {
    no: Ordered::default().with_eq(n).into(),
    ..IssueFilter::default()
  }
}

fn and(of: impl Into<Presence<Vec<IssueFilter>>>) -> IssueFilter {
  IssueFilter {
    and: of.into(),
    ..IssueFilter::default()
  }
}

fn or(of: impl Into<Presence<Vec<IssueFilter>>>) -> IssueFilter {
  IssueFilter {
    or: of.into(),
    ..IssueFilter::default()
  }
}

fn not(of: IssueFilter) -> IssueFilter {
  IssueFilter {
    not: Box::new(of).into(),
    ..IssueFilter::default()
  }
}

/// There is a part, and it meets that.
fn part(of: IssueFilter) -> IssueFilter {
  IssueFilter {
    parts: Box::new(Each::default().with_any(of)).into(),
    ..IssueFilter::default()
  }
}

#[test]
fn groups_are_joined_as_a_hand_joins_them() {
  let by = |n| Issue::NO.eq(n);
  let (every, empty) = (Filter::<Issue>::always, IssueFilter::default);
  let cases = [
    (empty(), every()),
    (and(vec![]), every()),
    (and(vec![empty()]), every()),
    (and(vec![no(1)]), by(1)),
    (and(vec![no(1), empty(), no(2)]), by(1).and(by(2))),
    (or(vec![]), Filter::never()),
    (or(vec![no(1)]), by(1)),
    (or(vec![no(1), empty()]), by(1).or(every())),
    (or(vec![no(1), no(2), no(3)]), by(1).or(by(2)).or(by(3))),
    (not(empty()), every().not()),
    (not(no(1)), by(1).not()),
    (not(not(no(1))), by(1)),
    (
      IssueFilter {
        not: Box::new(not(and(vec![no(1), no(2)]))).into(),
        ..no(3)
      },
      Filter::all([by(1), by(2), by(3)]),
    ),
    (
      IssueFilter {
        and: vec![no(1), no(2)].into(),
        or: vec![no(3), and(vec![no(4), no(5)])].into(),
        not: Box::new(or(vec![])).into(),
        ..no(6)
      },
      Filter::all([
        by(1),
        by(2),
        by(3).or(by(4).and(by(5))),
        Filter::never().not(),
        by(6),
      ]),
    ),
  ];
  for (input, hand) in cases {
    alike(&read(&input), &hand)
  }
  // one that is boxed, or that may be missing, is the filter in it
  alike(&read(&Box::new(no(1))), &by(1));
  alike(&read(&Presence::Value(no(1))), &by(1));
  alike(&read(&Presence::<IssueFilter>::Absent), &every())
}

#[test]
fn a_range_has_its_words_in_its_own_filter() {
  let (shift, days) = (Issue::SHIFT, || Presence::Value(Span::new(1, 5)));
  macro_rules! words {
    ($($word:ident $ask:ident;)+) => { $(
      let of = |$word| ShiftFilter {
        $word,
        ..ShiftFilter::default()
      };
      one(shift, || of(days()), || of(Presence::Null), Ask::$ask, shift.$word(1..5));
    )+ };
  }
  words! {
    overlaps Overlaps;
    encloses Encloses;
    enclosed_by EnclosedBy;
  }
  let late = || ShiftFilter {
    overlaps: days(),
    start: Ordered::default().with_gt(2).into(),
    ..ShiftFilter::default()
  };
  let by_hand = shift.overlaps(1..5).and(shift.then(Shift::START).gt(2));
  alike(&read(&Only(shift, late().into())), &by_hand);
  // and one of several
  let shifts = Rare::SHIFTS;
  let one_of_them = shifts.item().overlaps(1..5).and(Shift::START.gt(2));
  let input: EachOrNull<ShiftFilter> = EachOrNull::default().with_any(late());
  alike(&read(&Only(shifts, input.into())), &shifts.any(one_of_them))
}

/// One without an end is told by the name of that end, once the policy has let the range be asked.
#[test]
fn a_range_has_both_of_its_ends() {
  let (shift, range) = (Issue::SHIFT, Span::<i64>::default);
  let gate = Gate::trusted(&Settings::new());
  for (range, end) in [
    (range(), Ask::Start),
    (range().with_end(5), Ask::Start),
    (range().with_start(Presence::Null).with_end(5), Ask::Start),
    (range().with_start(1), Ask::End),
    (range().with_start(1).with_end(Presence::Null), Ask::End),
  ] {
    let input = StretchOrNull::default;
    for input in [
      input().with_overlaps(range.clone()),
      input().with_encloses(range.clone()),
      input().with_enclosed_by(range.clone()),
    ] {
      let request = || gate.read(&Only(shift, input.clone().into()));
      let ((why, asked), whole) = (heard(request(), false), shift.overlaps(1..5));
      assert_eq!(why, Some(null(at(shift), end)));
      assert!(heard(whole, false).1.starts_with(&asked) && !asked.is_empty());
      let (why, _) = heard(request(), true);
      assert!(matches!(why, Some(Rejection::Refused(_))), "{why:?}")
    }
    let own = ShiftFilter {
      enclosed_by: range.into(),
      ..ShiftFilter::default()
    };
    let (why, _) = heard(gate.read(&Only(shift, own.into())), false);
    assert_eq!(why, Some(null(at(shift), end)))
  }
}

#[test]
fn a_composite_has_a_filter_of_its_own() {
  let place = || Place {
    city: Some("a".into()),
    ..Place::default()
  };
  let (filed, none) = (Issue::FILED, PlaceFilter::default);
  let city = || PlaceFilter {
    city: TextualOrNull::default().with_eq(String::from("a")).into(),
    ..none()
  };
  let by_city = || filed.then(Place::CITY).eq("a".into());
  let cases = [
    (none(), Filter::always()),
    (
      PlaceFilter {
        is_null: true.into(),
        ..none()
      },
      filed.is_null(),
    ),
    (
      PlaceFilter {
        is_null: false.into(),
        ..none()
      },
      filed.is_present(),
    ),
    (
      PlaceFilter {
        eq: place().into(),
        ..none()
      },
      filed.eq(place()),
    ),
    (
      PlaceFilter {
        ne: place().into(),
        ..none()
      },
      filed.ne(place()),
    ),
    (
      PlaceFilter {
        is_in: vec![place()].into(),
        ..none()
      },
      filed.is_in([place()]),
    ),
    (
      PlaceFilter {
        not_in: vec![].into(),
        ..none()
      },
      filed.not_in([]),
    ),
    (
      PlaceFilter {
        differs_from: place().into(),
        ..none()
      },
      filed.differs_from(place()),
    ),
    (city(), by_city()),
    (
      PlaceFilter {
        or: vec![
          city(),
          PlaceFilter {
            is_null: true.into(),
            ..none()
          },
        ]
        .into(),
        not: Box::new(city()).into(),
        ..none()
      },
      by_city().or(filed.is_null()).and(by_city().not()),
    ),
    // its relation, and what lies beyond that
    (
      PlaceFilter {
        keeper: Box::new(To::default().with_is(UserFilter {
          home: Box::new(city()).into(),
        }))
        .into(),
        ..none()
      },
      filed
        .to(Place::KEEPER)
        .is(User::HOME.then(Place::CITY).eq("a".into())),
    ),
  ];
  for (place, hand) in cases {
    let filed = place.into();
    alike(
      &read(&IssueFilter {
        filed,
        ..IssueFilter::default()
      }),
      &hand,
    )
  }
  let late = IssueFilter {
    overdue: 5.into(),
    ..no(1)
  };
  let by_hand = Issue::NO.eq(1).and(Issue::SHIFT.then(Shift::END).lt(5));
  alike(&read(&late), &by_hand)
}

/// Some filter, as a client sends it and as a hand writes it.
struct Client<'d> {
  dice: &'d mut Dice,
  /// One operand in so many is a null. None: no operand is.
  nulls: u64,
  /// Why the first of them is refused.
  wrong: Option<Rejection>,
  /// Whether a group has a filter that says nothing.
  idle: bool,
  /// Whether a `hasAll` has several items.
  listed: bool,
}

/// Operators of an input, each there one time in two, and what a hand writes.
macro_rules! says {
  ($me:ident, $said:ident, $input:ident at $at:expr;
    $($with:ident $ask:ident ($v:expr) => $hand:expr;)+) => { $(
    if $me.now(2) {
      if $me.null(at($at), Ask::$ask) {
        $input = $input.$with(Presence::Null)
      } else {
        $input = $input.$with($v);
        $said.push($hand)
      }
    }
  )+ };
}

impl<'d> Client<'d> {
  fn new(dice: &'d mut Dice, nulls: u64) -> Self {
    Self {
      dice,
      nulls,
      wrong: None,
      idle: false,
      listed: false,
    }
  }

  fn now(&mut self, one_in: u64) -> bool {
    self.dice.roll(one_in) == 0
  }

  /// Whether a null stands here.
  fn null(&mut self, field: FieldPath, ask: Ask) -> bool {
    let is = self.nulls > 0 && self.now(self.nulls);
    if is {
      self.wrong.get_or_insert(null(field, ask));
    }
    is
  }

  /// The filters of a group, and what a hand writes for each: `None` where it says nothing.
  fn entries(&mut self, deep: u32) -> (Vec<IssueFilter>, Vec<Option<Filter<Issue>>>) {
    let n = self.dice.roll(4);
    let of: Vec<_> = (0..n).map(|_| self.issue(deep)).collect();
    self.idle |= of.iter().any(|(_, hand)| hand.is_none());
    of.into_iter().unzip()
  }

  fn issue(&mut self, deep: u32) -> (IssueFilter, Option<Filter<Issue>>) {
    let (mut me, mut said) = (IssueFilter::default(), vec![]);
    let row = FieldPath::new(Meta::of::<Issue>(), Steps::NONE);
    let always = Filter::<Issue>::always;
    if deep > 0 && self.now(4) {
      me.and = if self.null(row, Ask::And) {
        Presence::Null
      } else {
        let (of, hand) = self.entries(deep - 1);
        said.extend(hand.into_iter().flatten());
        of.into()
      }
    }
    if deep > 0 && self.now(4) {
      me.or = if self.null(row, Ask::Or) {
        Presence::Null
      } else {
        let (of, hand) = self.entries(deep - 1);
        let hand = hand.into_iter().map(|f| f.unwrap_or_else(always));
        said.push(Filter::any(hand));
        of.into()
      }
    }
    if deep > 0 && self.now(4) {
      me.not = if self.null(row, Ask::Not) {
        Presence::Null
      } else {
        let (of, hand) = self.issue(deep - 1);
        said.push(!hand.unwrap_or_else(always));
        Box::new(of).into()
      }
    }
    let n = self.dice.roll(9) as i64;
    let t = String::some(self.dice);
    if self.now(2) {
      let mut input = Ordered::default();
      says! { self, said, input at Issue::NO;
        with_ne Ne (n) => Issue::NO.ne(n);
        with_not_in NotIn (vec![n; 3]) => Issue::NO.not_in([n; 3]);
        with_le Le (n) => Issue::NO.le(n);
      }
      me.no = input.into()
    }
    if self.now(3) {
      let mut input = TextualOrNull::default();
      says! { self, said, input at Issue::TITLE;
        with_is_null IsNull (false) => Issue::TITLE.is_present();
        with_eq Eq (t.clone()) => Issue::TITLE.eq(t.clone());
        with_ends_with EndsWith (text(&t)) => Issue::TITLE.ends_with(&t);
      }
      me.title = input.into()
    }
    if self.now(3) {
      let mut input = ItemsOrNull::default();
      let some = vec![t.clone(); 1 + n as usize % 2];
      says! { self, said, input at Issue::TAGS;
        with_is_null IsNull (true) => Issue::TAGS.is_null();
        with_has Has (t.clone()) => Issue::TAGS.has(t.clone());
        with_has_all HasAll (some.clone()) => Issue::TAGS.has_all(some.clone());
        with_has_any HasAny (some.clone()) => Issue::TAGS.has_any(some.clone());
        with_within_set WithinSet (vec![t.clone()]) => Issue::TAGS.within_set([t.clone()]);
        with_none None (Textual::default().with_contains(text(&t))) =>
          Issue::TAGS.none(Issue::TAGS.item().contains(&t));
        with_is_empty IsEmpty (false) => Issue::TAGS.is_empty().not();
      }
      self.listed |= some.len() > 1 && matches!(input.has_all(), Presence::Value(_));
      me.tags = input.into()
    }
    if self.now(3) {
      let (city, mut input) = (Issue::FILED.then(Place::CITY), TextualOrNull::default());
      says! { self, said, input at city;
        with_differs_from DiffersFrom (t.clone()) => city.differs_from(t.clone());
        with_gt Gt (t.clone()) => city.gt(t.clone());
      }
      let city = input.into();
      me.filed = Presence::Value(PlaceFilter {
        city,
        ..PlaceFilter::default()
      })
    }
    if self.now(4) {
      let (mut input, end) = (StretchOrNull::default(), n + self.dice.roll(3) as i64);
      says! { self, said, input at Issue::SHIFT;
        with_overlaps Overlaps (Span::new(n, end)) => Issue::SHIFT.overlaps(n..end);
        with_encloses Encloses (Span::new(n, end)) => Issue::SHIFT.encloses(n..end);
        with_enclosed_by EnclosedBy (Span::new(n, end)) => Issue::SHIFT.enclosed_by(n..end);
      }
      me.shift = input.into()
    }
    if self.now(4) {
      let mut input = To::default();
      let name = Textual::default().with_starts_with(text(&t)).into();
      says! { self, said, input at Issue::PROJECT;
        with_is Is (ProjectFilter { name }) =>
          Issue::PROJECT.is(Project::NAME.starts_with(&t));
        with_is_found IsFound (true) => Issue::PROJECT.is_found();
      }
      me.project = input.into()
    }
    if deep > 0 && self.now(3) {
      let (parts, mut input) = (Issue::PARTS, Each::default());
      if self.null(at(parts), Ask::Any) {
        input = input.with_any(Presence::Null)
      } else {
        let (of, hand) = self.issue(deep - 1);
        input = input.with_any(of);
        said.push(parts.any(hand.unwrap_or_else(always)))
      }
      if self.now(3) {
        input = input.with_count(Ordered::default().with_lt(3).with_ne(1));
        said.push(parts.count().ne(1));
        said.push(parts.count().lt(3))
      }
      me.parts = Box::new(input).into()
    }
    let hand = (!said.is_empty()).then(|| Filter::all(said));
    (me, hand)
  }
}

#[test]
fn some_filter_is_the_one_that_a_hand_writes() {
  let mut dice = Dice(0x1F);
  let gate = Gate::trusted(&Settings::new());
  let (mut passed, mut refused) = (0, 0);
  for round in 0..600 {
    let mut client = Client::new(&mut dice, [0, 20][round % 2]);
    let (input, hand) = client.issue(3);
    match client.wrong {
      None => {
        alike(&read(&input), &hand.unwrap_or_else(Filter::always));
        passed += 1
      }
      Some(why) => {
        assert_eq!(heard(gate.read(&input), false).0, Some(why));
        refused += 1
      }
    }
  }
  assert!(passed > 300 && refused > 100, "{passed} {refused}")
}

/// Limits of which some are small.
fn some_limits(dice: &mut Dice) -> Limits {
  let mut limits = Limits::untrusted().with(Limit::Depth, 32);
  for which in [
    Limit::Nodes,
    Limit::Scopes,
    Limit::Items,
    Limit::Operands,
    Limit::OperandBytes,
    Limit::Bytes,
  ] {
    if dice.roll(3) == 0 {
      limits = limits.with(which, dice.roll(12) as u32)
    }
  }
  limits
}

/// What a gate lets pass is the same, whoever writes it: the reader counts nothing that is not
/// there in the end, but a filter that says nothing. And a client's `hasAll` is a list, whose items
/// are limited, where a hand has a condition for each.
#[test]
fn any_limits_say_the_same_of_an_input_and_of_a_hand() {
  let mut dice = Dice(0x11);
  let asked = RefCell::default();
  let policy = Heard {
    asked,
    refuses: false,
  };
  let (mut passed, mut refused) = (0, 0);
  for _ in 0..600 {
    let limits = some_limits(&mut dice);
    let mut client = Client::new(&mut dice, 0);
    let (input, hand) = client.issue(3);
    let Client { idle, listed, .. } = client;
    let settings = Settings::new().with_limits(limits);
    let gate = Gate::untrusted(&settings).with_policy(&policy);
    let one = gate.check(gate.read(&input)).err();
    let other = gate.check(hand.unwrap_or_else(Filter::always)).err();
    let pieces = gate.read_with(Global, |r| input.pieces(r, &mut dice)).0;
    let pieces = gate.check(pieces).err();
    assert_eq!(
      one.is_none(),
      pieces.is_none(),
      "{one:?} {pieces:?}\n{limits:?}"
    );
    let items = Rejection::Limit(LimitRejection::new(Limit::Items, limits.get(Limit::Items)));
    if one.is_none() || !idle && !(listed && one == Some(items)) {
      assert_eq!(
        one.is_none(),
        other.is_none(),
        "{one:?} {other:?}\n{limits:?}"
      )
    }
    for why in [one, other, pieces].into_iter().flatten() {
      assert!(matches!(why, Rejection::Limit(_)), "{why:?}")
    }
    if one.is_none() {
      passed += 1
    } else {
      refused += 1
    }
  }
  assert!(passed > 100 && refused > 100, "{passed} {refused}")
}

/// The operands, their bytes and the longest of them are counted as they are made, a prefix and a
/// range too, which are made of more than was sent. So the reader stops where whoever checks the
/// filter would.
#[test]
fn operands_are_counted_as_they_are_made() {
  fn holds(input: &impl FilterInput<Of = Issue>) {
    let (made, ..) = Gate::trusted(&Settings::new())
      .read(input)
      .into_asked()
      .unwrap()
      .into_parts();
    let (_, given, bytes) = made.into_parts();
    let long = given.iter().filter_map(|v| match v {
      Given::Value(v) => Some(Operand::len_of(v.get())),
      _ => None,
    });
    for (which, n) in [
      (Limit::Operands, given.len()),
      (Limit::OperandBytes, long.max().unwrap_or(0)),
      (Limit::Bytes, bytes),
    ] {
      let read = |most: u32| {
        let settings = Settings::new().with_limits(Limits::caps().with(which, most));
        Gate::untrusted(&settings).read(input).into_asked().err()
      };
      assert_eq!(read(n as u32), None, "{which}");
      if let Some(less) = (n as u32).checked_sub(1) {
        let over = Rejection::Limit(LimitRejection::new(which, less));
        assert_eq!(read(less), Some(over), "{which}")
      }
    }
  }
  let mut dice = Dice(0x4F);
  (0..300).for_each(|_| holds(&Client::new(&mut dice, 0).issue(3).0));
  // forwards, an instant, and backwards, which is refused where the filter is checked
  for of in [Span::new(1, 5), Span::new(3, 3), Span::new(5, 1)] {
    let all = StretchOrNull::<i64>::default;
    for input in [
      all().with_overlaps(of.clone()),
      all().with_encloses(of.clone()),
      all().with_enclosed_by(of),
    ] {
      holds(&Only(Issue::SHIFT, Presence::Value(input)))
    }
  }
  // the text behind a prefix can be longer than the prefix, and behind the last letter there is none
  for prefix in ["", "ab", "a\u{7F}", "a\u{10FFFF}", "\u{10FFFF}"] {
    let input = TextualOrNull::<String>::default().with_starts_with(text(prefix));
    holds(&Only(
      Issue::PROJECT.then(Project::NAME),
      Presence::Value(input),
    ))
  }
}

/// Behind what is refused nothing is made any more, and every limit counts as it does without.
#[test]
fn what_is_refused_changes_no_count() {
  let (mut dice, mut passed) = (Dice(0x2D), 0);
  for _ in 0..600 {
    let limits = some_limits(&mut dice);
    let (input, _) = Client::new(&mut dice, 0).issue(3);
    let over = |limits, refused: bool| {
      let settings = Settings::new().with_limits(limits);
      let request = Gate::untrusted(&settings).read_with(Global, |r| {
        if refused {
          r.unknown()
        }
        input.read(r)
      });
      match request.0.into_asked() {
        Err(Rejection::Limit(over)) => Some(over.which()),
        _ => None,
      }
    };
    let alone = over(limits, false);
    // what is refused is a node by itself
    let more = limits.with(Limit::Nodes, limits.get(Limit::Nodes) + 1);
    assert_eq!(alone, over(more, true), "{limits:?}");
    passed += usize::from(alone.is_none());
    // and to the node: the least limit that lets it pass
    let least = |refused| {
      let nodes = |n: &u32| Limits::caps().with(Limit::Nodes, *n);
      (0..).find(|n| over(nodes(n), refused).is_none())
    };
    assert_eq!(least(true), least(false).map(|n| n + 1))
  }
  assert!((100..500).contains(&passed), "{passed}")
}

/// A null in place of all that is said of a member, or in place of a group.
#[test]
fn a_whole_that_is_null_is_refused() {
  let none = IssueFilter::default;
  let row = FieldPath::new(Meta::of::<Issue>(), Steps::NONE);
  let cases = [
    (
      IssueFilter {
        no: Presence::Null,
        ..none()
      },
      null(at(Issue::NO), None),
      question("Issue.no", NULL),
    ),
    (
      IssueFilter {
        filed: Presence::Null,
        ..none()
      },
      null(at(Issue::FILED), None),
      question("Issue.filed", NULL),
    ),
    (
      IssueFilter {
        tags: Presence::Null,
        ..none()
      },
      null(at(Issue::TAGS), None),
      question("Issue.tags", inside(Quant::Any, false)),
    ),
    (
      IssueFilter {
        parts: Presence::Null,
        ..none()
      },
      null(at(Issue::PARTS), None),
      question("Issue.parts", inside(Quant::Any, false)),
    ),
    (
      IssueFilter {
        project: Presence::Null,
        ..none()
      },
      null(at(Issue::PROJECT), None),
      question("Issue.project", inside(Quant::Found, false)),
    ),
    (and(Presence::Null), null(row, Ask::And), String::new()),
    (or(Presence::Null), null(row, Ask::Or), String::new()),
    (
      IssueFilter {
        not: Presence::Null,
        ..none()
      },
      null(row, Ask::Not),
      String::new(),
    ),
  ];
  let gate = Gate::trusted(&Settings::new());
  for (input, why, asked) in cases {
    let (said, heard_of) = heard(gate.read(&input), false);
    assert_eq!(said, Some(why));
    // a group names no member, so there is nothing that the policy could be asked for
    let of: Vec<_> = heard_of.iter().map(|of| of.starts_with(&asked)).collect();
    assert_eq!(
      of,
      vec![true; usize::from(!asked.is_empty())],
      "{heard_of:?}"
    )
  }
}

/// A decoder may have one table of words for every level. Whichever of them has a null, the policy is
/// asked first, by a question of that level. A row is no member, so there is nothing to ask for.
#[test]
fn a_null_for_any_word_asks_what_can_be_asked_there() {
  type Read = fn(&mut Reader<'_, Issue>, Option<Ask>);
  let row = FieldPath::new(Meta::of::<Issue>(), Steps::NONE);
  let nulls = question("Issue.tags", NULL);
  let count = question("Issue.tags", inside(Quant::Count, false));
  let parts = question("Issue.parts", inside(Quant::Any, false));
  let cases: [(Read, FieldPath, &[&str]); 9] = [
    (|r, ask| r.null(ask), row, &[]),
    (
      |r, ask| _ = r.at(Issue::PARTS, |r| r.open_any(|r| r.null(ask))),
      row,
      &[&parts],
    ),
    (
      |r, ask| _ = r.at(Issue::NO, |r| r.null(ask)),
      at(Issue::NO),
      &["Issue.no: Test"],
    ),
    (
      |r, ask| _ = r.at(Issue::FILED, |r| r.null(ask)),
      at(Issue::FILED),
      &["Issue.filed: Test"],
    ),
    (
      |r, ask| _ = r.at(Issue::FILED, |r| r.open_members(|r| r.null(ask))),
      at(Issue::FILED),
      &["Issue.filed: Test"],
    ),
    (
      |r, ask| _ = r.at(Issue::TAGS, |r| r.null(ask)),
      at(Issue::TAGS),
      &["Issue.tags: Inside", &nulls],
    ),
    (
      |r, ask| _ = r.at(Issue::TAGS, |r| r.open_count(|r| r.null(ask))),
      at(Issue::TAGS),
      &[&count],
    ),
    (
      |r, ask| _ = r.at(Issue::PARTS, |r| r.null(ask)),
      at(Issue::PARTS),
      &["Issue.parts: Inside"],
    ),
    (
      |r, ask| _ = r.at(Issue::PROJECT, |r| r.null(ask)),
      at(Issue::PROJECT),
      &["Issue.project: Inside"],
    ),
  ];
  let gate = Gate::trusted(&Settings::new());
  for (read, of, may) in cases {
    let asked = |ask, refuses| heard(gate.read_with(Global, |r| read(r, ask)).0, refuses);
    let whole = asked(None, false).1;
    for ask in Ask::ALL.iter().copied() {
      let (why, one) = asked(Some(ask), false);
      assert_eq!(why, Some(null(of, ask)));
      assert_eq!(one.len(), usize::from(!may.is_empty()), "{ask}: {one:?}");
      let fits = one.iter().all(|q| may.iter().any(|may| q.starts_with(may)));
      assert!(fits, "{ask}: {one:?}");
      if let Ask::And | Ask::Or | Ask::Not = ask {
        assert_eq!(one, whole, "{ask}")
      }
      let refused = matches!(asked(Some(ask), true).0, Some(Rejection::Refused(_)));
      assert_eq!(refused, !may.is_empty(), "{ask}")
    }
  }
}

/// Behind what is refused all of it is still counted, and nothing is made any more.
#[test]
fn a_limit_is_said_before_a_null() {
  let settings = Settings::new().with_limits(Limits::caps().with(Limit::Items, 2));
  let gate = Gate::untrusted(&settings);
  let read = |n: i64| {
    let request = gate.read_with(Global, |r| {
      r.at(Issue::NO, |r| r.null(Some(Ask::Eq)));
      r.filter(|_| panic!("nothing is made of it"));
      let of = Presence::Value((0..n).collect::<Vec<_>>());
      r.at(Issue::NO, |r| r.is_in(&of));
    });
    heard(request.0, false).0
  };
  assert_eq!(read(2), Some(null(at(Issue::NO), Ask::Eq)));
  let over = LimitRejection::new(Limit::Items, 2);
  assert_eq!(read(3), Some(Rejection::Limit(over)))
}

/// Composites that hold themselves have no longest way, and a way has an end.
#[test]
fn a_way_has_so_many_steps() {
  let deep = |n: usize| {
    let leaf = DeepFilter {
      n: Ordered::default().with_eq(1).into(),
      ..DeepFilter::default()
    };
    (0..n).fold(leaf, |f, _| DeepFilter {
      inner: Box::new(f).into(),
      ..DeepFilter::default()
    })
  };
  let gate = Gate::trusted(&Settings::new());
  let read = |n| {
    let input = Only(Note::DEEP, Presence::Value(deep(n)));
    gate.read(&input).into_asked().err()
  };
  // the member that holds the first, and the one at the end
  assert_eq!(read(6), None);
  let over = LimitRejection::new(Limit::Steps, 8);
  assert_eq!(read(7), Some(Rejection::Limit(over)))
}

/// So many of what a limit counts, and an input that has them.
#[test]
fn a_limit_lets_pass_as_many_as_it_says() {
  type Has<'a> = &'a dyn Fn(usize) -> IssueFilter;
  let title = |input: TextualOrNull<String>| IssueFilter {
    title: input.into(),
    ..IssueFilter::default()
  };
  let tags = |input: ItemsOrNull<String, Textual<String>>| IssueFilter {
    tags: input.into(),
    ..IssueFilter::default()
  };
  let a = |n: usize| "a".repeat(n);
  let nested = |n: usize, f: fn(IssueFilter) -> IssueFilter, inside: IssueFilter| {
    (0..n).fold(inside, |inside, _| f(inside))
  };
  let many = |n: usize| (0..n as i64).map(no).collect::<Vec<_>>();
  let count = || IssueFilter {
    parts: Box::new(Each::default().with_count(Ordered::default().with_gt(1))).into(),
    ..IssueFilter::default()
  };
  let texts = TextualOrNull::<String>::default;
  let items = ItemsOrNull::<String, Textual<String>>::default;
  let cases: [(Limit, Has<'_>); 22] = [
    (Limit::Nodes, &|n| and(many(n))),
    (Limit::Nodes, &|n| or(many(n))),
    (Limit::Nodes, &|n| {
      and((0..n).map(|_| IssueFilter::default()).collect::<Vec<_>>())
    }),
    (Limit::Nodes, &|n| {
      or((0..n).map(|_| not(no(1))).collect::<Vec<_>>())
    }),
    // an `or` of none is no row, and that is a node
    (Limit::Nodes, &|n| IssueFilter {
      or: vec![].into(),
      ..and(many(n - 1))
    }),
    (Limit::Nodes, &|n| nested(n - 1, part, no(1))),
    (Limit::Depth, &|n| nested(n, |f| and(vec![f]), no(1))),
    (Limit::Depth, &|n| nested(n, |f| or(vec![f]), no(1))),
    (Limit::Depth, &|n| nested(n, not, no(1))),
    (Limit::Scopes, &|n| nested(n, part, no(1))),
    (Limit::Scopes, &|n| nested(n - 1, part, count())),
    (Limit::Scopes, &|n| {
      nested(n - 1, part, tags(items().with_is_empty(true)))
    }),
    (Limit::Scopes, &|n| {
      nested(n - 1, part, tags(items().with_has(a(1))))
    }),
    (Limit::Items, &|n| title(texts().with_is_in(vec![a(1); n]))),
    (Limit::Items, &|n| tags(items().with_has_all(vec![a(1); n]))),
    (Limit::Items, &|n| {
      tags(items().with_within_set(vec![a(1); n]))
    }),
    (Limit::Operands, &|n| and(many(n))),
    (Limit::OperandBytes, &|n| title(texts().with_eq(a(n)))),
    (Limit::OperandBytes, &|n| {
      title(texts().with_starts_with(text(&a(n))))
    }),
    (Limit::OperandBytes, &|n| {
      title(texts().with_differs_from(a(n)))
    }),
    (Limit::Bytes, &|n| title(texts().with_not_in(vec![a(1); n]))),
    (Limit::Bytes, &|n| {
      title(texts().with_eq(a(1)).with_contains(text(&a(n - 1))))
    }),
  ];
  for (which, has) in cases {
    for most in [3, 5] {
      let settings = Settings::new().with_limits(Limits::caps().with(which, most));
      let gate = Gate::untrusted(&settings);
      let read = |n| gate.read(&has(n)).into_asked().err();
      assert_eq!(read(most as usize), None, "{which}");
      let over = Rejection::Limit(LimitRejection::new(which, most));
      assert_eq!(read(most as usize + 1), Some(over), "{which}")
    }
  }
  // one value is a list of one, and so is the one that a member differs from
  let settings = Settings::new().with_limits(Limits::caps().with(Limit::Items, 0));
  let over = Rejection::Limit(LimitRejection::new(Limit::Items, 0));
  for one in [
    texts().with_eq(a(1)),
    texts().with_ne(a(1)),
    texts().with_differs_from(a(1)),
  ] {
    let read = Gate::untrusted(&settings).read(&title(one)).into_asked();
    assert_eq!(read.err(), Some(over))
  }
  // a pattern has a limit of its own, and a text that is looked for has not
  let settings = Settings::new().with_limits(Limits::caps().with(Limit::Pattern, 3));
  let gate = Gate::untrusted(&settings);
  let read = |input: Matching<Slug>| {
    let input = Only(Rare::SLUG, Presence::Value(input));
    gate.read(&input).into_asked().err()
  };
  let over = Rejection::Limit(LimitRejection::new(Limit::Pattern, 3));
  let slug = Matching::<Slug>::default;
  assert_eq!(read(slug().with_matches(text(&a(3)))), None);
  assert_eq!(read(slug().with_matches(text(&a(4)))), Some(over));
  assert_eq!(read(slug().with_contains(text(&a(4)))), None)
}

/// What an input says, as whoever decodes a message finds it: operator by operator in some order,
/// and a list by its items, with others between them.
trait Pieces<At> {
  fn pieces<A: Allocator + Clone>(&self, r: &mut Reader<'_, At, A>, dice: &mut Dice);
}

/// Part of a list.
enum Piece<'a, T> {
  Null,
  /// It is there, whatever comes.
  Open,
  Item(&'a T),
}

fn list<T>(of: &Presence<Vec<T>>) -> vec::IntoIter<Piece<'_, T>> {
  let of: Vec<_> = match of {
    Presence::Absent => vec![],
    Presence::Null => vec![Piece::Null],
    Presence::Value(of) => iter::once(Piece::Open)
      .chain(of.iter().map(Piece::Item))
      .collect(),
  };
  of.into_iter()
}

/// Each of these as often as it says, in some order.
fn turns(dice: &mut Dice, of: &[(&'static str, usize)]) -> Vec<&'static str> {
  let mut turns: Vec<_> = of
    .iter()
    .flat_map(|(name, n)| iter::repeat_n(*name, *n))
    .collect();
  for i in (1..turns.len()).rev() {
    turns.swap(i, dice.roll(i as u64 + 1) as usize)
  }
  turns
}

/// Each operator of an input at its turn: those with one operand, the lists, and the conditions on
/// one element.
macro_rules! pieces {
  ($(
    [$($of:tt)*] $input:ty, $at:ty: $($one:ident)*
    $([$($list:ident $list_open:ident $list_ask:ident)*])?
    $({$($each:ident $each_open:ident $each_ask:ident)*})?;
  )*) => { $(
    impl<$($of)*> Pieces<$at> for $input {
      fn pieces<A: Allocator + Clone>(&self, r: &mut Reader<'_, $at, A>, dice: &mut Dice) {
        $($(let mut $list = list(self.$list());)*)?
        let of = [
          $((stringify!($one), 1),)*
          $($((stringify!($list), $list.len()),)*)?
          $($((stringify!($each), 1),)*)?
        ];
        for turn in turns(dice, &of) {
          $(if turn == stringify!($one) {
            r.$one(self.$one())
          })*
          $($(if turn == stringify!($list) {
            match $list.next().unwrap() {
              Piece::Null => r.null(Some(Ask::$list_ask)),
              Piece::Open => _ = r.$list_open(),
              Piece::Item(v) => r.$list_open().push(v),
            }
          })*)?
          $($(if turn == stringify!($each) {
            match self.$each() {
              Presence::Absent => {}
              Presence::Null => r.null(Some(Ask::$each_ask)),
              Presence::Value(f) => _ = r.$each_open(|r| f.pieces(r, dice)),
            }
          })*)?
        }
      }
    }
  )* };
}

pieces! {
  [R, N] Ordered<i64>, Path<R, i64, N>:
    eq ne lt le gt ge [is_in open_in In not_in open_not_in NotIn];
  [] Ordered<i32>, Path<Item<i32>, i32, Never>:
    eq ne lt le gt ge [is_in open_in In not_in open_not_in NotIn];
  [R, N] Textual<String>, Path<R, String, N>:
    eq ne lt le gt ge starts_with ends_with contains ascii_ci
    [is_in open_in In not_in open_not_in NotIn];
  [R, N: CanBeNull] TextualOrNull<String>, Path<R, String, N>:
    is_null differs_from eq ne lt le gt ge starts_with ends_with contains ascii_ci
    [is_in open_in In not_in open_not_in NotIn];
  [R: Members, N: CanBeNull] ItemsOrNull<String, Textual<String>>, Path<R, List<String>, N>:
    is_null has is_empty
    [
      has_all open_has_all HasAll has_any open_has_any HasAny
      within_set open_within_set WithinSet
    ]
    {any open_any Any all open_all All none open_none None count open_count Count};
  [R: Members, N: CanBeNull] StretchOrNull<i64>, Path<R, Whole<Shift>, N>:
    is_null overlaps encloses enclosed_by;
  [R] Each<IssueFilter>, Link<R, Issue, Many>:
    is_empty
    {any open_any Any all open_all All none open_none None count open_count Count};
  [R] To<ProjectFilter>, Link<R, Project, One>: is_found {is open_is Is};
}

/// A member at its turn.
macro_rules! member {
  ($me:ident $r:ident $dice:ident $field:ident $at:expr) => {
    match &$me.$field {
      Presence::Absent => {}
      Presence::Null => _ = $r.at($at, |r| r.null(None)),
      Presence::Value(input) => _ = $r.at($at, |r| input.pieces(r, $dice)),
    }
  };
}

impl Pieces<Issue> for IssueFilter {
  fn pieces<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>, dice: &mut Dice) {
    let (mut and, mut or) = (list(&self.and), list(&self.or));
    let members = [
      "not", "no", "title", "tags", "filed", "shift", "project", "parts", "overdue",
    ];
    let mut of: Vec<_> = members.map(|name| (name, 1)).into();
    of.extend([("and", and.len()), ("or", or.len())]);
    for turn in turns(dice, &of) {
      match turn {
        "and" => match and.next().unwrap() {
          Piece::Null => r.null(Some(Ask::And)),
          Piece::Open => _ = r.open_and(),
          Piece::Item(f) => _ = r.open_and().entry(|r| f.pieces(r, dice)),
        },
        "or" => match or.next().unwrap() {
          Piece::Null => r.null(Some(Ask::Or)),
          Piece::Open => _ = r.open_or(),
          Piece::Item(f) => _ = r.open_or().entry(|r| f.pieces(r, dice)),
        },
        "not" => match &self.not {
          Presence::Absent => {}
          Presence::Null => r.null(Some(Ask::Not)),
          Presence::Value(f) => _ = r.open_not(|r| f.pieces(r, dice)),
        },
        "no" => member!(self r dice no Issue::NO),
        "title" => member!(self r dice title Issue::TITLE),
        "tags" => member!(self r dice tags Issue::TAGS),
        "filed" => member!(self r dice filed Issue::FILED),
        "shift" => member!(self r dice shift Issue::SHIFT),
        "project" => member!(self r dice project Issue::PROJECT),
        "parts" => member!(self r dice parts Issue::PARTS),
        _ => {
          if let Presence::Value(now) = &self.overdue {
            r.filter(|alloc| Issue::SHIFT.then(Shift::END).within(alloc).lt(*now))
          }
        }
      }
    }
  }
}

impl<N> Pieces<Path<Issue, Whole<Place>, N>> for PlaceFilter {
  fn pieces<A: Allocator + Clone>(
    &self,
    r: &mut Reader<'_, Path<Issue, Whole<Place>, N>, A>,
    dice: &mut Dice,
  ) {
    r.open_members(|r| member!(self r dice city Place::CITY));
  }
}

impl Pieces<Project> for ProjectFilter {
  fn pieces<A: Allocator + Clone>(&self, r: &mut Reader<'_, Project, A>, dice: &mut Dice) {
    member!(self r dice name Project::NAME)
  }
}

/// What a request asks, where no limit was passed and there was memory.
#[track_caller]
fn filter<E>(request: Request<E>) -> Filter<E> {
  let (made, ..) = request.into_asked().unwrap().into_parts();
  RawFilter(Ok(made)).into()
}

/// Whoever decodes a message and builds no struct out of it asks the same, in whatever order the
/// message has it.
#[test]
fn piece_by_piece_it_is_the_same_filter() {
  let mut dice = Dice(0x91);
  let gate = Gate::trusted(&Settings::new());
  let (mut passed, mut refused) = (0, 0);
  for round in 0..600 {
    let mut client = Client::new(&mut dice, [0, 20][round % 2]);
    let (input, _) = client.issue(3);
    let wrong = client.wrong;
    let (pieces, ()) = gate.read_with(Global, |r| input.pieces(r, &mut dice));
    if wrong.is_none() {
      assert_eq!(unordered(&filter(pieces)), unordered(&read(&input)));
      passed += 1
    } else {
      // which of several nulls is the first follows from the order
      let why = heard(pieces, false).0;
      assert!(matches!(why, Some(Rejection::Null(_))), "{why:?}");
      refused += 1
    }
  }
  assert!(passed > 300 && refused > 100, "{passed} {refused}")
}

/// `asciiCi` is said of what came before it too, a list and the end of a prefix among them.
#[test]
fn a_text_is_folded_whenever_that_is_said() {
  let title = Issue::TITLE;
  let a = || String::from("aB");
  let mut input = TextualOrNull::default()
    .with_eq(a())
    .with_not_in(vec![a(), String::from("C")])
    .with_starts_with(text("Zz"))
    .with_ends_with(text("aB"))
    .with_differs_from(a())
    .with_ascii_ci(true);
  let hand = Filter::all([
    title.ascii_ci().ne(a()).or(title.is_null()),
    title.ascii_ci().eq(a()),
    title.ascii_ci().starts_with("Zz"),
    title.ascii_ci().ends_with("aB"),
    title.ascii_ci().not_in([a(), "C".into()]),
  ]);
  let (mut dice, gate) = (Dice(0xC1), Gate::trusted(&Settings::new()));
  for _ in 0..60 {
    let read = |r: &mut Reader<'_, Issue>| r.at(title, |r| input.pieces(r, &mut dice));
    let (request, _) = gate.read_with(Global, read);
    assert_eq!(unordered(&filter(request)), unordered(&hand));
  }
  // what cannot be folded is refused by its name, whatever is wrong behind it, and nothing before it is
  input = input.with_ge(a());
  let ge = Rejection::Unfolded(UnfoldedRejection::new(at(title), Ask::Ge));
  for _ in 0..60 {
    let read = |r: &mut Reader<'_, Issue>| {
      r.at(title, |r| {
        input.pieces(r, &mut dice);
        r.contains(&Presence::<String>::Null)
      })
    };
    assert_eq!(heard(gate.read_with(Global, read).0, false).0, Some(ge))
  }
}

/// It is refused where it stands, by what has it, and not before the policy has let that be asked.
#[test]
fn a_name_that_nobody_knows_is_refused_where_it_stands() {
  type Read = fn(&mut Reader<'_, Issue>);
  let field = |way| FieldPath::new(Meta::of::<Issue>(), way);
  let project = FieldPath::new(Meta::of::<Project>(), Steps::NONE);
  let cases: [(Read, FieldPath, Option<String>); 7] = [
    (|r| r.unknown(), field(Steps::NONE), None),
    (
      |r| _ = r.at(Issue::NO, |r| r.unknown()),
      at(Issue::NO),
      Some(question("Issue.no", NULL)),
    ),
    (
      |r| _ = r.at(Issue::FILED, |r| r.open_members(|r| r.unknown())),
      at(Issue::FILED),
      Some(question("Issue.filed", NULL)),
    ),
    (
      |r| _ = r.at(Issue::PARTS, |r| r.unknown()),
      at(Issue::PARTS),
      Some(question("Issue.parts", inside(Quant::Any, false))),
    ),
    (
      |r| _ = r.at(Issue::PARTS, |r| r.open_count(|r| r.unknown())),
      at(Issue::PARTS),
      Some(question("Issue.parts", inside(Quant::Count, false))),
    ),
    (
      |r| _ = r.at(Issue::PROJECT, |r| r.unknown()),
      at(Issue::PROJECT),
      Some(question("Issue.project", inside(Quant::Found, false))),
    ),
    (
      |r| _ = r.at(Issue::PROJECT, |r| r.open_is(|r| r.unknown())),
      project,
      Some(question("Issue.project", inside(Quant::Is, false))),
    ),
  ];
  let gate = Gate::trusted(&Settings::new());
  for (read, of, asked) in cases {
    let request = || gate.read_with(Global, read).0;
    let (why, heard_of) = heard(request(), false);
    assert_eq!(why, Some(Rejection::Unknown(UnknownRejection::new(of))));
    assert_eq!(heard_of.len(), asked.iter().len(), "{heard_of:?}");
    for (heard_of, asked) in heard_of.iter().zip(&asked) {
      assert!(heard_of.starts_with(asked), "{heard_of}")
    }
    let (why, _) = heard(request(), true);
    let refused = matches!(why, Some(Rejection::Refused(_)));
    assert_eq!(refused, asked.is_some(), "{why:?}")
  }
}

/// A list grows by its items, and is not longer than the limit whatever its sender says.
#[test]
fn a_list_is_held_item_by_item() {
  let settings = Settings::new().with_limits(Limits::caps().with(Limit::Items, 5));
  let gate = Gate::untrusted(&settings);
  let read = |n: i64, hint: usize| {
    gate.read_with(Global, |r| {
      r.at(Issue::NO, |r| {
        let mut list = r.open_in();
        list.reserve(hint);
        let room = list.list.room();
        (0..n).for_each(|n| list.push(&n));
        (room, r.is_over())
      })
    })
  };
  let (five, room) = read(5, usize::MAX);
  assert_eq!(
    room.map(|(room, over)| (room < 100, over)),
    Some((true, false))
  );
  alike(&filter(five), &Issue::NO.is_in(0..5));
  let over = Rejection::Limit(LimitRejection::new(Limit::Items, 5));
  let (six, room) = read(6, 0);
  assert_eq!(room, Some((0, true)));
  assert_eq!(six.into_asked().err(), Some(over));
  // none of them: no row, and it has to be said
  alike(&filter(read(0, 0).0), &Issue::NO.is_in([]));
  // all lists together have no more room than one may, and whoever fills them gets it all
  let settings = Settings::new().with_limits(
    Limits::caps()
      .with(Limit::Items, 5)
      .with(Limit::Operands, 15),
  );
  let gate = Gate::untrusted(&settings);
  let rooms = |hint: usize, items: i64| {
    let mut rooms = vec![];
    let _ = gate.read_with(Global, |r| {
      for _ in 0..5 {
        _ = r.at(Issue::NO, |r| {
          let mut list = r.open_in();
          list.reserve(hint);
          rooms.push(list.list.room());
          (0..items).for_each(|n| list.push(&n))
        })
      }
    });
    rooms
  };
  assert_eq!(rooms(usize::MAX, 0), [5, 5, 5, 0, 0]);
  assert_eq!(rooms(5, 5)[..3], [5, 5, 5]);
  // each value of `hasAll` is a condition, so its list keeps none
  let (_, room) = gate.read_with(Global, |r| {
    r.at(Issue::TAGS, |r| {
      let mut list = r.open_has_all();
      list.reserve(5);
      list.list.room()
    })
  });
  assert_eq!(room, Some(0));
  // a list is there once it is opened, and `hasAll` is a condition for each item
  type Tags<'r> = Reader<'r, Path<Issue, List<String>, Maybe>>;
  let tags = |open: fn(&mut Tags<'_>)| {
    let (request, _) = gate.read_with(Global, |r| r.at(Issue::TAGS, open));
    filter(request)
  };
  alike(&tags(|r| _ = r.open_has_all()), &Filter::always());
  alike(&tags(|r| _ = r.open_has_any()), &Issue::TAGS.has_any([]));
  alike(
    &tags(|r| _ = r.open_within_set()),
    &Issue::TAGS.within_set([]),
  )
}

/// Once a limit is passed nothing is read any more, and whoever reads is told.
#[test]
fn nothing_is_read_behind_a_limit() {
  let settings = Settings::new().with_limits(Limits::caps().with(Limit::Nodes, 1));
  let gate = Gate::untrusted(&settings);
  let never = |_: &mut Reader<'_, Issue>| panic!("it is read");
  let (request, ()) = gate.read_with(Global, |r| {
    r.at(Issue::NO, |r| r.eq(&Presence::Value(1)));
    assert!(!r.is_over());
    // a null is no way out: it is one operator more
    r.at(Issue::NO, |r| r.null(Some(Ask::Ne)));
    assert!(r.is_over());
    assert_eq!(r.at(Issue::NO, |_| panic!("it is read")), None::<()>);
    assert_eq!(r.open_not(never), None::<()>);
    assert_eq!(r.open_and().entry(never), None::<()>);
    assert_eq!(r.open_or().entry(never), None::<()>);
    r.filter(|_| panic!("it is asked"))
  });
  let over = Rejection::Limit(LimitRejection::new(Limit::Nodes, 1));
  assert_eq!(request.into_asked().err(), Some(over))
}

/// An operator that does not fold is refused by its name, and one that stands behind a limit by the
/// limit.
#[test]
fn a_limit_is_said_before_what_does_not_fold() {
  let settings = Settings::new().with_limits(Limits::caps().with(Limit::Nodes, 1));
  let gate = Gate::untrusted(&settings);
  let read = |before: &str| {
    let request = gate.read_with(Global, |r| {
      r.at(Issue::TITLE, |r| {
        r.ascii_ci(&Presence::Value(true));
        before
          .chars()
          .for_each(|c| r.contains(&Presence::Value(c.encode_utf8(&mut [0; 4]))));
        r.lt(&Presence::<String>::Value("a".into()))
      })
    });
    heard(request.0, false).0
  };
  let lt = UnfoldedRejection::new(at(Issue::TITLE), Ask::Lt);
  assert_eq!(read(""), Some(Rejection::Unfolded(lt)));
  let over = LimitRejection::new(Limit::Nodes, 1);
  assert_eq!(read("a"), Some(Rejection::Limit(over)));
  assert_eq!(read("abc"), Some(Rejection::Limit(over)))
}

/// A service may let a client ask less than an input of cribble's has.
#[test]
fn an_input_may_have_fewer_operators() {
  struct ById(Presence<i64>);

  impl<'t, R, N> Operators<'t, Path<R, i64, N>> for ById {
    fn read<A: Allocator + Clone>(&'t self, r: &mut Reader<'_, Path<R, i64, N>, A>) {
      r.eq(&self.0)
    }
  }

  let by = Only(Issue::NO, ById(3.into()).into());
  alike(&read(&by), &Issue::NO.eq(3))
}

/// An absent filter inside a group or quantifier is no condition, while still counting against the
/// node limit. An empty `Value` keeps its meaning, and `Null` stays refused.
#[test]
fn absent_filters_are_skipped_and_still_counted() {
  #[derive(Default)]
  struct OptionalFilter {
    and: Presence<Vec<Presence<IssueFilter>>>,
    or: Presence<Vec<Presence<IssueFilter>>>,
    not: Presence<Presence<IssueFilter>>,
    #[expect(clippy::vec_box, reason = "tests boxed absent entries inside `or`")]
    boxed_or: Presence<Vec<Box<Presence<IssueFilter>>>>,
    boxed_not: Presence<Box<Presence<IssueFilter>>>,
    project: Presence<To<Presence<ProjectFilter>>>,
    boxed_project: Presence<To<Box<Presence<ProjectFilter>>>>,
    parts: Presence<Each<Presence<IssueFilter>>>,
    boxed_parts: Presence<Each<Box<Presence<IssueFilter>>>>,
  }

  impl FilterInput for OptionalFilter {
    type Of = Issue;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
      r.and(&self.and);
      r.or(&self.or);
      r.not(&self.not);
      r.or(&self.boxed_or);
      r.not(&self.boxed_not);
      r.member(Issue::PROJECT, &self.project);
      r.member(Issue::PROJECT, &self.boxed_project);
      r.member(Issue::PARTS, &self.parts);
      r.member(Issue::PARTS, &self.boxed_parts)
    }
  }

  let (every, never) = (Filter::<Issue>::always, Filter::<Issue>::never);
  let empty = IssueFilter::default;
  let empty_project = || ProjectFilter {
    name: Presence::Absent,
  };

  // `or` drops absent entries; an `or` whose entries are all absent matches no row.
  let or_of = |items| OptionalFilter {
    or: Presence::Value(items),
    ..OptionalFilter::default()
  };
  alike(
    &read(&or_of(vec![Presence::Value(no(7)), Presence::Absent])),
    &Issue::NO.eq(7),
  );
  alike(&read(&or_of(vec![Presence::Absent])), &never());
  alike(
    &read(&or_of(vec![Presence::Absent, Presence::Absent])),
    &never(),
  );
  alike(
    &read(&or_of(vec![
      Presence::Value(no(7)),
      Presence::Value(empty()),
    ])),
    &Issue::NO.eq(7).or(every()),
  );
  alike(
    &read(&OptionalFilter {
      boxed_or: Presence::Value(vec![
        Box::new(Presence::Value(no(7))),
        Box::new(Presence::Absent),
      ]),
      ..OptionalFilter::default()
    }),
    &Issue::NO.eq(7),
  );
  alike(
    &read(&OptionalFilter {
      boxed_or: Presence::Value(vec![Box::new(Presence::Absent)]),
      ..OptionalFilter::default()
    }),
    &never(),
  );

  // `and` drops absent entries.
  let and_of = |items| OptionalFilter {
    and: Presence::Value(items),
    ..OptionalFilter::default()
  };
  alike(&read(&and_of(vec![Presence::Absent])), &every());
  alike(
    &read(&and_of(vec![
      Presence::Value(no(1)),
      Presence::Absent,
      Presence::Value(no(2)),
    ])),
    &Issue::NO.eq(1).and(Issue::NO.eq(2)),
  );

  // `not` of an absent filter is no condition; `not` of an empty `Value` stays no row.
  alike(
    &read(&OptionalFilter {
      not: Presence::Value(Presence::Absent),
      ..OptionalFilter::default()
    }),
    &every(),
  );
  alike(
    &read(&OptionalFilter {
      boxed_not: Presence::Value(Box::new(Presence::Absent)),
      ..OptionalFilter::default()
    }),
    &every(),
  );
  alike(
    &read(&OptionalFilter {
      not: Presence::Value(Presence::Value(empty())),
      ..OptionalFilter::default()
    }),
    &every().not(),
  );

  // Relations to one and to many leave absent filters out, keeping empty `Value` intact.
  fn present<T>(v: T) -> Presence<T> {
    Presence::Value(v)
  }
  alike(
    &read(&OptionalFilter {
      project: To::default()
        .with_is(present(Presence::<ProjectFilter>::Absent))
        .into(),
      ..OptionalFilter::default()
    }),
    &every(),
  );
  alike(
    &read(&OptionalFilter {
      boxed_project: To::default().with_is(Box::new(Presence::Absent)).into(),
      ..OptionalFilter::default()
    }),
    &every(),
  );
  alike(
    &read(&OptionalFilter {
      project: To::default()
        .with_is(present(Presence::Value(empty_project())))
        .into(),
      ..OptionalFilter::default()
    }),
    &Issue::PROJECT.is(Filter::always()),
  );
  alike(
    &read(&OptionalFilter {
      parts: Each::default()
        .with_any(present(Presence::<IssueFilter>::Absent))
        .with_all(present(Presence::<IssueFilter>::Absent))
        .with_none(present(Presence::<IssueFilter>::Absent))
        .into(),
      ..OptionalFilter::default()
    }),
    &every(),
  );
  alike(
    &read(&OptionalFilter {
      boxed_parts: Each::default().with_any(Box::new(Presence::Absent)).into(),
      ..OptionalFilter::default()
    }),
    &every(),
  );
  alike(
    &read(&OptionalFilter {
      parts: Each::default()
        .with_any(present(Presence::Value(empty())))
        .into(),
      ..OptionalFilter::default()
    }),
    &Issue::PARTS.any(every()),
  );
  alike(
    &read(&OptionalFilter {
      parts: Each::default()
        .with_all(present(Presence::Value(empty())))
        .into(),
      ..OptionalFilter::default()
    }),
    &Issue::PARTS.all(every()),
  );
  alike(
    &read(&OptionalFilter {
      parts: Each::default()
        .with_none(present(Presence::Value(empty())))
        .into(),
      ..OptionalFilter::default()
    }),
    &Issue::PARTS.none(every()),
  );

  // Collections of composites leave absent composite filters out too.
  let shifts = Rare::SHIFTS;
  let absent_shifts = EachOrNull::<Presence<ShiftFilter>>::default()
    .with_any(present(Presence::<ShiftFilter>::Absent))
    .with_all(present(Presence::<ShiftFilter>::Absent))
    .with_none(present(Presence::<ShiftFilter>::Absent));
  alike(
    &read(&Only(shifts, absent_shifts.into())),
    &Filter::always(),
  );
  let boxed_absent_shifts =
    EachOrNull::<Box<Presence<ShiftFilter>>>::default().with_any(Box::new(Presence::Absent));
  alike(
    &read(&Only(shifts, boxed_absent_shifts.into())),
    &Filter::always(),
  );
  let empty_shift = || present(Presence::Value(ShiftFilter::default()));
  alike(
    &read(&Only(
      shifts,
      EachOrNull::<Presence<ShiftFilter>>::default()
        .with_any(empty_shift())
        .into(),
    )),
    &shifts.any(Filter::always()),
  );
  alike(
    &read(&Only(
      shifts,
      EachOrNull::<Presence<ShiftFilter>>::default()
        .with_all(empty_shift())
        .into(),
    )),
    &shifts.all(Filter::always()),
  );
  alike(
    &read(&Only(
      shifts,
      EachOrNull::<Presence<ShiftFilter>>::default()
        .with_none(empty_shift())
        .into(),
    )),
    &shifts.none(Filter::always()),
  );

  // `Null` stays refused everywhere, named by its group and without `isNull: true`.
  let gate = Gate::trusted(&Settings::new());
  let issue_row = FieldPath::new(Meta::of::<Issue>(), Steps::NONE);
  let project_row = FieldPath::new(Meta::of::<Project>(), Steps::NONE);
  for (refused, want_field, want_ask) in [
    (or_of(vec![Presence::Null]), issue_row, Ask::Or),
    (and_of(vec![Presence::Null]), issue_row, Ask::And),
    (
      OptionalFilter {
        not: Presence::Value(Presence::Null),
        ..OptionalFilter::default()
      },
      issue_row,
      Ask::Not,
    ),
    (
      OptionalFilter {
        project: To::default()
          .with_is(present(Presence::<ProjectFilter>::Null))
          .into(),
        ..OptionalFilter::default()
      },
      project_row,
      Ask::Is,
    ),
    (
      OptionalFilter {
        parts: Each::default()
          .with_any(present(Presence::<IssueFilter>::Null))
          .into(),
        ..OptionalFilter::default()
      },
      issue_row,
      Ask::Any,
    ),
    (
      OptionalFilter {
        parts: Each::default()
          .with_all(present(Presence::<IssueFilter>::Null))
          .into(),
        ..OptionalFilter::default()
      },
      issue_row,
      Ask::All,
    ),
    (
      OptionalFilter {
        parts: Each::default()
          .with_none(present(Presence::<IssueFilter>::Null))
          .into(),
        ..OptionalFilter::default()
      },
      issue_row,
      Ask::None,
    ),
  ] {
    let why = heard(gate.read(&refused), false).0.unwrap();
    assert_eq!(why, null(want_field, want_ask));
    let text = format!("{why}");
    assert!(
      text.contains(&format!("`{want_ask}`")) && !text.contains("isNull: true"),
      "{text}"
    );
  }
  let null_shift = Only(
    shifts,
    EachOrNull::<Presence<ShiftFilter>>::default()
      .with_any(present(Presence::<ShiftFilter>::Null))
      .into(),
  );
  let why = heard(gate.read(&null_shift), false).0.unwrap();
  assert_eq!(why, null(at(shifts), Ask::Any));
  let text = format!("{why}");
  assert!(
    text.contains("`any`") && !text.contains("isNull: true"),
    "{text}"
  );

  // A member null inside a group still names the member and keeps the `isNull: true` guidance.
  let member_null_in_and = and_of(vec![Presence::Value(IssueFilter {
    no: Presence::Null,
    ..IssueFilter::default()
  })]);
  let why = heard(gate.read(&member_null_in_and), false).0.unwrap();
  assert_eq!(why, null(at(Issue::NO), None));
  assert!(format!("{why}").contains("isNull: true"), "{why}");

  // `open_count` names `count` on an unqualified null without `isNull: true`, and still asks the
  // policy for `Use::Inside(Count)` before refusing the null.
  let count_null = || {
    gate
      .read_with(Global, |r| {
        r.at(Issue::PARTS, |r| {
          r.open_count(|r| r.null(None));
        });
      })
      .0
  };
  let (why, asked) = heard(count_null(), false);
  let why = why.unwrap();
  assert_eq!(why, null(at(Issue::PARTS), Ask::Count));
  let text = format!("{why}");
  assert!(
    text.contains("`count`") && !text.contains("isNull: true"),
    "{text}"
  );
  let want = question(
    "Issue.parts",
    Use::Inside(InsideUse::new(Quant::Count, false)),
  );
  assert_eq!(asked.len(), 1, "{asked:?}");
  assert!(asked[0].starts_with(&want), "{asked:?}");
  let (refused, asked_refused) = heard(count_null(), true);
  assert_eq!(asked_refused, asked);
  assert!(
    matches!(refused, Some(Rejection::Refused(_))),
    "{refused:?}"
  );

  // Absent entries still count against `Limit::Nodes`.
  let one_node = Settings::new().with_limits(Limits::caps().with(Limit::Nodes, 1));
  let gate_one = Gate::untrusted(&one_node);
  let over_one = Rejection::Limit(LimitRejection::new(Limit::Nodes, 1));
  assert!(
    gate_one
      .read(&or_of(vec![Presence::Absent]))
      .into_asked()
      .is_ok()
  );
  assert_eq!(
    gate_one
      .read(&or_of(vec![Presence::Absent, Presence::Absent]))
      .into_asked()
      .err(),
    Some(over_one)
  );
  assert!(
    gate_one
      .read(&and_of(vec![Presence::Absent]))
      .into_asked()
      .is_ok()
  );
  assert_eq!(
    gate_one
      .read(&and_of(vec![Presence::Absent, Presence::Absent]))
      .into_asked()
      .err(),
    Some(over_one)
  );

  let zero_nodes = Settings::new().with_limits(Limits::caps().with(Limit::Nodes, 0));
  let gate_zero = Gate::untrusted(&zero_nodes);
  let over_zero = Rejection::Limit(LimitRejection::new(Limit::Nodes, 0));
  for over_case in [
    OptionalFilter {
      not: Presence::Value(Presence::Absent),
      ..OptionalFilter::default()
    },
    OptionalFilter {
      project: To::default()
        .with_is(present(Presence::<ProjectFilter>::Absent))
        .into(),
      ..OptionalFilter::default()
    },
    OptionalFilter {
      parts: Each::default()
        .with_any(present(Presence::<IssueFilter>::Absent))
        .into(),
      ..OptionalFilter::default()
    },
    OptionalFilter {
      parts: Each::default()
        .with_all(present(Presence::<IssueFilter>::Absent))
        .into(),
      ..OptionalFilter::default()
    },
    OptionalFilter {
      parts: Each::default()
        .with_none(present(Presence::<IssueFilter>::Absent))
        .into(),
      ..OptionalFilter::default()
    },
  ] {
    assert_eq!(
      gate_zero.read(&over_case).into_asked().err(),
      Some(over_zero)
    )
  }
  for shift_case in [
    EachOrNull::<Presence<ShiftFilter>>::default()
      .with_any(present(Presence::<ShiftFilter>::Absent)),
    EachOrNull::<Presence<ShiftFilter>>::default()
      .with_all(present(Presence::<ShiftFilter>::Absent)),
    EachOrNull::<Presence<ShiftFilter>>::default()
      .with_none(present(Presence::<ShiftFilter>::Absent)),
  ] {
    assert_eq!(
      gate_zero
        .read(&Only(shifts, shift_case.into()))
        .into_asked()
        .err(),
      Some(over_zero)
    )
  }
}

/// An incomplete `Span` still measures whichever end is present, so a limit beats the missing-end
/// null refusal.
#[test]
fn incomplete_span_reports_limit_before_missing_end() {
  members!(Window: Anywhere {
    0 START start: String => String, Never;
    1 END end: String => String, Never;
  } []);

  impl Composite for Window {
    type Ops = ops::Ordered;
  }

  impl Ranged for Window {
    type Point = String;
    const START: Path<Self, String> = Window::START;
    const END: Path<Self, String> = Window::END;
  }

  members!(Event: Ready {
    0 ID id: i64 => i64, Never;
    1 WINDOW window: Window => Whole<Window>, Never;
  } []);
  keyed!(Event, i64, (ID: i64));

  let settings = Settings::new().with_limits(Limits::untrusted().with(Limit::OperandBytes, 1));
  let gate = Gate::untrusted(&settings);
  let over = Rejection::Limit(LimitRejection::new(Limit::OperandBytes, 1));

  for span in [
    Span::default().with_start(String::from("ab")),
    Span::default()
      .with_start(String::from("ab"))
      .with_end(Presence::Null),
    Span::default().with_end(String::from("ab")),
    Span::default()
      .with_start(Presence::Null)
      .with_end(String::from("ab")),
  ] {
    for input in [
      Stretch::default().with_overlaps(span.clone()),
      Stretch::default().with_encloses(span.clone()),
      Stretch::default().with_enclosed_by(span),
    ] {
      let req = gate.read(&Only(Event::WINDOW, Presence::Value(input)));
      assert_eq!(gate.check(req).err(), Some(over));
    }
  }

  // Within the byte limit, the missing end is still reported as a null refusal.
  let small = Stretch::default().with_overlaps(Span::default().with_start(String::from("a")));
  let err = gate
    .check(gate.read(&Only(Event::WINDOW, Presence::Value(small))))
    .unwrap_err();
  assert!(matches!(err, Rejection::Null(_)), "{err:?}");
}

/// A configured `Limit::Steps` below 8 is enforced during reading, so it beats an earlier null.
#[test]
fn configured_steps_limit_beats_earlier_null() {
  let settings = Settings::new().with_limits(Limits::untrusted().with(Limit::Steps, 1));
  let gate = Gate::untrusted(&settings);
  let over = Rejection::Limit(LimitRejection::new(Limit::Steps, 1));

  let filter = IssueFilter {
    no: Presence::Null,
    filed: PlaceFilter {
      city: TextualOrNull::default()
        .with_eq(String::from("here"))
        .into(),
      ..PlaceFilter::default()
    }
    .into(),
    ..IssueFilter::default()
  };
  assert_eq!(gate.read(&filter).into_asked().err(), Some(over));
  assert_eq!(gate.check(gate.read(&filter)).err(), Some(over));

  // Allowing 2 steps lets the path pass so the earlier null is reported.
  let two = Settings::new().with_limits(Limits::untrusted().with(Limit::Steps, 2));
  let err = Gate::untrusted(&two)
    .check(Gate::untrusted(&two).read(&filter))
    .unwrap_err();
  assert!(matches!(err, Rejection::Null(_)), "{err:?}");
}

/// Measuring a whole composite operand stops walking its members as soon as a limit is crossed.
#[test]
fn composite_operand_stops_reading_members_at_limit() {
  use core::cell::Cell as StdCell;

  struct Watched {
    first: String,
    second: String,
    calls_0: StdCell<usize>,
    calls_1: StdCell<usize>,
  }

  impl Row for Watched {
    type Of = Self;

    fn cell(&self, member: u16) -> Cell<'_> {
      match member {
        0 => {
          self.calls_0.set(self.calls_0.get() + 1);
          Cell::Value(ValueRef::Text(&self.first))
        }
        1 => {
          self.calls_1.set(self.calls_1.get() + 1);
          Cell::Value(ValueRef::Text(&self.second))
        }
        _ => Cell::Null,
      }
    }

    fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
      None
    }
  }

  impl Members for Watched {
    type Guarding = Anywhere;
    const PARTS: Parts = Parts::new(
      "Watched",
      &[
        Path::<Self, String>::new(0).named("first"),
        Path::<Self, String>::new(1).named("second"),
      ],
      &[],
    );
  }

  impl Composite for Watched {
    type Ops = ops::Equal;
  }

  struct Holder {
    id: i64,
    watched: Watched,
  }

  impl Holder {
    const ID: Path<Self, i64> = Path::new(0);
    const WATCHED: Path<Self, Whole<Watched>> = Path::new(1);
  }

  impl Row for Holder {
    type Of = Self;

    fn cell(&self, member: u16) -> Cell<'_> {
      match member {
        0 => Cell::Value(Number::int(self.id.into()).into()),
        1 => Cell::Row(&self.watched),
        _ => Cell::Null,
      }
    }

    fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
      None
    }
  }

  impl Members for Holder {
    type Guarding = Ready;
    const PARTS: Parts = Parts::new(
      "Holder",
      &[Self::ID.named("id"), Self::WATCHED.named("watched")],
      &[],
    );
  }

  impl Entity for Holder {
    type Key = i64;
    type KeyPaths = (Path<Self, i64>,);
    const KEY: Self::KeyPaths = (Self::ID,);
  }

  let settings = Settings::new().with_limits(Limits::untrusted().with(Limit::OperandBytes, 2));
  let gate = Gate::untrusted(&settings);
  let input = Only(
    Holder::WATCHED,
    Presence::Value(Equal::<Watched>::default().with_eq(Watched {
      first: String::from("oversized"),
      second: String::from("ok"),
      calls_0: StdCell::new(0),
      calls_1: StdCell::new(0),
    })),
  );
  let err = gate.check(gate.read(&input)).unwrap_err();
  assert_eq!(
    err,
    Rejection::Limit(LimitRejection::new(Limit::OperandBytes, 2))
  );
  let Presence::Value(eq_input) = &input.1 else {
    unreachable!()
  };
  let Presence::Value(watched) = eq_input.eq() else {
    unreachable!()
  };
  assert_eq!(watched.calls_0.get(), 1);
  assert_eq!(watched.calls_1.get(), 0);
}
