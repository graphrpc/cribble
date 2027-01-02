//! Types by hand that list the relation of another type. Its numbers are other members here.
use super::{label, viewer};
use crate::{
  fixture::entities::*,
  guard::*,
  path::*,
  rejection::{NoGuardRejection, UnpairedRejection},
  *,
};
use std::{format, string::String, vec, vec::Vec};

members!(Yon: Ready {
  0 ID id: i64 => i64, Never;
  1 AT at: i64 => i64, Never;
  2 SPAN span: Span => Whole<Span>, Never;
} []);
// three types that list what is theirs
members!(Narrow: Ready {
  0 ID id: i64 => i64, Never;
  1 AT at: i64 => i64, Never;
} [Narrow::YONS]);
members!(Single: Ready {
  0 ID id: i64 => i64, Never;
  1 LABEL_ID label_id: i64 => i64, Never;
} [Single::LABELS]);
members!(Inner: Anywhere {
  0 LABEL_ID label_id: i64 => i64, Never;
} [Inner::LABELS]);
// member 1 is a whole composite, and one value is meant
members!(Broad: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 SPAN span: Span => Whole<Span>, Never;
} [Narrow::YONS]);
// member 1 is a list
members!(Listy: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 LABEL_IDS label_ids: Vec<i64> => List<i64>, Never;
} [Single::LABELS]);
// member 1 is a number too, and another one is meant
members!(Alike: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 N n: i64 => i64, Never;
  2 LABEL_ID label_id: i64 => i64, Never;
} [Single::LABELS]);
// the way back that belongs to `Yon`
members!(Turned: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 SPAN span: Span => Whole<Span>, Never;
} [Narrow::BACK]);
// a composite's, listed by another composite
members!(Outer: Anywhere {
  0 LABEL_IDS label_ids: Vec<i64> => List<i64>, Never;
} [Inner::LABELS]);
members!(Host: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 OUTER outer: Outer => Whole<Outer>, Never;
} []);
// the same members at the same numbers
members!(Twin: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 AT at: i64 => i64, Never;
} [Narrow::YONS]);
// that of its own composite, as if it stated it itself
members!(Fronted: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 INNER inner: Inner => Whole<Inner>, Never;
} [Fronted::INNER.to(Inner::LABELS)]);
// its own, as it is seen from the row that has it
members!(Lifted: Anywhere {
  0 LABEL_ID label_id: i64 => i64, Never;
  1 N n: i64 => i64, Never;
} [Holder::LIFTED.to(Lifted::LABELS)]);
members!(Holder: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 LIFTED lifted: Lifted => Whole<Lifted>, Never;
} []);
// it leads to rows with a guard
members!(Seen: NeedsGuard<Viewer> {
  0 ID id: i64 => i64, Never;
  1 AT at: i64 => i64, Never;
} [Seen::ALIKES]);
// and this has none itself: no relation of its own could lead there
members!(Spy: Ready {
  0 ID id: i64 => i64, Never;
  1 AT at: i64 => i64, Never;
} [Seen::ALIKES]);

keyed!(Yon, i64, (ID: i64));
keyed!(Narrow, i64, (ID: i64));
keyed!(Single, i64, (ID: i64));
keyed!(Broad, i64, (ID: i64));
keyed!(Listy, i64, (ID: i64));
keyed!(Alike, i64, (ID: i64));
keyed!(Turned, i64, (ID: i64));
keyed!(Host, i64, (ID: i64));
keyed!(Twin, i64, (ID: i64));
keyed!(Fronted, i64, (ID: i64));
keyed!(Holder, i64, (ID: i64));
keyed!(Seen, i64, (ID: i64));
keyed!(Spy, i64, (ID: i64));

/// Relations by one pair of members.
macro_rules! joined {
  ($($S:ident::$NAME:ident, $name:literal: $mine:expr => $T:ident::$its:ident;)+) => {
    $(impl $S {
      const $NAME: Link<$S, $T, Many> = Link::join(0, $name, &[pair($mine, $T::$its)]);
    })+
  };
}

