//! Derived order inputs: every law, and every program that must not compile.
//!
//! case_variant_with_data: "a variant of an order holds no data", at "(i64)"
//! case_variant_with_named_data: "a variant of an order holds no data", at "{ a: i64 }"
//! case_nulls_with_other_word: "this is written `nulls = first` or `nulls = last`", at "middle)]"
//! case_order_on_composite: "`order` stands on an entity", at "order = PlaceOrder"
//! case_at_starts_at_another_entity: E0308, "SortKey<Other>", at "Other::ID"
//! case_bare_direction_without_presence: E0308, "Presence<Direction>", at "direction: Direction"
//! case_extra_field_without_skip: "put `#[cribble(skip)]` on any other field", at "extra:"
//! case_of_missing_on_order_enum: "an order names the entity it sorts", at "NoOfField"
//! case_of_missing_on_order_struct: "an order names the entity it sorts", at "NoOfOrder"
//! case_order_tuple_struct: "an order is a struct with named fields", at "TupleOrder"
//! case_desc_twice: "`desc` is said twice", at "desc)]"
//! case_order_of_another_entity: E0277, "SortKey<WrongOrderEntity>", at "TaskOrder)]"
//! case_skip_on_field: "`skip` is for fields other than `field`", at "skip)]"
//! case_skip_on_direction: "`skip` is for fields other than `direction`", at "skip)]"
//! case_skip_on_nulls: "`skip` is for fields other than `nulls`", at "skip)]"
//! case_two_variants_same_constant: "`AbCode` and `ABCode` both look for `AB_CODE`", at "AbCode,"
//! case_of_composite_on_order_enum: E0277, "Entity", at "Place)]"
//! case_of_composite_on_order_struct: E0277, "Entity", at "Place)]"
#![allow(dead_code, unexpected_cfgs)]

use cribble::{
  Entity, Filterable, Gate, NullOrder, NullPlace, Rejection, Request, Settings, SortKey, Sortable,
  input::{Direction, Nulls, Ordered, Presence, TextualOrNull},
};
use cribble_testkit::memory::Metered;
use std::alloc::Allocator;

#[derive(Clone, Debug, PartialEq, cribble::Entity)]
#[cribble(unguarded)]
struct Project {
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

#[derive(Clone, Debug, PartialEq, cribble::Entity)]
#[cribble(unguarded, filter = TaskFilter, order = TaskOrder)]
struct Task {
  #[cribble(key)]
  id: i64,
  opened: i64,
  #[cribble(max = 64)]
  title: Option<String>,
  #[cribble(client_nulls)]
  due: Option<i64>,
  score: Option<i64>,
  #[cribble(ref(project = Project))]
  project_id: i64,
  place: Option<Place>,
}

#[derive(Clone, Default, cribble::FilterInput)]
#[cribble(of = Task)]
struct TaskFilter {
  id: Presence<Ordered<i64>>,
  title: Presence<TextualOrNull<String>>,
}

#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
enum TaskField {
  Id,
  #[cribble(desc)]
  Opened,
  #[cribble(nulls = last)]
  Title,
  #[cribble(desc, nulls = last)]
  Due,
  #[cribble(nulls = first)]
  Score,
  #[cribble(at = Task::PROJECT.then(Project::NAME), desc, nulls = last)]
  ProjectName,
  #[cribble(at = Task::PLACE.then(Place::CITY), nulls = first)]
  PlaceCity,
}

// Deliberately NOT `Copy` (holds a `String` behind `skip`) so the struct is read by value.
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct TaskOrder {
  field: TaskField,
  direction: Presence<Direction>,
  nulls: Presence<Nulls>,
  #[cribble(skip)]
  note: String,
}

// Struct with omitted `direction` and/or `nulls` (default to `Presence::Absent`).
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct FieldOnlyOrder {
  field: TaskField,
}

#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct DirectionOnlyOrder {
  field: TaskField,
  direction: Presence<Direction>,
}

#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct NullsOnlyOrder {
  field: TaskField,
  nulls: Presence<Nulls>,
}

// Entity with `fields` (constants beside the type).
#[derive(Clone, Debug, PartialEq, cribble::Entity)]
#[cribble(unguarded, fields, order = BesideOrder)]
struct BesideTask {
  #[cribble(key)]
  id: i64,
  #[cribble(client_nulls)]
  rank: Option<i64>,
}

