//! Items that a generator wrote, for types that stand elsewhere in its crate: `generator.rs` makes them.

use cribble::{
  Borrows, Cell, Filter, FilterInput, Gate, GuardIn, Holds, Length, LiftIn, Memory, Meta,
  NullOrder, Number, Path, Request, Row, Scalar, Settings, SortKey, ValueRef, check_row,
  input::{Direction, Ordered, Presence, Textual},
  plan::Part,
  read::Reader,
};
use cribble_testkit::memory::Metered;
use std::alloc::{Allocator, Global};

mod rows {
  use packvec::Utf8Bytes;
  use std::alloc::{Allocator, Global};

  #[derive(Debug, PartialEq)]
  pub enum State {
    Todo,
    Done,
  }

  #[derive(Debug, PartialEq)]
  pub enum Level {
    Low,
    Other(u32),
  }

  pub enum Sort<A: Allocator = Global> {
    Bug,
    Other(Utf8Bytes<A>),
  }

  #[derive(Debug, PartialEq)]
  pub struct UserId(pub i64);

  #[derive(Debug, PartialEq)]
  pub struct Digest {
    pub bytes: [u8; 4],
    pub seen: bool,
  }

  pub struct Nick<A: Allocator = Global>(pub Utf8Bytes<A>);

  #[derive(Debug, PartialEq)]
  pub struct Rights(pub u32);

  pub struct Project {
    pub id: i64,
    pub name: String,
  }

  pub struct Issue {
    pub project_id: i64,
    pub no: i64,
    pub parent_no: Option<i64>,
    pub hash: Option<Vec<u8>>,
    pub also_in: Vec<i64>,
    pub stay: Stay,
  }

  /// Its fields are out of reach, and its methods lend them.
  pub struct Stay {
    from: i64,
    to: i64,
  }

  impl Stay {
    pub fn new(from: i64, to: i64) -> Self {
      Self { from, to }
    }

    pub fn start(&self) -> &i64 {
      &self.from
    }

    pub fn end(&self) -> &i64 {
      &self.to
    }
  }

  pub struct Note<A: Allocator = Global> {
    pub text: Utf8Bytes<A>,
  }

  pub enum IssueOrderField {
    ProjectId,
    No,
    ParentNo,
    ProjectName,
    StayEnd,
  }

  pub struct IssueOrder {
    pub field: IssueOrderField,
    pub direction: cribble::input::Presence<cribble::input::Direction>,
    pub nulls: cribble::input::Presence<cribble::input::Nulls>,
  }
}

mod deep_rows {
  use cribble::input::{Direction, Nulls, Presence};

  pub struct Owner {
    pub id: i64,
    pub name: String,
  }

  pub struct Place {
    pub city: String,
    pub owner_id: i64,
  }

  pub struct Team {
    pub id: i64,
    pub owner_id: i64,
    pub place: Place,
  }

  pub struct Task {
    pub id: i64,
    pub team_id: i64,
    pub place: Place,
  }

  pub enum TaskOrderField {
    Id,
    TeamId,
    TeamOwnerName,
    TeamPlaceCity,
    PlaceOwnerName,
  }

  pub struct TaskOrder {
    pub field: TaskOrderField,
    pub direction: Presence<Direction>,
    pub nulls: Presence<Nulls>,
  }
}

mod memory_rows {
  use cribble::input::{Ordered, Presence, Textual};
  use packvec::Utf8Bytes;
  use std::alloc::{Allocator, Global};

  pub struct Issue<A: Allocator = Global> {
    pub id: i64,
    pub title: Utf8Bytes<A>,
  }

  #[derive(Clone, Default)]
  pub struct IssueFilter {
    pub and: Presence<Vec<IssueFilter>>,
    pub or: Presence<Vec<IssueFilter>>,
    pub not: Presence<Box<IssueFilter>>,
    pub id: Presence<Ordered<i64>>,
    pub title: Presence<Textual<String>>,
  }
}

