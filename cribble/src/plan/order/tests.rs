use super::*;
use crate::{
  Cell, Composite, Entity, Members, Parts, Path, Row, SortKey, Whole,
  fixture::{ONE_OF_EACH, entities::*, n},
  guard::{Anywhere, Ready},
  input::{Direction, Nulls, Presence},
  ops,
  path::{Maybe, Never},
  plan::orders::{self, *},
};
use std::{format, string::String, vec};

pub(super) struct Empty;

impl Row for Empty {
  type Of = Self;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Null
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for Empty {
  type Guarding = Anywhere;
  const PARTS: Parts = Parts::new("Empty", &[], &[]);
}

impl Composite for Empty {
  type Ops = ops::Opaque;
}

described!(EmptyHolder: Anywhere {
  0 N n: i64, Never;
  1 EMPTY empty: Whole<Empty>, Never;
} []);

impl Composite for EmptyHolder {
  type Ops = ops::Opaque;
}

described!(EmptyBox: Anywhere {
  0 MARK mark: Whole<Empty>, Never;
} []);

impl Composite for EmptyBox {
  type Ops = ops::Opaque;
}

described!(NullableEmptyBox: Anywhere {
  0 MARK mark: Whole<Empty>, Maybe;
} []);

impl Composite for NullableEmptyBox {
  type Ops = ops::Opaque;
}

described!(HolderBox: Anywhere {
  0 WRAP wrap: Whole<EmptyHolder>, Never;
} []);

impl Composite for HolderBox {
  type Ops = ops::Opaque;
}

described!(OpaqueEmpty: Ready {
  0 ID id: i64, Never;
  1 RANK rank: i64, Never;
  2 HELD held: Whole<EmptyBox>, Never;
} []);

keyed!(
  OpaqueEmpty,
  i64,
  (ID: i64),
  unique &[&[OpaqueEmpty::HELD.then(EmptyBox::MARK).steps()]]
);

described!(NullableOpaqueEmpty: Ready {
  0 ID id: i64, Never;
  1 RANK rank: i64, Never;
  2 HELD held: Whole<NullableEmptyBox>, Never;
} []);

keyed!(
  NullableOpaqueEmpty,
  i64,
  (ID: i64),
  unique &[&[NullableOpaqueEmpty::HELD.then(NullableEmptyBox::MARK).steps()]]
);

described!(NestedOpaqueEmpty: Ready {
  0 ID id: i64, Never;
  1 HELD held: Whole<HolderBox>, Never;
} []);

keyed!(
  NestedOpaqueEmpty,
  i64,
  (ID: i64),
  unique &[&[NestedOpaqueEmpty::HELD.then(HolderBox::WRAP).steps()]]
);

described!(Ring: Anywhere {
  0 AGAIN again: Whole<Ring>, Never;
  1 KEY key: Whole<IssueKey>, Never;
} []);

impl Composite for Ring {
  type Ops = ops::Ordered;
}

described!(Buried: Ready {
  0 RING ring: Whole<Ring>, Never;
} []);

impl Buried {
  /// As many steps as a path has: what is inside would need one more.
  const DEEP: Path<Buried, Whole<IssueKey>> = {
    let three = Ring::AGAIN.then(Ring::AGAIN).then(Ring::AGAIN);
    Buried::RING.then(three).then(three).then(Ring::KEY)
  };
}

keyed!(Buried, IssueKey, (DEEP: Whole<IssueKey>));

// ---- what is resolved
/// Each key by its whole way, `+` or `-`, and where its nulls go if it can be null.
fn said<E: Entity>(asked: impl IntoIterator<Item = SortKey<E>>, nulls: NullOrder) -> Vec<String> {
  let (order, links) = resolve(asked, nulls).unwrap();
  let key = |key: &OrderKey| {
    let way = FieldPath::new(Meta::of::<E>(), key.member().way(&links));
    let way = format!("{way}");
    let way = way.split_once('.').unwrap().1;
    let nulls = match key.member().is_nullable() {
      true => format!(" {:?}", key.nulls()),
      false => String::new(),
    };
    format!(
      "{way}{}{nulls}",
      if key.is_descending() { "-" } else { "+" }
    )
  };
  order.keys().iter().map(key).collect()
}

/// The parts of the entity's key come last, each once, and go as the last key goes that was kept.
#[test]
fn what_the_key_lacks_is_added() {
  let small = NullOrder::Smallest;
  assert_eq!(said::<Issue>([], small), ["project_id+", "no+"]);
  let title = Issue::TITLE.desc();
  assert_eq!(said([title], small), ["title- Last", "project_id-", "no-"]);
  let two = [Issue::TITLE.desc(), Issue::PARENT_NO.asc()];
  let four = ["title- Last", "parent_no+ First", "project_id+", "no+"];
  assert_eq!(said(two, small), four);
  // a part that was asked for keeps its place and its direction
  let part = [Issue::NO.desc(), Issue::TITLE.asc()];
  assert_eq!(said(part, small), ["no-", "title+ Last", "project_id+"]);
  // a composite is added by its members, and a part that a key names twice once
  let note = ["about.project_id+", "about.no+", "shift.start+"];
  assert_eq!(said::<Note>([], small), note);
  let no = Note::ABOUT.then(IssueKey::NO).desc();
  let note = ["about.no-", "about.project_id-", "shift.start-"];
  assert_eq!(said([no], small), note);
  assert_eq!(said::<Strange>([], small), ["no+", "of.n+"]);
  let text = Word::TEXT.desc();
  assert_eq!(said([text], small), ["text-", "of.n-", "size-"]);
}

/// A key that is named twice, and all that follows a complete one, decides nothing.
#[test]
fn what_decides_nothing_is_left_out() {
  let small = NullOrder::Smallest;
  let twice = [
    Issue::TITLE.asc(),
    Issue::TITLE.desc().nulls_first(),
    Issue::NO.asc(),
  ];
  assert_eq!(said(twice, small), ["title+ Last", "no+", "project_id+"]);
  let whole = [
    Issue::NO.desc(),
    Issue::PROJECT_ID.asc(),
    Issue::TITLE.asc(),
  ];
  assert_eq!(said(whole, small), ["no-", "project_id+"]);
  // so does a set that names one row, in whatever order its members come
  let set = [
    Ticket::TENANT.asc(),
    Ticket::SLUG.desc(),
    Ticket::SEAT.asc(),
  ];
  assert_eq!(said(set, small), ["tenant+", "slug-"]);
  let [project, no] = [IssueKey::PROJECT_ID, IssueKey::NO].map(|part| Ticket::ABOUT.then(part));
  let about = [no.asc(), project.asc(), Ticket::ID.desc()];
  assert_eq!(said(about, small), ["about.no+", "about.project_id+"]);
  let half = [no.asc(), Ticket::ID.desc(), project.asc()];
  assert_eq!(said(half, small), ["about.no+", "id-"]);
  // but not one that may be null: many rows may have a null there
  let seat = [Ticket::SEAT.desc(), Ticket::SLUG.asc()];
  assert_eq!(said(seat, small), ["seat- Last", "slug+", "id+"]);
  let slot = [
    Ticket::SLOT.then(Slot::N).asc(),
    Ticket::SLOT.then(Slot::AT).asc(),
    Ticket::SLUG.asc(),
  ];
  let kept = ["slot.n+ Last", "slot.at+ First", "slug+", "id+"];
  assert_eq!(said(slot, small), kept);
  // nor an opaque composite without members (nullable or not) or one holding an empty composite
  let a = [Some(n(7, 0)), Some(n(1, 0))];
  let b = [Some(n(7, 0)), Some(n(2, 0))];
  assert_eq!(said([OpaqueEmpty::RANK.asc()], small), ["rank+", "id+"]);
  let (order, _) = resolve([OpaqueEmpty::RANK.asc()], small).unwrap();
  assert_eq!(order.compare(a, b), Ordering::Less);
  assert_eq!(
    said([NullableOpaqueEmpty::RANK.asc()], small),
    ["rank+", "id+"]
  );
  let (order, _) = resolve([NullableOpaqueEmpty::RANK.asc()], small).unwrap();
  assert_eq!(order.compare(a, b), Ordering::Less);
  let wrap_n = NestedOpaqueEmpty::HELD
    .then(HolderBox::WRAP)
    .then(EmptyHolder::N)
    .asc();
  assert_eq!(said([wrap_n], small), ["held.wrap.n+", "id+"]);
  let (order, _) = resolve([wrap_n], small).unwrap();
  assert_eq!(order.compare(a, b), Ordering::Less);
}

/// The key's own word goes before the member's, and that before the one of the composite around it.
/// The setting comes last.
#[test]
fn nulls_go_where_the_nearest_word_says() {
  use NullPlace::{First, Last};
  let by = |key: SortKey<Issue>, order| {
    let (order, _) = resolve([key], order).unwrap();
    order.keys()[0].nulls()
  };
  let no = Issue::PARENT_NO;
  // beyond a reference a member can be null that never is
  let name = Issue::PROJECT.then(Project::NAME);
  for (order, up, down) in [
    (NullOrder::Smallest, First, Last),
    (NullOrder::Largest, Last, First),
    (NullOrder::First, First, First),
    (NullOrder::Last, Last, Last),
  ] {
    let got = (by(no.asc(), order), by(no.desc(), order));
    assert_eq!(got, (up, down), "{order:?}");
    let got = (by(name.asc(), order), by(name.desc(), order));
    assert_eq!(got, (up, down), "{order:?}");
  }
  for order in SETTINGS {
    // the member says so itself, wherever it is reached from
    let title = Issue::TITLE;
    let far = Issue::PARENT.then(title);
    let all = [title.asc(), title.desc(), far.asc(), far.desc()];
    assert_eq!(all.map(|key| by(key, order)), [Last; 4], "{order:?}");
    let own = [
      title.asc().nulls_first(),
      no.desc().nulls_first(),
      no.asc().nulls_last(),
    ];
    let own = own.map(|key| by(key, order));
    assert_eq!(own, [First, First, Last], "{order:?}");
    // a composite says it for what is in it and says nothing
    let slot = [
      Ticket::SLOT.then(Slot::N).asc(),
      Ticket::SLOT.then(Slot::AT).desc(),
    ];
    let slot = said(slot, order);
    assert_eq!(slot[..2], ["slot.n+ Last", "slot.at- First"], "{order:?}");
  }
  // and not for the row to which a reference in it leads
  let far = Ticket::SLOT.to(Slot::LABEL).then(Label::NAME).asc();
  let far = said([far], NullOrder::Smallest);
  assert_eq!(far[0], "slot.label.name+ First");
}

#[test]
fn an_order_keeps_the_references_that_it_passes() {
  let small = NullOrder::Smallest;
  let name = Issue::PROJECT.then(Project::NAME);
  let city = User::HOME.then(Place::CITY);
  let keys = [
    Issue::PARENT.then(name).asc(),
    name.asc(),
    Issue::PROJECT.then(Project::LEAD.then(city)).asc(),
    Issue::PARENT.then(Issue::NO).asc(),
  ];
  let (order, links) = resolve(keys, small).unwrap();
  let names = links.iter().map(|link| format!("{}", link.path()));
  let names: Vec<_> = names.collect();
  assert_eq!(names, ["Issue.parent", "Issue.project", "Project.lead"]);
  let keys = order.keys().iter().map(OrderKey::member);
  let keys: Vec<_> = keys.map(|key| (key.route(), key.at())).collect();
  let far = [
    (&[0, 1][..], Project::NAME.at()),
    (&[1], Project::NAME.at()),
    (&[1, 2], city.at()),
    (&[0], Issue::NO.at()),
    (&[], Issue::PROJECT_ID.at()),
    (&[], Issue::NO.at()),
  ];
  assert_eq!(keys, far);
  // one that a composite holds
  let keeper = Issue::FILED.to(Place::KEEPER).then(User::NAME);
  assert_eq!(said([keeper.desc()], small)[0], "filed.keeper.name- Last");
  // a key that is left out leaves none behind
  let key = [Issue::NO.asc(), Issue::PROJECT_ID.asc()];
  let (order, mut links) = resolve([key[0], key[1], name.asc()], small).unwrap();
  assert_eq!((order.keys().len(), links.len()), (2, 0));
  // and takes away none that another part of the query passes
  links.push(Reach::new(Meta::of::<Issue>(), Issue::PARENT.at()).unwrap());
  let beyond = Issue::PARENT.then(Issue::NO);
  let asked = [key[0], key[1], name.asc(), beyond.asc()].map(|key| key.raw());
  let order = Order::resolve(Meta::of::<Issue>(), asked, small, &mut links).unwrap();
  assert_eq!((order.keys().len(), links.len()), (2, 1));
}

/// Each is refused by its whole way, and wherever it stands.
#[test]
fn a_key_that_is_none_is_refused() {
  use Hop::{Member, Relation};
  let issue = Meta::of::<Issue>();
  let way = |hops: &[Hop]| {
    let hops = hops.iter();
    hops.fold(Steps::NONE, |at, hop| at.and(*hop).unwrap())
  };
  let why = |at: Steps, nulls: NullOrder| {
    let key = Path::<Issue, i64>::over(at).asc();
    let alone = resolve([key], nulls).err();
    // behind a complete key too, where it would decide nothing
    let last = [Issue::NO.asc(), Issue::PROJECT_ID.asc(), key];
    assert_eq!(resolve(last, nulls).err(), alone);
    alone
  };
  let field = |at| FieldPath::new(issue, at);
  let unknown = |at| Some(Rejection::Unknown(UnknownRejection::new(field(at))));
  for hops in [
    &[][..],
    &[Member(99)],
    // behind a scalar
    &[Member(1), Member(0)],
    // a composite, and what has no order
    &[Member(8)],
    &[Member(4)],
    &[Member(10)],
    &[Member(12)],
    &[Member(13), Member(99)],
    // a relation is no member
    &[Relation(0)],
    &[Relation(99), Member(0)],
    &[Relation(0), Member(99)],
    &[Relation(0), Relation(0)],
    &[Relation(1); 8],
  ] {
    let at = way(hops);
    assert_eq!(why(at, NullOrder::Smallest), unknown(at), "{hops:?}");
  }
  let many = |at| Some(Rejection::NotOne(NotOneRejection::new(field(at))));
  for hops in [
    // a collection, and what is in one
    &[Member(9)][..],
    &[Member(6)],
    &[Member(7), Member(0), Member(1)],
    &[Member(13), Member(0)],
    // relations to many: back, by a stored list, by equal members, and from a composite
    &[Relation(2), Member(1)],
    &[Relation(3), Member(0)],
    &[Relation(6), Member(0)],
    &[Relation(1), Relation(2), Member(1)],
    &[Member(13), Relation(0), Member(0)],
  ] {
    let at = way(hops);
    assert_eq!(why(at, NullOrder::Smallest), many(at), "{hops:?}");
  }
  let unsaid = |at| {
    let why = UnsaidNullsRejection::new(field(at));
    Some(Rejection::UnsaidNulls(why))
  };
  let far = Issue::PROJECT.then(Project::ID);
  let start = Issue::SHIFT.then(Shift::START);
  for at in [Issue::PARENT_NO.at(), far.at(), start.at()] {
    assert_eq!(why(at, NullOrder::Explicit), unsaid(at));
  }
  let explicit = NullOrder::Explicit;
  let far = said([far.asc().nulls_last()], explicit);
  assert_eq!(far[0], "project.id+ Last");
  assert_eq!(said::<Issue>([], explicit), ["project_id+", "no+"]);
}

/// What a client wrote makes the key that the server's own code would. It can be refused, too: for a
/// null, and for a place of the nulls that the member does not leave to clients.
#[test]
fn a_client_says_which_way() {
  use Presence::{Absent, Null, Value};
  let (small, title) = (NullOrder::Smallest, Issue::TITLE);
  let (asc, desc) = (Value(Direction::Asc), Value(Direction::Desc));
  let (first, last) = (Value(Nulls::First), Value(Nulls::Last));
  for (asked, own) in [
    (title.asc().sorted(Absent, Absent), title.asc()),
    (title.asc().sorted(asc, Absent), title.asc()),
    (title.asc().sorted(desc, Absent), title.desc()),
    (title.asc().sorted(Absent, first), title.asc().nulls_first()),
    (title.asc().sorted(desc, last), title.desc().nulls_last()),
    // what the client leaves out stays as it was
    (title.desc().sorted(Absent, Absent), title.desc()),
    (title.desc().sorted(asc, Absent), title.asc()),
    (
      title.desc().nulls_last().sorted(asc, Absent),
      title.asc().nulls_last(),
    ),
    (
      title.desc().nulls_last().sorted(Absent, first),
      title.desc().nulls_first(),
    ),
  ] {
    assert_eq!(said([asked], small), said([own], small));
  }
  let why = |key: SortKey<Issue>| resolve([key], small).err();
  let field = |at| FieldPath::new(Meta::of::<Issue>(), at);
  let null = Rejection::Null(NullRejection::new(field(title.at()), None));
  for (direction, nulls) in [(Null, Absent), (Absent, Null), (Null, first), (desc, Null)] {
    let key = title.asc().sorted(direction, nulls);
    assert_eq!(why(key), Some(null));
    // and nothing that is said later takes it back
    assert_eq!(why(key.sorted(desc, last)), Some(null))
  }
  let no = Issue::PARENT_NO;
  let not_there = Rejection::NullPlace(NullPlaceRejection::new(field(no.at())));
  assert_eq!(why(no.asc().sorted(desc, Absent)), None);
  assert_eq!(why(no.asc().nulls_last().sorted(desc, Absent)), None);
  assert_eq!(why(no.asc().sorted(Absent, first)), Some(not_there));
  assert_eq!(why(no.asc().sorted(Absent, last)), Some(not_there));
  // a member beyond a reference that is never null in its own row: where each place has to be said,
  // the service's own key says this one, and the client no more than the direction
  let (far, explicit) = (Issue::PROJECT.then(Project::ID), NullOrder::Explicit);
  let said_by = |key: SortKey<Issue>| resolve([key], explicit).err();
  let unsaid = Rejection::UnsaidNulls(UnsaidNullsRejection::new(field(far.at())));
  assert_eq!(said_by(far.asc().sorted(desc, Absent)), Some(unsaid));
  let ours = far.asc().nulls_last();
  assert_eq!(
    said([ours.sorted(desc, Absent)], explicit)[0],
    "project.id- Last"
  );
  let not_there = Rejection::NullPlace(NullPlaceRejection::new(field(far.at())));
  assert_eq!(said_by(ours.sorted(desc, first)), Some(not_there));
  // what is no member at all is told before
  let none = Path::<Issue, i64>::over(Steps::one(Hop::Member(99)));
  let unknown = Rejection::Unknown(UnknownRejection::new(field(none.at())));
  assert_eq!(why(none.asc().sorted(Null, first)), Some(unknown))
}

/// What a plan has no room to count is refused, and ends nothing.
#[test]
fn an_order_has_an_end() {
  let over = |which| Some(Rejection::over(which));
  let buried = resolve::<Buried>([], NullOrder::Smallest);
  assert_eq!(buried.err(), over(Limit::Steps));
  let (mut order, _) = resolve::<Label>([], NullOrder::Smallest).unwrap();
  let key = order.keys[0];
  for _ in 1..256 {
    order.give(key).unwrap()
  }
  assert_eq!(order.give(key).err(), over(Limit::SortKeys));
  // the last of them has a test too
  let seek = order.after(orders::place(&[Some(n(1, 0)); 256])).unwrap();
  let last = seek.tests().nodes().last().unwrap();
  assert!(matches!(last, Node::Test(test) if test.subject() == Subject::Key(255)));
  let to = [Issue::PROJECT.at(), Issue::PARENT.at()];
  let [one, other] = to.map(|at| Reach::new(Meta::of::<Issue>(), at).unwrap());
  let mut links = vec![one; 1 << 16];
  assert_eq!(super::place(&mut links, one), Ok(0));
  let none = super::place(&mut links, other);
  assert_eq!(none.err(), over(Limit::Joins));
  links.truncate(u16::MAX.into());
  assert_eq!(super::place(&mut links, other), Ok(u16::MAX));
}

// ---- the order of rows
/// Two rows are level only if they are one, and otherwise stand as all the keys say that were asked
/// for, those too that were left out.
#[test]
fn an_order_is_total_and_is_the_one_that_was_asked_for() {
  let (mut told, mut left, mut nulls, mut far) = (0, 0, 0, 0);
  cases(7, |rows, case, _| {
    let kept = case.rows(rows);
    // each row by its value for every key that was asked for
    let all = rows.of(case.of).map(|row| {
      let keys = case.asked.iter();
      let keys = keys.map(|(key, _)| rows.at(case.of, row, key.at()));
      keys.collect()
    });
    let all: Vec<Values<'_>> = all.collect();
    let by_all = |a: &Values<'_>, b: &Values<'_>| {
      let keys = case.asked.iter().zip(a.iter().zip(b));
      let each = keys.map(|((key, first), values)| match values {
        (None, None) => Ordering::Equal,
        (None, _) if *first => Ordering::Less,
        (_, None) if *first => Ordering::Greater,
        (None, _) => Ordering::Greater,
        (_, None) => Ordering::Less,
        (Some(a), Some(b)) if key.is_descending() => b.partial_cmp(a).unwrap(),
        (Some(a), Some(b)) => a.partial_cmp(b).unwrap(),
      });
      each.fold(Ordering::Equal, Ordering::then)
    };
    let own = Meta::key(case.of).len();
    left += (case.asked.len() + own).saturating_sub(case.order.keys().len());
    far += case.links.len();
    nulls += all.iter().flatten().filter(|v| v.is_none()).count();
    for (i, a) in kept.iter().enumerate() {
      for (j, b) in kept.iter().enumerate() {
        let got = case.compare(a, b);
        assert_eq!(got.is_eq(), i == j, "{case:?}");
        assert_eq!(case.compare(b, a), got.reverse());
        let want = by_all(&all[i], &all[j]);
        if want.is_ne() {
          told += 1;
          assert_eq!(got, want, "{case:?}")
        }
      }
    }
  });
  let seen = [told, left, nulls, far];
  assert!(seen.iter().all(|n| *n > 400), "{seen:?}");
}

/// Rows whose values are not of their members' kinds end no sort.
#[test]
fn values_of_two_kinds_have_an_order_too() {
  let (order, _) = resolve([Label::NAME.desc()], NullOrder::Smallest).unwrap();
  let mut all: Vec<_> = ONE_OF_EACH.into_iter().map(Some).collect();
  all.extend([None, None]);
  all.extend(ONE_OF_EACH.map(Some));
  let compare = |a: &Option<ValueRef<'_>>, b: &Option<ValueRef<'_>>| order.compare([*a], [*b]);
  let kind = |v: &Option<ValueRef<'_>>| v.map(|v| v.kind());
  for a in &all {
    for b in &all {
      assert_eq!(compare(a, b).is_eq(), kind(a) == kind(b));
      assert_eq!(compare(a, b), compare(b, a).reverse());
      let next = |c: &&_| compare(a, b).is_le() && compare(b, c).is_le();
      for c in all.iter().filter(next) {
        assert!(compare(a, c).is_le())
      }
    }
  }
}

// ---- the seek
/// A tree of a seek as text.
fn text(tree: &Tree, at: usize) -> String {
  let node = &tree.nodes()[at];
  let (mut inside, mut next) = (vec![], at + 1);
  while next < at + 1 + node.len() as usize {
    inside.push(text(tree, next));
    next += 1 + tree.nodes()[next].len() as usize
  }
  assert_eq!(next, at + 1 + node.len() as usize);
  let int = |v: ValueRef<'_>| match v {
    ValueRef::Number(v) => v.integer().unwrap(),
    _ => panic!(),
  };
  let test = match node {
    Node::Never => return "never".into(),
    Node::And(_) => return format!("({})", <[_]>::join(&inside, " and ")),
    Node::Or(_) => return format!("({})", <[_]>::join(&inside, " or ")),
    Node::Test(test) => test,
    _ => panic!(),
  };
  let Subject::Key(key) = test.subject() else {
    panic!()
  };
  let values: Vec<_> = tree.operands(test).map(int).collect();
  assert!(!test.is_folded() && values.len() < 2);
  use Bound::{Excluded, Included, Unbounded};
  match (test.op(), test.is_negated(), tree.ends(test)) {
    (Op::Null, false, _) => format!("{key} null"),
    (Op::Null, true, _) => format!("{key} there"),
    (Op::In, false, _) => format!("{key} = {}", values[0]),
    (Op::Range, false, (Excluded(v), Unbounded)) => format!("{key} > {}", int(v)),
    (Op::Range, false, (Included(v), Unbounded)) => format!("{key} >= {}", int(v)),
    (Op::Range, false, (Unbounded, Excluded(v))) => format!("{key} < {}", int(v)),
    (Op::Range, false, (Unbounded, Included(v))) => format!("{key} <= {}", int(v)),
    _ => panic!(),
  }
}