#[derive(cribble::OrderInput)]
#[cribble(of = BesideTask, fields = BesideTaskFields)]
enum BesideField {
  Id,
  #[cribble(desc, nulls = last)]
  Rank,
}

#[derive(cribble::OrderInput)]
#[cribble(of = BesideTask)]
struct BesideOrder {
  field: BesideField,
  direction: Presence<Direction>,
  nulls: Presence<Nulls>,
}

// Custom allocator Filterable + Sortable generic function test.
#[derive(Clone, Debug, PartialEq, cribble::Entity)]
#[cribble(unguarded, filter = AllocTaskFilter<_>, order = AllocTaskOrder)]
struct AllocTask {
  #[cribble(key)]
  id: i64,
  score: i64,
}

#[derive(cribble::FilterInput)]
#[cribble(of = AllocTask, allocator = A)]
struct AllocTaskFilter<A: Allocator = std::alloc::Global> {
  id: Presence<Ordered<i64, A>>,
}

impl<A: Allocator + Clone> AllocTaskFilter<A> {
  fn empty() -> Self {
    Self {
      id: Presence::Absent,
    }
  }
}

#[derive(cribble::OrderInput)]
#[cribble(of = AllocTask)]
enum AllocTaskField {
  #[cribble(desc)]
  Score,
}

#[derive(cribble::OrderInput)]
#[cribble(of = AllocTask)]
struct AllocTaskOrder {
  field: AllocTaskField,
  direction: Presence<Direction>,
  nulls: Presence<Nulls>,
}

fn sorted_ids(settings: &Settings, rows: &[Task], by: Vec<TaskOrder>) -> Vec<i64> {
  let req = Request::<Task>::list().order(by);
  let checked = Gate::untrusted(settings).check(req).unwrap();
  let matcher = checked.matcher().unwrap();
  let mut out: Vec<&Task> = rows.iter().collect();
  out.sort_by(|a, b| matcher.compare(*a, *b));
  out.into_iter().map(|r| r.id).collect()
}

fn make_task(
  id: i64,
  opened: i64,
  title: Option<&str>,
  due: Option<i64>,
  score: Option<i64>,
) -> Task {
  Task {
    id,
    opened,
    title: title.map(String::from),
    due,
    score,
    project_id: 1,
    place: None,
  }
}

// ---- A variant's `desc` and `nulls` hold where the client is silent, and the client's
// word replaces them where it may (and is refused where `client_nulls` is not set).

