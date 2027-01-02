//! All five derives work when cribble is re-exported under another crate path.

mod reexported {
  pub use ::cribble as at;
}

mod derived {
  use super::reexported;
  use super::reexported::at::{
    Filterable, Gate, LiftIn, Number, Request, Scalar, Settings, SortKey, Sortable, ValueRef,
    check_row,
    input::{Direction, Equal, Nulls, Ordered, Presence, Span, Textual},
  };

  #[derive(Clone, Copy, Debug, PartialEq, Eq, reexported::at::Scalar)]
  #[cribble(crate = reexported::at, store = name)]
  pub enum Status {
    Open,
    Closed,
  }

  #[derive(Clone, Copy, Debug, PartialEq, Eq, reexported::at::Scalar)]
  #[cribble(crate = reexported::at, ops = ordered)]
  pub struct Code(pub i64);

  #[derive(Clone, Debug, PartialEq, Eq, reexported::at::Composite)]
  #[cribble(crate = reexported::at, ops = ordered, range(start, end), filter = SpanBoxFilter)]
  pub struct SpanBox {
    pub start: i64,
    pub end: i64,
  }

  #[derive(Clone, Default, reexported::at::FilterInput)]
  #[cribble(crate = reexported::at, of = SpanBox)]
  pub struct SpanBoxFilter {
    pub overlaps: Presence<Span<i64>>,
    pub start: Presence<Ordered<i64>>,
    pub end: Presence<Ordered<i64>>,
  }

  #[derive(Clone, Debug, PartialEq, Eq, reexported::at::Entity)]
  #[cribble(crate = reexported::at, unguarded)]
  pub struct Project {
    #[cribble(key)]
    pub id: i64,
    pub name: String,
  }

  #[derive(Clone, Debug, PartialEq, Eq, reexported::at::Entity)]
  #[cribble(crate = reexported::at, unguarded, filter = TicketFilter, order = TicketOrder)]
  pub struct Ticket {
    #[cribble(key)]
    pub id: Code,
    pub status: Status,
    pub title: String,
    pub window: SpanBox,
    #[cribble(ref(project = Project))]
    pub project_id: i64,
  }

  #[derive(Clone, Default, reexported::at::FilterInput)]
  #[cribble(crate = reexported::at, of = Ticket)]
  pub struct TicketFilter {
    pub id: Presence<Ordered<Code>>,
    pub status: Presence<Equal<Status>>,
    pub title: Presence<Textual<String>>,
    pub window: Presence<SpanBoxFilter>,
  }

  #[derive(reexported::at::OrderInput)]
  #[cribble(crate = reexported::at, of = Ticket)]
  pub enum TicketField {
    Id,
    #[cribble(at = Ticket::WINDOW.then(SpanBox::END), desc)]
    WindowEnd,
  }

  #[derive(reexported::at::OrderInput)]
  #[cribble(crate = reexported::at, of = Ticket)]
  pub struct TicketOrder {
    pub field: TicketField,
    pub direction: Presence<Direction>,
    pub nulls: Presence<Nulls>,
  }

  pub fn run() {
    assert_eq!(Status::lower(&Status::Open), "open");
    assert_eq!(
      <Status as LiftIn<()>>::lift_in(ValueRef::Text("closed"), &()),
      Ok(Status::Closed)
    );
    assert_eq!(
      <Code as LiftIn<()>>::lift_in(ValueRef::Number(Number::int(7)), &()),
      Ok(Code(7))
    );

    let rows = [
      Ticket {
        id: Code(1),
        status: Status::Open,
        title: String::from("alpha"),
        window: SpanBox { start: 1, end: 5 },
        project_id: 10,
      },
      Ticket {
        id: Code(2),
        status: Status::Closed,
        title: String::from("beta"),
        window: SpanBox { start: 3, end: 12 },
        project_id: 10,
      },
      Ticket {
        id: Code(3),
        status: Status::Open,
        title: String::from("gamma"),
        window: SpanBox { start: 4, end: 9 },
        project_id: 10,
      },
    ];
    for row in &rows {
      assert_eq!(check_row(row), Ok(()));
    }

    // Verify Filterable + Sortable bounds generated via `crate = reexported::at`.
    fn filter_and_sort<E>(
      gate: &Gate<'_>,
      filter: &E::Filter,
      order: Vec<E::Order>,
      rows: &[E],
    ) -> Vec<usize>
    where
      E: Filterable<std::alloc::Global>
        + Sortable
        + reexported::at::Entity<Guarding = reexported::at::guard::Ready>,
    {
      let req = gate.read(filter).order(order);
      let checked = gate.check(req).unwrap();
      let matcher = checked.matcher().unwrap();
      let mut kept: Vec<(usize, &E)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| matcher.matches(*r))
        .collect();
      kept.sort_by(|(_, a), (_, b)| matcher.compare(*a, *b));
      kept.into_iter().map(|(idx, _)| idx).collect()
    }

    let settings = Settings::new();
    let gate = Gate::untrusted(&settings);
    let filter = TicketFilter {
      status: Presence::Value(Equal::default().with_eq(Status::Open)),
      window: Presence::Value(SpanBoxFilter {
        overlaps: Presence::Value(Span::new(2, 6)),
        ..SpanBoxFilter::default()
      }),
      ..TicketFilter::default()
    };
    let order = vec![TicketOrder {
      field: TicketField::WindowEnd,
      direction: Presence::Absent,
      nulls: Presence::Absent,
    }];
    let matched = filter_and_sort::<Ticket>(&gate, &filter, order, &rows);
    assert_eq!(matched, vec![2, 0]);

    let key = SortKey::<Ticket>::from(TicketField::Id);
    assert_eq!(key.raw().at(), Ticket::ID.steps());
    let _ = Request::<Project>::list();
  }
}

#[test]
fn all_five_derives_compile_and_run_under_reexported_crate_path() {
  derived::run();
}