/// Each way to go on from a place, key by key: what lies beyond a value or a null, and what is level
/// with it.
#[test]
fn a_seek_says_what_lies_beyond_a_place() {
  // behind that place, and before it
  let both = |order: &Order, from: &[Option<i128>]| {
    let from: Vec<_> = from.iter().map(|v| v.map(|v| n(v, 0))).collect();
    let from = orders::place(&from);
    let both = [order.after(from.clone()), order.before(from)];
    both.map(|seek| text(seek.unwrap().tests(), 0))
  };
  let page = |keys: Vec<SortKey<Issue>>, from: &[Option<i128>]| {
    let (order, _) = resolve(keys, NullOrder::Smallest).unwrap();
    both(&order, from)
  };
  let one = Some(1);
  // never null: an index can begin at the first key's value
  let want = [
    "(0 >= 1 and (0 > 1 or (0 = 1 and 1 > 2)))",
    "(0 <= 1 and (0 < 1 or (0 = 1 and 1 < 2)))",
  ];
  assert_eq!(page(vec![], &[one, Some(2)]), want);
  let mixed = vec![Issue::NO.desc(), Issue::PROJECT_ID.asc()];
  let want = [
    "(0 <= 1 and (0 < 1 or (0 = 1 and 1 > 2)))",
    "(0 >= 1 and (0 > 1 or (0 = 1 and 1 < 2)))",
  ];
  assert_eq!(page(mixed, &[one, Some(2)]), want);
  // one key alone says it in one test
  let (order, _) = resolve([Label::ID.asc()], NullOrder::Smallest).unwrap();
  assert_eq!(both(&order, &[Some(7)]), ["0 > 7", "0 < 7"]);
  let rest = "(1 > 2 or (1 = 2 and 2 > 3))";
  let back = "(1 < 2 or (1 = 2 and 2 < 3))";
  // nulls first: behind a value there is none, and all of them lie before it
  let first = || vec![Issue::PARENT_NO.asc().nulls_first()];
  let want = [
    format!("(0 >= 1 and (0 > 1 or (0 = 1 and {rest})))"),
    format!("(0 < 1 or 0 null or (0 = 1 and {back}))"),
  ];
  assert_eq!(page(first(), &[one, Some(2), Some(3)]), want);
  let want = [
    format!("(0 there or (0 null and {rest}))"),
    format!("(0 null and {back})"),
  ];
  assert_eq!(page(first(), &[None, Some(2), Some(3)]), want);
  // nulls last: the other way round
  let last = || vec![Issue::PARENT_NO.asc().nulls_last()];
  let want = [
    format!("(0 > 1 or 0 null or (0 = 1 and {rest}))"),
    format!("(0 <= 1 and (0 < 1 or (0 = 1 and {back})))"),
  ];
  assert_eq!(page(last(), &[one, Some(2), Some(3)]), want);
  let want = [
    format!("(0 null and {rest})"),
    format!("(0 there or (0 null and {back}))"),
  ];
  assert_eq!(page(last(), &[None, Some(2), Some(3)]), want);
  // a descending key turns its values round, and not its nulls
  let down = vec![Issue::PARENT_NO.desc().nulls_last()];
  let want = [
    format!("(0 < 1 or 0 null or (0 = 1 and {back}))"),
    format!("(0 >= 1 and (0 > 1 or (0 = 1 and {rest})))"),
  ];
  assert_eq!(page(down, &[one, Some(2), Some(3)]), want);
  // nothing lies behind a null that is the last of all
  let (mut order, _) = resolve(last(), NullOrder::Smallest).unwrap();
  order.keys.truncate(1);
  assert_eq!(both(&order, &[None]), ["never", "0 there"]);
}