#[test]
fn variant_desc_and_nulls_hold_when_silent_and_client_word_replaces_them_where_allowed() {
  let explicit = Settings::new().with_null_order(NullOrder::Explicit);
  let rows = [
    make_task(1, 10, None, None, None),
    make_task(2, 30, Some("b"), Some(20), Some(20)),
    make_task(3, 20, Some("a"), Some(10), Some(10)),
  ];

  // Variant `Opened` has `desc`: client silent -> descending (30, 20, 10 => ids 2, 3, 1).
  assert_eq!(
    sorted_ids(
      &explicit,
      &rows,
      vec![TaskOrder {
        field: TaskField::Opened,
        direction: Presence::Absent,
        nulls: Presence::Absent,
        note: String::from("silent"),
      }]
    ),
    vec![2, 3, 1]
  );

  // Client overrides `Opened` with `Direction::Asc` -> ascending (10, 20, 30 => ids 1, 3, 2).
  assert_eq!(
    sorted_ids(
      &explicit,
      &rows,
      vec![TaskOrder {
        field: TaskField::Opened,
        direction: Presence::Value(Direction::Asc),
        nulls: Presence::Absent,
        note: String::from("asc"),
      }]
    ),
    vec![1, 3, 2]
  );

  // Variant `Title` has `nulls = last` (no `client_nulls` on `title`):
  // - Under `NullOrder::Explicit`, silent client succeeds because variant's `nulls = last` is the
  //   service's word (ids: "a" -> 3, "b" -> 2, None -> 1).
  assert_eq!(
    sorted_ids(
      &explicit,
      &rows,
      vec![TaskOrder {
        field: TaskField::Title,
        direction: Presence::Absent,
        nulls: Presence::Absent,
        note: String::new(),
      }]
    ),
    vec![3, 2, 1]
  );

  // - Client sending `nulls` on `title` (which has no `client_nulls`) is refused by `NullPlace`.
  let req = Request::<Task>::list().order(vec![TaskOrder {
    field: TaskField::Title,
    direction: Presence::Absent,
    nulls: Presence::Value(Nulls::First),
    note: String::new(),
  }]);
  let err = Gate::untrusted(&explicit).check(req).unwrap_err();
  assert!(matches!(err, Rejection::NullPlace(_)), "{err:?}");

  // Variant `Due` has `desc, nulls = last` and member `due` has `client_nulls`:
  // - Silent client: desc with nulls last (20 -> 2, 10 -> 3, None -> 1).
  assert_eq!(
    sorted_ids(
      &explicit,
      &rows,
      vec![TaskOrder {
        field: TaskField::Due,
        direction: Presence::Absent,
        nulls: Presence::Absent,
        note: String::new(),
      }]
    ),
    vec![2, 3, 1]
  );

  // - Client overrides direction to `Asc` and nulls to `First`: (None -> 1, 10 -> 3, 20 -> 2).
  assert_eq!(
    sorted_ids(
      &explicit,
      &rows,
      vec![TaskOrder {
        field: TaskField::Due,
        direction: Presence::Value(Direction::Asc),
        nulls: Presence::Value(Nulls::First),
        note: String::new(),
      }]
    ),
    vec![1, 3, 2]
  );

  // Variant `Score` has `nulls = first` (default asc): (None -> 1, 10 -> 3, 20 -> 2).
  assert_eq!(
    sorted_ids(
      &explicit,
      &rows,
      vec![TaskOrder {
        field: TaskField::Score,
        direction: Presence::Absent,
        nulls: Presence::Absent,
        note: String::new(),
      }]
    ),
    vec![1, 3, 2]
  );

  // Client sending `Presence::Null` for direction or nulls is refused with `Rejection::Null`.
  let null_dir = Request::<Task>::list().order(vec![TaskOrder {
    field: TaskField::Due,
    direction: Presence::Null,
    nulls: Presence::Absent,
    note: String::new(),
  }]);
  assert!(matches!(
    Gate::untrusted(&explicit).check(null_dir).unwrap_err(),
    Rejection::Null(_)
  ));
  let null_place = Request::<Task>::list().order(vec![TaskOrder {
    field: TaskField::Due,
    direction: Presence::Absent,
    nulls: Presence::Null,
    note: String::new(),
  }]);
  assert!(matches!(
    Gate::untrusted(&explicit).check(null_place).unwrap_err(),
    Rejection::Null(_)
  ));

  // Variant through reference (`ProjectName`) has `desc, nulls = last`, which lets it pass
  // `NullOrder::Explicit` without the client sending `nulls` (since path through reference is nullable).
  let by_project = SortKey::<Task>::from(TaskField::ProjectName);
  assert!(by_project.raw().is_descending());
  assert_eq!(by_project.raw().nulls(), Some(NullPlace::Last));
  assert_eq!(
    by_project.raw().at(),
    Task::PROJECT.then(Project::NAME).asc().raw().at()
  );

  // Variant through composite (`PlaceCity`) holds its path and `nulls = first`.
  let by_city = SortKey::<Task>::from(TaskField::PlaceCity);
  assert!(!by_city.raw().is_descending());
  assert_eq!(by_city.raw().nulls(), Some(NullPlace::First));
  assert_eq!(by_city.raw().at(), Task::PLACE.then(Place::CITY).steps());
}