/// A row is seen by whoever asks for its project.
impl GuardIn for rows::Issue {
  type By = i64;

  fn guard_in<'m>(project: &i64, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    generated::IssueFields::PROJECT_ID
      .within(memory)
      .eq(*project)
  }
}

mod generated {
  include!("generated/scalars.rs");
  include!("generated/rows.rs");
  include!("generated/filters.rs");
  mod orders {
    #![forbid(dead_code)]
    use super::{IssueFields, ProjectFields, StayFields};
    include!("generated/orders.rs");
  }
  pub use orders::{OwnerFields, PlaceFields, TaskFields, TeamFields};
}

mod setters {
  use cribble::input::*;
  use std::fmt::Debug;

  include!("generated/setters.rs");
}

/// Whoever decodes a wire begins with nothing, and knows an input by the names of its fields alone.
#[test]
fn an_input_is_filled_by_the_names_of_its_fields() {
  let mut filled = vec![];
  setters::fill(|input| filled.push(format!("{input:?}")));
  let inputs = cribble_model::inputs().iter().map(|input| {
    let fields = input.fields().map(|f| format!("{}: null", f.rust()));
    let fields: Vec<_> = fields.collect();
    format!("{} {{ {} }}", input.name(), fields.join(", "))
  });
  assert_eq!(filled, inputs.collect::<Vec<_>>())
}

#[test]
fn the_items_are_whole() {
  use rows::*;
  assert_eq!(State::ENUM.unwrap().name(), "state");
  assert_eq!(State::lower(&State::Done), "done");
  assert_eq!(Level::lower(&Level::Other(9)), Number::int(9));
  let text = ValueRef::Text;
  assert_eq!(
    <State as LiftIn<()>>::lift_in(text("todo"), &()),
    Ok(State::Todo)
  );
  let memory = Metered::granting_all();
  let long = "a name that does not lie in the handle";
  let made = <Sort<&Metered>>::lift_in(text(long), &&memory).unwrap();
  assert!(memory.held() > 0 && <Sort<&Metered>>::lower(&made) == long);
  assert!(matches!(
    <Sort<&Metered>>::read_in(text("bug"), &&memory),
    Ok(Sort::Bug)
  ));
  let nick = <Nick<&Metered>>::lift_in(text(long), &&memory).unwrap();
  assert_eq!(
    <Nick as Borrows<Nick<&Metered>>>::lower_borrowed(&nick),
    long
  );
  assert_eq!(<Nick as Borrows<str>>::lower_borrowed("ada"), "ada");
  assert_eq!(UserId::lower(&UserId(7)), Number::int(7));
  let digest = <Digest as LiftIn<()>>::lift_in(ValueRef::Bytes(&[1, 2, 3, 4]), &());
  let whole = Digest {
    bytes: [1, 2, 3, 4],
    seen: false,
  };
  assert_eq!((digest, Digest::LENGTH), (Ok(whole), Length::exactly(4)));
  assert_eq!(
    (Rights::ADMIN, Rights::HOLDS),
    (Rights(0x40), Holds::flags(0x41))
  );
}