joined!(
  Narrow::YONS, "yons": Narrow::AT => Yon::AT;
  Single::LABELS, "labels": Single::LABEL_ID => Label::ID;
  Inner::LABELS, "labels": Inner::LABEL_ID => Label::ID;
  Broad::YONS, "yons": Broad::SPAN => Yon::SPAN;
  Alike::LABELS, "labels": Alike::LABEL_ID => Label::ID;
  Turned::NARROWS, "narrows": Turned::ID => Narrow::ID;
  Twin::YONS, "yons": Twin::AT => Yon::AT;
  Fronted::LABELS, "labels": Fronted::INNER.then(Inner::LABEL_ID) => Label::ID;
  Lifted::LABELS, "labels": Lifted::LABEL_ID => Label::ID;
  Seen::ALIKES, "alikes": Seen::AT => Alike::ID;
  Spy::YONS, "yons": Spy::AT => Yon::ID;
);

impl Narrow {
  const BACK: Link<Yon, Narrow, Many> = Narrow::YONS.back(0, "narrows");
}

impl Listy {
  const LABELS: Link<Listy, Label, Many> = listed(Listy::LABEL_IDS);
}

impl Outer {
  const LABELS: Link<Outer, Label, Many> = listed(Outer::LABEL_IDS);
}

const fn listed<S: Members>(ids: Path<S, List<i64>>) -> Link<S, Label, Many> {
  Link::references(0, "labels", ids, &[pair(ids.item(), Label::KEY.0)])
}

macro_rules! composites {
  ($($T:ident)+) => { $(impl Composite for $T {
    type Ops = ops::Opaque;
  })+ };
}

composites!(Inner Outer Lifted);

/// Tenant 1 sees every row, and another one what its relation says.
macro_rules! guards {
  ($($T:ident: $by:expr;)+) => { $(impl Guarded for $T {
    type By = Viewer;

    fn guard(by: &Viewer) -> Filter<Self> {
      if by.tenant == 1 { Filter::always() } else { $by }
    }
  })+ };
}

fn secret() -> Filter<Label> {
  Label::NAME.eq("secret".into())
}

guards!(
  Broad: Broad::YONS.is_empty();
  Listy: Listy::LABELS.none(secret());
  Alike: Alike::LABELS.none(secret());
  Turned: Turned::NARROWS.is_empty();
  Host: Host::OUTER.to(Outer::LABELS).none(secret());
  Twin: Twin::YONS.is_empty();
  Fronted: Fronted::LABELS.none(secret());
  Holder: Holder::LIFTED.to(Lifted::LABELS).none(secret());
  Seen: Seen::ALIKES.is_empty();
);

fn span() -> Span {
  Span {
    from: Some(3),
    to: 4,
  }
}

/// The places where that relation is not refused: wherever it is read, and `check_row`, which says whose
/// it is.
fn let_through<S, T: Entity>(
  row: S,
  link: Link<S, T, Many>,
  all: &Loaded<'_>,
  of: &str,
) -> Vec<String>
where
  S: Entity<Guarding = NeedsGuard<Viewer>> + Row<Of = S>,
{
  let me = Meta::of::<S>();
  let unpaired = Rejection::Unpaired(UnpairedRejection::new(FieldPath::new(me, link.at())));
  let answer = |filter: Filter<S>, by: &Viewer| -> Result<bool, Rejection> {
    let query = Gate::trusted(&Settings::new()).check(filter)?.guard(by)?;
    Ok(query.matcher_with(all)?.matches(&row))
  };
  let fault = check_row(&row).map_err(|why| (why.of(), why.fault()));
  let by = Viewer { tenant: 2 };
  let asked = Request::targets(link, [&row]).into_asked().map(drop);
  let all_of_them = Gate::trusted(&Settings::new()).check(Filter::<T>::always());
  let children = all_of_them
    .and_then(|query| query.under(link, &row))
    .map(drop);
  let refused = [
    ("check_row", fault == Err((of, RowFault::Pair))),
    (
      "a count",
      answer(link.count().gt(0), &viewer()) == Err(unpaired),
    ),
    (
      "is_empty",
      answer(link.is_empty(), &viewer()) == Err(unpaired),
    ),
    ("its guard", answer(Filter::always(), &by) == Err(unpaired)),
    ("targets", asked == Err(unpaired)),
    ("under", children == Err(unpaired)),
  ];
  let wrong = refused.iter().filter(|(_, is_it)| !is_it);
  wrong
    .map(|(place, _)| format!("{}: {place}", me.name()))
    .collect()
}