#[test]
fn omitted_direction_and_nulls_fields_default_to_absent_and_fields_attribute_works() {
  let explicit = Settings::new().with_null_order(NullOrder::Explicit);
  let rows = [
    make_task(1, 10, None, None, None),
    make_task(2, 30, Some("b"), Some(20), Some(20)),
    make_task(3, 20, Some("a"), Some(10), Some(10)),
  ];

  // FieldOnlyOrder keeps variant's `desc, nulls = last`.
  let req = Request::<Task>::list().order(vec![FieldOnlyOrder {
    field: TaskField::Due,
  }]);
  let checked = Gate::untrusted(&explicit).check(req).unwrap();
  let matcher = checked.matcher().unwrap();
  let mut ordered: Vec<&Task> = rows.iter().collect();
  ordered.sort_by(|a, b| matcher.compare(*a, *b));
  assert_eq!(
    ordered.into_iter().map(|r| r.id).collect::<Vec<_>>(),
    vec![2, 3, 1]
  );

  // DirectionOnlyOrder overrides direction while leaving nulls absent (variant's `nulls = last` holds).
  let req = Request::<Task>::list().order(vec![DirectionOnlyOrder {
    field: TaskField::Due,
    direction: Presence::Value(Direction::Asc),
  }]);
  let checked = Gate::untrusted(&explicit).check(req).unwrap();
  let matcher = checked.matcher().unwrap();
  let mut ordered: Vec<&Task> = rows.iter().collect();
  ordered.sort_by(|a, b| matcher.compare(*a, *b));
  assert_eq!(
    ordered.into_iter().map(|r| r.id).collect::<Vec<_>>(),
    vec![3, 2, 1]
  );

  // NullsOnlyOrder overrides nulls while leaving direction absent (variant's `desc` holds).
  let req = Request::<Task>::list().order(vec![NullsOnlyOrder {
    field: TaskField::Due,
    nulls: Presence::Value(Nulls::First),
  }]);
  let checked = Gate::untrusted(&explicit).check(req).unwrap();
  let matcher = checked.matcher().unwrap();
  let mut ordered: Vec<&Task> = rows.iter().collect();
  ordered.sort_by(|a, b| matcher.compare(*a, *b));
  assert_eq!(
    ordered.into_iter().map(|r| r.id).collect::<Vec<_>>(),
    vec![1, 2, 3]
  );

  // `fields = BesideTaskFields` on enum and `order = BesideOrder` on entity work end-to-end.
  let beside_rows = [
    BesideTask { id: 1, rank: None },
    BesideTask {
      id: 2,
      rank: Some(5),
    },
    BesideTask {
      id: 3,
      rank: Some(9),
    },
  ];
  let req = Request::<BesideTask>::list().order(vec![BesideOrder {
    field: BesideField::Rank,
    direction: Presence::Absent,
    nulls: Presence::Absent,
  }]);
  let checked = Gate::untrusted(&explicit).check(req).unwrap();
  let matcher = checked.matcher().unwrap();
  let mut ordered: Vec<&BesideTask> = beside_rows.iter().collect();
  ordered.sort_by(|a, b| matcher.compare(*a, *b));
  assert_eq!(
    ordered.into_iter().map(|r| r.id).collect::<Vec<_>>(),
    vec![3, 2, 1]
  );
}

// ---- Generic code over `E: Filterable<M> + Sortable` reads and sorts in a non-default memory.

#[test]
fn generic_filterable_and_sortable_code_reads_and_sorts_in_custom_allocator() {
  fn read_and_sort<E, M>(
    gate: &Gate<'_>,
    memory: M,
    filter: &E::Filter,
    by: Vec<E::Order>,
    rows: &mut [E],
  ) where
    E: Filterable<M> + Sortable + Entity<Guarding = cribble::guard::Ready>,
    M: Allocator + Clone,
  {
    let req = gate.read_in(filter, memory).order(by);
    let checked = gate.check(req).unwrap();
    let matcher = checked.matcher().unwrap();
    rows.sort_by(|a, b| matcher.compare(a, b));
  }

  let metered = Metered::granting_all();
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let filter: AllocTaskFilter<&Metered> = AllocTaskFilter {
    id: Presence::Value(Ordered::default().with_ge(1)),
  };
  let mut rows = [
    AllocTask { id: 1, score: 10 },
    AllocTask { id: 2, score: 30 },
    AllocTask { id: 3, score: 20 },
  ];
  read_and_sort::<AllocTask, &Metered>(
    &gate,
    &metered,
    &filter,
    vec![AllocTaskOrder {
      field: AllocTaskField::Score,
      direction: Presence::Absent,
      nulls: Presence::Absent,
    }],
    &mut rows,
  );
  assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![2, 3, 1]);
  let _ = AllocTaskFilter::<&Metered>::empty();
}