#[test]
fn the_rows_are_whole() {
  use generated::{IssueFields, ProjectFields, StayFields};
  use rows::*;
  let issue = Issue {
    project_id: 1,
    no: 2,
    parent_no: None,
    hash: Some(vec![7, 8]),
    also_in: vec![3, 4],
    stay: Stay::new(5, 9),
  };
  assert_eq!(check_row(&issue), Ok(()));
  assert!(matches!(
    issue.cell(3),
    Cell::Value(ValueRef::Bytes([7, 8]))
  ));
  let Cell::Row(stay) = issue.cell(5) else {
    panic!("a composite is lent as a row")
  };
  assert!(matches!(stay.cell(1), Cell::Value(ValueRef::Number(v)) if v == Number::int(9)));
  let mut also = 0;
  issue.each(4, &mut |_| {
    also += 1;
    false
  });
  assert_eq!(also, 2);
  let project = Project {
    id: 1,
    name: "web".into(),
  };
  assert_eq!(check_row(&project), Ok(()));
  let memory = Metered::granting_all();
  let note = <packvec::Utf8Bytes<&Metered>>::lift_in(
    ValueRef::Text("a longer note than fits in a handle"),
    &&memory,
  );
  assert_eq!(
    check_row(&Note {
      text: note.unwrap()
    }),
    Ok(())
  );

  let of = Meta::of::<Issue>();
  assert_eq!(
    (of.name(), of.was(), of.revision(), of.is_guarded()),
    ("Issue", &["Ticket"][..], 2, true)
  );
  let of_the_web = IssueFields::PROJECT.is(ProjectFields::NAME.borrowed().eq("web"));
  let _: Filter<Issue> = IssueFields::PARENT.is(of_the_web);
  let _: Filter<Issue> = IssueFields::PARTS.any(IssueFields::STAY.then(StayFields::END).gt(3));
}

#[test]
fn model_orders_compile_beside_and_resolve_three_step_plans() {
  use deep_rows::{Task, TaskOrder, TaskOrderField};
  use generated::{
    IssueFields, OwnerFields, PlaceFields, ProjectFields, StayFields, TaskFields, TeamFields,
  };
  use rows::{Issue, IssueOrder, IssueOrderField};

  let settings = Settings::new().with_null_order(NullOrder::Last);
  let gate = Gate::untrusted(&settings);

  // `rows::Issue` has `module = "crate::rows"` with `Place::Beside` -> bare `IssueFields` / `ProjectFields` / `StayFields`.
  let issue_order = IssueOrder {
    field: IssueOrderField::ProjectName,
    direction: Presence::Value(Direction::Desc),
    nulls: Presence::Absent,
  };
  let issue_checked = gate
    .check(Request::<Issue>::list().order([issue_order]))
    .unwrap()
    .guard(&1)
    .unwrap();
  let issue_plan = issue_checked.plan();
  assert_eq!(issue_plan.links().len(), 1);
  assert_eq!(issue_plan.links()[0].far(), Meta::of::<rows::Project>());
  let issue_keys = issue_plan
    .parts()
    .unwrap()
    .find_map(|p| match p {
      Part::Order(order) => Some(order.keys()),
      _ => None,
    })
    .unwrap();
  assert_eq!(issue_keys[0].member().route(), &[0]);
  assert_eq!(issue_keys[0].member().at(), ProjectFields::NAME.steps());
  assert!(issue_keys[0].is_descending());

  let stay_key = SortKey::<Issue>::from(IssueOrderField::StayEnd);
  assert_eq!(
    stay_key.raw().at(),
    IssueFields::STAY.then(StayFields::END).steps()
  );

  let check_task = |field: TaskOrderField| {
    let order = TaskOrder {
      field,
      direction: Presence::Absent,
      nulls: Presence::Absent,
    };
    gate.check(Request::<Task>::list().order([order])).unwrap()
  };

  // 1) relation + relation + member: `team.owner.name`
  let rr = check_task(TaskOrderField::TeamOwnerName);
  let rr_plan = rr.plan();
  assert_eq!(rr_plan.links().len(), 2);
  assert_eq!(rr_plan.links()[0].from(), Meta::of::<Task>());
  assert_eq!(rr_plan.links()[0].far(), Meta::of::<deep_rows::Team>());
  assert_eq!(rr_plan.links()[1].from(), Meta::of::<deep_rows::Team>());
  assert_eq!(rr_plan.links()[1].far(), Meta::of::<deep_rows::Owner>());
  let rr_keys = rr_plan
    .parts()
    .unwrap()
    .find_map(|p| match p {
      Part::Order(order) => Some(order.keys()),
      _ => None,
    })
    .unwrap();
  assert_eq!(rr_keys[0].member().route(), &[0, 1]);
  assert_eq!(rr_keys[0].member().at(), OwnerFields::NAME.steps());
  assert_eq!(
    SortKey::<Task>::from(TaskOrderField::TeamOwnerName)
      .raw()
      .at(),
    TaskFields::TEAM
      .then(TeamFields::OWNER.then(OwnerFields::NAME))
      .asc()
      .raw()
      .at()
  );

  // 2) relation + composite + member: `team.place.city`
  let rc = check_task(TaskOrderField::TeamPlaceCity);
  let rc_plan = rc.plan();
  assert_eq!(rc_plan.links().len(), 1);
  assert_eq!(rc_plan.links()[0].from(), Meta::of::<Task>());
  assert_eq!(rc_plan.links()[0].far(), Meta::of::<deep_rows::Team>());
  let rc_keys = rc_plan
    .parts()
    .unwrap()
    .find_map(|p| match p {
      Part::Order(order) => Some(order.keys()),
      _ => None,
    })
    .unwrap();
  assert_eq!(rc_keys[0].member().route(), &[0]);
  assert_eq!(
    rc_keys[0].member().at(),
    TeamFields::PLACE.then(PlaceFields::CITY).steps()
  );
  assert_eq!(
    SortKey::<Task>::from(TaskOrderField::TeamPlaceCity)
      .raw()
      .at(),
    TaskFields::TEAM
      .then(TeamFields::PLACE.then(PlaceFields::CITY))
      .asc()
      .raw()
      .at()
  );

  // 3) composite + relation + member: `place.owner.name`
  let cr = check_task(TaskOrderField::PlaceOwnerName);
  let cr_plan = cr.plan();
  assert_eq!(cr_plan.links().len(), 1);
  assert_eq!(cr_plan.links()[0].from(), Meta::of::<Task>());
  assert_eq!(cr_plan.links()[0].prefix(), TaskFields::PLACE.steps());
  assert_eq!(cr_plan.links()[0].far(), Meta::of::<deep_rows::Owner>());
  let cr_keys = cr_plan
    .parts()
    .unwrap()
    .find_map(|p| match p {
      Part::Order(order) => Some(order.keys()),
      _ => None,
    })
    .unwrap();
  assert_eq!(cr_keys[0].member().route(), &[0]);
  assert_eq!(cr_keys[0].member().at(), OwnerFields::NAME.steps());
  assert_eq!(
    SortKey::<Task>::from(TaskOrderField::PlaceOwnerName)
      .raw()
      .at(),
    TaskFields::PLACE
      .to(PlaceFields::OWNER)
      .then(OwnerFields::NAME)
      .asc()
      .raw()
      .at()
  );
}