/// Its members are looked up where the relation was made, and a row is read by the numbers of the type
/// that lists it. So a guard would read another member, or one side would have more values than the
/// other.
#[test]
fn the_relation_of_another_type_is_refused() {
  let yons = [Yon {
    id: 1,
    at: 3,
    span: span(),
  }];
  let narrows = [Narrow { id: 1, at: 3 }];
  let labels = [label(1, "secret"), label(7, "plain")];
  let all = Loaded::new().with(&yons).with(&narrows).with(&labels);
  let mut wrong = vec![];

  let broad = Broad {
    id: 1,
    span: span(),
  };
  wrong.extend(let_through(broad, Broad::YONS, &all, "Broad"));
  let listy = Listy {
    id: 1,
    label_ids: vec![1],
  };
  wrong.extend(let_through(listy, Listy::LABELS, &all, "Listy"));
  let alike = Alike {
    id: 1,
    n: 7,
    label_id: 1,
  };
  wrong.extend(let_through(alike, Alike::LABELS, &all, "Alike"));
  let turned = Turned {
    id: 1,
    span: span(),
  };
  wrong.extend(let_through(turned, Turned::NARROWS, &all, "Turned"));
  let host = Host {
    id: 1,
    outer: Outer { label_ids: vec![1] },
  };
  wrong.extend(let_through(
    host,
    Host::OUTER.to(Outer::LABELS),
    &all,
    "Outer",
  ));

  // the type that lists it has to state it, though the numbers fit
  wrong.extend(let_through(Twin { id: 1, at: 3 }, Twin::YONS, &all, "Twin"));
  let inner = Inner { label_id: 1 };
  wrong.extend(let_through(
    Fronted { id: 1, inner },
    Fronted::LABELS,
    &all,
    "Fronted",
  ));
  let lifted = Lifted { label_id: 1, n: 7 };
  let holder = Holder { id: 1, lifted };
  wrong.extend(let_through(
    holder,
    Holder::LIFTED.to(Lifted::LABELS),
    &all,
    "Lifted",
  ));

  assert_eq!(wrong, Vec::<String>::new());

  // where they were taken from, they are right
  check_row(&narrows[0]).unwrap();
  check_row(&Single { id: 1, label_id: 1 }).unwrap();
  check_row(&Inner { label_id: 1 }).unwrap()
}

/// No constant of a type without a guard leads to guarded rows, but such a list does.
#[test]
fn a_list_of_another_type_gets_round_no_guard() {
  let hidden = [Alike {
    id: 1,
    n: 7,
    label_id: 1,
  }];
  let all = Loaded::new().with(&hidden);
  let settings = Settings::new();
  let guard = Rejection::NoGuard(NoGuardRejection::new(Meta::of::<Alike>()));
  for filter in [Spy::YONS.any(Yon::ID.ge(0)), Spy::YONS.is_empty()] {
    let query = Gate::untrusted(&settings).check(filter);
    let shown =
      query.and_then(|query| Ok(query.matcher_with(&all)?.matches(&Spy { id: 1, at: 1 })));
    assert_eq!(shown, Err(guard))
  }
}