// ---- A variant switched off by `cfg` takes its arm with it (builds both OFF and ON).

#[test]
fn cfg_gated_variant_takes_its_arm_with_it() {
  #[derive(cribble::OrderInput)]
  #[cribble(of = Task)]
  enum CfgField {
    Id,
    #[cfg(any())]
    GhostVariantThatHasNoMember,
    #[cfg(test)]
    Opened,
    #[cfg(order_cfg_probe)]
    #[cribble(desc)]
    Due,
  }

  assert_eq!(
    SortKey::<Task>::from(CfgField::Id).raw().at(),
    Task::ID.steps()
  );
  assert_eq!(
    SortKey::<Task>::from(CfgField::Opened).raw().at(),
    Task::OPENED.steps()
  );
  #[cfg(order_cfg_probe)]
  {
    let k = SortKey::<Task>::from(CfgField::Due);
    assert_eq!(k.raw().at(), Task::DUE.steps());
    assert!(k.raw().is_descending());
  }
}

// ---- Custom `crate = ..` works on both enum and struct.

#[test]
fn custom_crate_path_works_for_order_input() {
  mod inner {
    pub use cribble as reexported;
  }

  #[derive(cribble::OrderInput)]
  #[cribble(of = Task, crate = inner::reexported)]
  enum AliasedField {
    Id,
  }

  #[derive(cribble::OrderInput)]
  #[cribble(of = Task, crate = inner::reexported)]
  struct AliasedOrder {
    field: AliasedField,
    direction: cribble::input::Presence<Direction>,
  }

  let k = SortKey::<Task>::from(AliasedOrder {
    field: AliasedField::Id,
    direction: Presence::Value(Direction::Desc),
  });
  assert!(k.raw().is_descending());
}

// ---- Generic `of = E` works for multiple entities, `at = __entity()` calls the user's function,
// and derived order items compile under `#![forbid(dead_code)]`.

#[test]
fn generic_of_parameter_works_for_multiple_entities() {
  #[derive(cribble::OrderInput)]
  #[cribble(of = E)]
  struct By<E: Entity> {
    field: SortKey<E>,
    direction: Presence<Direction>,
    nulls: Presence<Nulls>,
  }

  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);

  // Used for `Task`: overrides `TaskField::Opened` (`desc`) back to `Asc`.
  let task_rows = [
    make_task(1, 30, None, None, None),
    make_task(2, 10, None, None, None),
    make_task(3, 20, None, None, None),
  ];
  let task_req = Request::<Task>::list().order([By::<Task> {
    field: SortKey::from(TaskField::Opened),
    direction: Presence::Value(Direction::Asc),
    nulls: Presence::Absent,
  }]);
  let task_checked = gate.check(task_req).unwrap();
  let task_matcher = task_checked.matcher().unwrap();
  let mut tasks: Vec<&Task> = task_rows.iter().collect();
  tasks.sort_by(|a, b| task_matcher.compare(*a, *b));
  assert_eq!(
    tasks.into_iter().map(|r| r.id).collect::<Vec<_>>(),
    vec![2, 3, 1]
  );

  // Used for `Project`: sorts descending by `Project::ID`.
  let project_rows = [
    Project {
      id: 1,
      name: String::from("alpha"),
    },
    Project {
      id: 3,
      name: String::from("gamma"),
    },
    Project {
      id: 2,
      name: String::from("beta"),
    },
  ];
  let project_req = Request::<Project>::list().order([By::<Project> {
    field: Project::ID.asc(),
    direction: Presence::Value(Direction::Desc),
    nulls: Presence::Absent,
  }]);
  let project_checked = gate.check(project_req).unwrap();
  let project_matcher = project_checked.matcher().unwrap();
  let mut projects: Vec<&Project> = project_rows.iter().collect();
  projects.sort_by(|a, b| project_matcher.compare(*a, *b));
  assert_eq!(
    projects.into_iter().map(|r| r.id).collect::<Vec<_>>(),
    vec![3, 2, 1]
  );
}

#[test]
fn variant_at_can_call_user_entity_helper() {
  fn __entity() -> cribble::PathTo<Task, i64> {
    Task::ID
  }

  #[derive(cribble::OrderInput)]
  #[cribble(of = Task)]
  enum UserEntityFnField {
    #[cribble(at = __entity(), desc)]
    Id,
  }

  let k = SortKey::<Task>::from(UserEntityFnField::Id);
  assert_eq!(k.raw().at(), Task::ID.steps());
  assert!(k.raw().is_descending());
}