/// Which rows a page may have is said twice, by a condition and by a comparison, and is the same.
#[test]
fn a_seek_and_the_order_agree() {
  let (mut yes, mut no) = (0, 0);
  cases(11, |rows, case, dice| {
    let here = case.rows(rows);
    let mut places: Vec<_> = here.iter().map(|row| orders::place(row)).collect();
    places.extend((0..6).map(|_| anywhere(&case.order, dice)));
    for from in places {
      let after = case.order.after(from.clone()).unwrap();
      let before = case.order.before(from.clone()).unwrap();
      for seek in [&after, &before] {
        // it asks for its memory once
        assert!(seek.tests().nodes().len() <= 5 * case.order.keys().len() + 2);
        let values = from.values().flatten().count();
        assert_eq!(seek.tests().operands.len(), values);
        assert!(seek.from().values().eq(from.values()))
      }
      for row in &here {
        let want = case.order.compare(from.values(), row.iter().copied());
        assert_eq!(holds(after.tests(), 0, row), want.is_lt(), "{case:?}");
        assert_eq!(holds(before.tests(), 0, row), want.is_gt(), "{case:?}");
        yes += usize::from(want.is_lt());
        no += usize::from(want.is_gt())
      }
    }
  });
  assert!(yes > 5_000 && no > 5_000, "{yes} {no}");
}