#[test]
fn a_model_filter_for_a_generic_memory_entity_matches_a_hand_written_one() {
  use memory_rows::{Issue, IssueFilter};
  use packvec::Utf8Bytes;

  #[derive(Clone, Default)]
  struct HandIssueFilter {
    and: Presence<Vec<HandIssueFilter>>,
    or: Presence<Vec<HandIssueFilter>>,
    not: Presence<Box<HandIssueFilter>>,
    id: Presence<Ordered<i64>>,
    title: Presence<Textual<String>>,
  }

  impl FilterInput for HandIssueFilter {
    type Of = Issue;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
      r.and(&self.and);
      r.or(&self.or);
      r.not(&self.not);
      r.member(Issue::ID, &self.id);
      r.member(Issue::TITLE, &self.title);
    }
  }

  fn map_presence<T, U>(p: &Presence<T>, f: impl FnOnce(&T) -> U) -> Presence<U> {
    match p {
      Presence::Absent => Presence::Absent,
      Presence::Null => Presence::Null,
      Presence::Value(v) => Presence::Value(f(v)),
    }
  }

  fn hand_issue(f: &IssueFilter) -> HandIssueFilter {
    HandIssueFilter {
      and: map_presence(&f.and, |v| v.iter().map(hand_issue).collect()),
      or: map_presence(&f.or, |v| v.iter().map(hand_issue).collect()),
      not: map_presence(&f.not, |v| Box::new(hand_issue(v))),
      id: f.id.clone(),
      title: f.title.clone(),
    }
  }

  fn match_ids<A: Allocator>(rows: &[Issue<A>], filter: &impl FilterInput<Of = Issue>) -> Vec<i64> {
    let settings = Settings::new();
    let gate = Gate::untrusted(&settings);
    let checked = gate.check(gate.read(filter)).unwrap();
    let matcher = checked.matcher().unwrap();
    rows
      .iter()
      .filter(|row| matcher.matches(*row))
      .map(|row| row.id)
      .collect()
  }

  let id_path: Path<Issue, i64> = Issue::ID;
  assert_ne!(id_path.steps(), Issue::TITLE.steps());

  let titles = [
    "a long title stored outside the inline handle for alpha",
    "a long title stored outside the inline handle for beta",
    "a long title stored outside the inline handle for alpha two",
    "short",
  ];
  let global_rows: Vec<Issue> = titles
    .iter()
    .enumerate()
    .map(|(i, t)| Issue {
      id: (i + 1) as i64,
      title: Utf8Bytes::lift_in(ValueRef::Text(t), &Global).unwrap(),
    })
    .collect();

  let memory = Metered::granting_all();
  let metered_rows: Vec<Issue<&Metered>> = titles
    .iter()
    .enumerate()
    .map(|(i, t)| Issue {
      id: (i + 1) as i64,
      title: <Utf8Bytes<&Metered>>::lift_in(ValueRef::Text(t), &&memory).unwrap(),
    })
    .collect();
  assert!(memory.held() > 0);

  let filters = [
    IssueFilter::default(),
    IssueFilter {
      id: Ordered::default().with_gt(1).into(),
      ..IssueFilter::default()
    },
    IssueFilter {
      title: Textual::default()
        .with_contains(Utf8Bytes::from("alpha"))
        .into(),
      ..IssueFilter::default()
    },
    IssueFilter {
      and: Presence::Value(vec![
        IssueFilter {
          id: Ordered::default().with_le(3).into(),
          ..IssueFilter::default()
        },
        IssueFilter {
          title: Textual::default()
            .with_contains(Utf8Bytes::from("alpha"))
            .into(),
          ..IssueFilter::default()
        },
      ]),
      ..IssueFilter::default()
    },
    IssueFilter {
      or: Presence::Value(vec![
        IssueFilter {
          id: Ordered::default().with_eq(2).into(),
          ..IssueFilter::default()
        },
        IssueFilter {
          title: Textual::default().with_eq(String::from("short")).into(),
          ..IssueFilter::default()
        },
      ]),
      ..IssueFilter::default()
    },
    IssueFilter {
      not: Presence::Value(Box::new(IssueFilter {
        title: Textual::default()
          .with_contains(Utf8Bytes::from("alpha"))
          .into(),
        ..IssueFilter::default()
      })),
      ..IssueFilter::default()
    },
  ];
  let expected: [&[i64]; 6] = [
    &[1, 2, 3, 4],
    &[2, 3, 4],
    &[1, 3],
    &[1, 3],
    &[2, 4],
    &[2, 4],
  ];

  for (filter, want) in filters.iter().zip(expected) {
    let hand = hand_issue(filter);
    let model_global = match_ids(&global_rows, filter);
    let hand_global = match_ids(&global_rows, &hand);
    assert_eq!(model_global, hand_global);
    assert_eq!(model_global, want);

    let model_metered = match_ids(&metered_rows, filter);
    let hand_metered = match_ids(&metered_rows, &hand);
    assert_eq!(model_metered, hand_metered);
    assert_eq!(model_metered, want);
  }
}