mod forbid_dead_code {
  #![forbid(dead_code)]

  use super::Task;
  use cribble::{
    SortKey,
    input::{Direction, Nulls, Presence},
  };

  #[derive(cribble::OrderInput)]
  #[cribble(of = Task)]
  enum StrictField {
    Id,
  }

  #[derive(cribble::OrderInput)]
  #[cribble(of = Task)]
  struct StrictOrder {
    field: StrictField,
    direction: Presence<Direction>,
    nulls: Presence<Nulls>,
  }

  #[test]
  fn derived_order_compiles_under_forbid_dead_code() {
    let k = SortKey::<Task>::from(StrictOrder {
      field: StrictField::Id,
      direction: Presence::Value(Direction::Desc),
      nulls: Presence::Absent,
    });
    assert_eq!(k.raw().at(), Task::ID.steps());
    assert!(k.raw().is_descending());
  }
}

// =========================================================================
// Programs that must not compile
// =========================================================================

#[cfg(case_variant_with_data)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
enum VariantWithData {
  Id(i64),
}

#[cfg(case_variant_with_named_data)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
enum VariantWithNamedData {
  Id { a: i64 },
}

#[cfg(case_nulls_with_other_word)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
enum BadNullsWord {
  #[cribble(nulls = middle)]
  Title,
}

#[cfg(case_order_on_composite)]
#[derive(cribble::Composite)]
#[cribble(order = PlaceOrder)]
struct CompositeWithOrder {
  city: String,
}

#[cfg(case_at_starts_at_another_entity)]
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Other {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_at_starts_at_another_entity)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
enum WrongEntityVariant {
  #[cribble(at = Other::ID)]
  OtherId,
}

#[cfg(case_bare_direction_without_presence)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct BareDirectionOrder {
  field: TaskField,
  direction: Direction,
}

#[cfg(case_extra_field_without_skip)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct ExtraFieldOrder {
  field: TaskField,
  extra: i32,
}

#[cfg(case_of_missing_on_order_enum)]
#[derive(cribble::OrderInput)]
enum NoOfField {
  Id,
}

#[cfg(case_of_missing_on_order_struct)]
#[derive(cribble::OrderInput)]
struct NoOfOrder {
  field: TaskField,
}

#[cfg(case_order_tuple_struct)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct TupleOrder(TaskField);

#[cfg(case_desc_twice)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
enum DescTwiceField {
  #[cribble(desc, desc)]
  Id,
}

#[cfg(case_order_of_another_entity)]
#[derive(cribble::Entity)]
#[cribble(unguarded, order = TaskOrder)]
struct WrongOrderEntity {
  #[cribble(key)]
  id: i64,
}

#[cfg(case_skip_on_field)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct SkipOnField {
  #[cribble(skip)]
  field: TaskField,
}

#[cfg(case_skip_on_direction)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct SkipOnDirection {
  field: TaskField,
  #[cribble(skip)]
  direction: Presence<Direction>,
}

#[cfg(case_skip_on_nulls)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
struct SkipOnNulls {
  field: TaskField,
  #[cribble(skip)]
  nulls: Presence<Nulls>,
}

#[cfg(case_two_variants_same_constant)]
#[derive(cribble::OrderInput)]
#[cribble(of = Task)]
enum TwoVariantsSameConstant {
  ABCode,
  AbCode,
}

#[cfg(case_of_composite_on_order_enum)]
#[derive(cribble::OrderInput)]
#[cribble(of = Place)]
enum CompositeField {
  City,
}

#[cfg(case_of_composite_on_order_struct)]
struct CompositeKey;

#[cfg(case_of_composite_on_order_struct)]
impl From<CompositeKey> for SortKey<Place> {
  fn from(_: CompositeKey) -> Self {
    Place::CITY.asc()
  }
}

#[cfg(case_of_composite_on_order_struct)]
#[derive(cribble::OrderInput)]
#[cribble(of = Place)]
struct CompositeOrder {
  field: CompositeKey,
}
