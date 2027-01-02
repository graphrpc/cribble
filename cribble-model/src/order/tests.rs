use super::*;
use crate::{
  Access, AskedAs, BackTie, CompositeShape, Guarding, Member, Model, NullPlace, Ops, Options,
  Place, ReferenceTie, Relation, Role, Shape, SortBy, Tie,
};
use std::{string::ToString, vec};

fn asked(name: &str, rust: &str, said: &str, shape: Shape) -> Member {
  Member::new(name, rust).with_asked(AskedAs::new(said, shape))
}

fn project_model() -> Model {
  Model::entity("Project", "", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "String", "ID", Shape::One(Ops::Ordered)))
    .with_member(asked("name", "String", "String", Shape::One(Ops::Textual)))
    .with_member(asked("state", "State", "State", Shape::One(Ops::Equal)))
    .with_member(asked(
      "tags",
      "Vec<String>",
      "String",
      Shape::many(Shape::One(Ops::Textual)),
    ))
    .with_relation(
      Relation::new(
        "issues",
        "Issue",
        "Issue",
        Tie::Back(BackTie::new("Issue::PROJECT")),
      )
      .with_asked(true),
    )
}

fn place_model() -> Model {
  Model::composite("Place", "", Ops::Opaque)
    .with_member(asked("city", "String", "String", Shape::One(Ops::Textual)))
    .with_member(
      Member::new("floor", "Option<i32>")
        .with_asked(AskedAs::or_null("Int", Shape::One(Ops::Ordered))),
    )
    .with_member(asked(
      "notes",
      "Vec<String>",
      "String",
      Shape::many(Shape::One(Ops::Textual)),
    ))
}

fn example_issue() -> Model {
  let project = Relation::new(
    "project",
    "Project",
    "Project",
    Tie::Reference(ReferenceTie::new(vec!["projectId".into()])),
  )
  .with_asked(true);
  let comments = Relation::new(
    "comments",
    "Comment",
    "Comment",
    Tie::Back(BackTie::new("Comment::ISSUE")),
  )
  .with_asked(true);
  Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_sort_path(vec!["project".into(), "name".into()])
    .with_member(asked("id", "String", "ID", Shape::One(Ops::Ordered)))
    .with_member(asked("votes", "i32", "Int", Shape::One(Ops::Ordered)))
    .with_member(
      Member::new("title", "Option<String>")
        .with_asked(AskedAs::or_null("String", Shape::One(Ops::Textual))),
    )
    .with_member(asked("state", "State", "State", Shape::One(Ops::Equal)))
    .with_member(
      Member::new("place", "Option<Place>").with_asked(AskedAs::or_null(
        "Place",
        Shape::Composite(CompositeShape::new("Place").with_asked(true)),
      )),
    )
    .with_member(asked(
      "tags",
      "Vec<String>",
      "String",
      Shape::many(Shape::One(Ops::Textual)),
    ))
    .with_member(
      asked("projectId", "String", "ID", Shape::One(Ops::Ordered))
        .with_access(Access::Field("project_id".into())),
    )
    .with_relation(project)
    .with_relation(comments)
}

#[test]
fn example_entity_order_has_ordered_members_then_sort_by_and_three_fields() {
  let issue = example_issue();
  let project = project_model();
  let options = Options::new();
  let model = order_model(&issue, &options, [&project]).unwrap().unwrap();
  assert_eq!(model.name(), "IssueOrder");
  assert_eq!(model.field_enum(), "IssueOrderField");
  assert_eq!(model.of(), "Issue");
  assert_eq!(model.path(), "IssueOrder");
  assert_eq!(model.field_enum_path(), "IssueOrderField");

  let got: Vec<(&str, &str, &str, String, bool, Option<NullPlace>)> = model
    .variants()
    .iter()
    .map(|v| {
      (
        v.name(),
        v.rust(),
        v.wire(),
        v.expression(),
        v.is_descending(),
        v.nulls(),
      )
    })
    .collect();
  assert_eq!(
    got,
    vec![
      ("id", "Id", "ID", "IssueFields::ID".into(), false, None),
      (
        "votes",
        "Votes",
        "VOTES",
        "IssueFields::VOTES".into(),
        false,
        None
      ),
      (
        "title",
        "Title",
        "TITLE",
        "IssueFields::TITLE".into(),
        false,
        None
      ),
      (
        "projectId",
        "ProjectId",
        "PROJECT_ID",
        "IssueFields::PROJECT_ID".into(),
        false,
        None,
      ),
      (
        "project_name",
        "ProjectName",
        "PROJECT_NAME",
        "IssueFields::PROJECT.then(ProjectFields::NAME)".into(),
        false,
        None,
      ),
    ]
  );

  let fields: Vec<(&str, &str, String)> = model
    .fields()
    .iter()
    .map(|f| (f.rust(), f.wire(), f.input().to_string()))
    .collect();
  assert_eq!(
    fields,
    vec![
      ("field", "field", "IssueOrderField".into()),
      ("direction", "direction", "Direction".into()),
      ("nulls", "nulls", "Nulls".into()),
    ]
  );

  // OnType places constants on the entity and target types directly.
  let on_type = Options::new().with_constants(Place::OnType);
  let on_type_model = order_model(&issue, &on_type, [&project]).unwrap().unwrap();
  assert_eq!(on_type_model.variants()[0].expression(), "Issue::ID");
  assert_eq!(
    on_type_model.variants()[4].expression(),
    "Issue::PROJECT.then(Project::NAME)"
  );
  assert_eq!(on_type_model.variants()[4].steps().len(), 2);
  assert_eq!(on_type_model.variants()[4].steps()[0].on(), "Issue");
  assert_eq!(on_type_model.variants()[4].steps()[0].constant(), "PROJECT");
  assert_eq!(on_type_model.variants()[4].steps()[1].on(), "Project");
  assert_eq!(on_type_model.variants()[4].steps()[1].constant(), "NAME");
}

#[test]
fn sort_by_supports_name_desc_nulls_and_composite_paths_and_without_drops_variants() {
  let issue = example_issue()
    .with_sort_by_path(
      SortBy::new(vec!["place".into(), "city".into()])
        .with_name("home_city")
        .with_desc(true)
        .with_nulls(NullPlace::Last),
    )
    .with_sort_by_path(
      SortBy::new(vec!["place".into(), "floor".into()]).with_nulls(NullPlace::First),
    );
  let project = project_model();
  let place = place_model();
  let options = Options::new().with_constants(Place::OnType);
  let model = order_model(&issue, &options, [&project, &place])
    .unwrap()
    .unwrap();
  let by_city = model
    .variants()
    .iter()
    .find(|v| v.rust() == "HomeCity")
    .unwrap();
  assert_eq!(by_city.name(), "home_city");
  assert_eq!(by_city.wire(), "HOME_CITY");
  assert_eq!(by_city.expression(), "Issue::PLACE.then(Place::CITY)");
  assert!(by_city.is_descending());
  assert_eq!(by_city.nulls(), Some(NullPlace::Last));

  let by_floor = model
    .variants()
    .iter()
    .find(|v| v.rust() == "PlaceFloor")
    .unwrap();
  assert_eq!(by_floor.name(), "place_floor");
  assert_eq!(by_floor.wire(), "PLACE_FLOOR");
  assert!(!by_floor.is_descending());
  assert_eq!(by_floor.nulls(), Some(NullPlace::First));

  // `without` matches by Rust name, wire name, or exact neutral name (member, explicit path name,
  // or joined steps), and leaves non-matching names untouched.
  let untouched = model.clone().without("_id").without("place_city");
  assert_eq!(untouched.variants().len(), model.variants().len());

  let slim = model
    .without("Title")
    .without("VOTES")
    .without("home_city")
    .without("place_floor");
  let names: Vec<&str> = slim.variants().iter().map(OrderVariant::rust).collect();
  assert_eq!(names, vec!["Id", "ProjectId", "ProjectName"]);
}

#[test]
fn composite_or_left_out_order_returns_none() {
  let place = place_model();
  assert_eq!(order_model(&place, &Options::new(), []).unwrap(), None);

  let issue = example_issue();
  let project = project_model();
  let no_order = Options::new().with_left_out(Role::Order);
  assert_eq!(order_model(&issue, &no_order, [&project]).unwrap(), None);
  let no_enum = Options::new().with_left_out(Role::OrderField);
  assert_eq!(order_model(&issue, &no_enum, [&project]).unwrap(), None);
}

#[test]
fn invalid_sort_by_paths_name_the_path_and_step() {
  let project = project_model();
  let place = place_model();
  let options = Options::new();

  let run = |steps: &[&str]| {
    let mut issue = example_issue();
    issue = issue.with_sort_by(vec![SortBy::new(
      steps.iter().map(|s| (*s).to_owned()).collect(),
    )]);
    order_model(&issue, &options, [&project, &place])
      .unwrap_err()
      .to_string()
  };

  // Unknown step at step 0 (before traversing any target)
  let err = run(&["missing", "name"]);
  assert!(
    err.contains("`missing.name`")
      && err.contains("(at `missing`)")
      && err.contains("no such member or relation"),
    "{err}"
  );
  // Goes over many at step 0 (relation to many)
  let err = run(&["comments", "id"]);
  assert!(
    err.contains("`comments.id`") && err.contains("(at `comments`)") && err.contains("many"),
    "{err}"
  );
  // Goes over many at step 0 (collection member)
  let err = run(&["tags", "x"]);
  assert!(
    err.contains("`tags.x`") && err.contains("(at `tags`)") && err.contains("many"),
    "{err}"
  );
  // Unknown step at target
  let err = run(&["project", "missing"]);
  assert!(
    err.contains("`project.missing`") && err.contains("`missing`"),
    "{err}"
  );
  // Goes over many (collection)
  let err = run(&["place", "notes"]);
  assert!(
    err.contains("`place.notes`") && err.contains("`notes`") && err.contains("many"),
    "{err}"
  );
  // Goes over many (relation to many)
  let err = run(&["project", "issues", "title"]);
  assert!(
    err.contains("`project.issues.title`") && err.contains("`issues`") && err.contains("many"),
    "{err}"
  );
  // Ends at member without an order (Equal enum)
  let err = run(&["project", "state"]);
  assert!(
    err.contains("`project.state`") && err.contains("`state`") && err.contains("no order"),
    "{err}"
  );
  // Intermediate step is a scalar (cannot traverse further)
  let err = run(&["project", "name", "len"]);
  assert!(
    err.contains("`project.name.len`") && err.contains("`name`"),
    "{err}"
  );
  // Ends at a composite (no order on composite as a whole)
  let nested = Model::composite("Wrapper", "", Ops::Ordered).with_member(asked(
    "place",
    "Place",
    "Place",
    Shape::Composite(CompositeShape::new("Place")),
  ));
  let entity = Model::entity("Item", "", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked(
      "wrap",
      "Wrapper",
      "Wrapper",
      Shape::Composite(CompositeShape::new("Wrapper")),
    ))
    .with_sort_path(vec!["wrap".into(), "place".into()]);
  let err = order_model(&entity, &options, [&nested, &place])
    .unwrap_err()
    .to_string();
  assert!(
    err.contains("`wrap.place`") && err.contains("`place`") && err.contains("no order"),
    "{err}"
  );
}

#[test]
fn colliding_order_variants_name_both_and_say_how_to_mend() {
  let project = project_model();
  let options = Options::new();

  // Member `project_name` beside path `project.name`
  let clash_member_path = example_issue().with_member(asked(
    "project_name",
    "String",
    "String",
    Shape::One(Ops::Textual),
  ));
  let err = order_model(&clash_member_path, &options, [&project])
    .unwrap_err()
    .to_string();
  assert!(
    err.contains("IssueOrderField")
      && err.contains("member `project_name`")
      && err.contains("path `project.name`")
      && err.contains("name = \"..\""),
    "{err}"
  );

  // Giving the path a name of its own mends it
  let mended = clash_member_path.with_sort_by(vec![
    SortBy::new(vec!["project".into(), "name".into()]).with_name("of_project"),
  ]);
  assert!(order_model(&mended, &options, [&project]).is_ok());

  // Two paths colliding with each other (one unnamed, one explicitly named)
  let place = place_model();
  let clash_two_paths = example_issue()
    .with_sort_by_path(SortBy::new(vec!["place".into(), "city".into()]).with_name("project_name"));
  let err = order_model(&clash_two_paths, &options, [&project, &place])
    .unwrap_err()
    .to_string();
  assert!(
    err.contains("path `project.name` and path `place.city`, named `project_name`")
      && err.contains("a name of its own"),
    "{err}"
  );

  // Two explicit names on the same path (`due_date` and `dueDate` on `schedule.due`)
  let schedule = Model::composite("Schedule", "", Ops::Opaque).with_member(asked(
    "due",
    "i64",
    "Int",
    Shape::One(Ops::Ordered),
  ));
  let same_path_two_names = Model::entity("Item", "", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked(
      "schedule",
      "Schedule",
      "Schedule",
      Shape::Composite(CompositeShape::new("Schedule")),
    ))
    .with_sort_by_path(SortBy::new(vec!["schedule".into(), "due".into()]).with_name("due_date"))
    .with_sort_by_path(SortBy::new(vec!["schedule".into(), "due".into()]).with_name("dueDate"));
  let err = order_model(&same_path_two_names, &options, [&schedule])
    .unwrap_err()
    .to_string();
  assert_eq!(
    err,
    "`Item` (`ItemOrderField`): path `schedule.due`, named `due_date` and path `schedule.due`, named `dueDate` both have the name `DueDate`: give one of the paths a name of its own"
  );

  // Two members colliding in Rust/wire variant name (`foo_bar` vs `fooBar`)
  let two_members = Model::entity("Item", "", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked("foo_bar", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(
      asked("fooBar", "i64", "Int", Shape::One(Ops::Ordered))
        .with_access(Access::Field("other".into())),
    );
  let err = order_model(&two_members, &options, [])
    .unwrap_err()
    .to_string();
  assert!(
    err.contains("member `foo_bar`")
      && err.contains("member `fooBar`")
      && err.contains("name = \"..\""),
    "{err}"
  );
}

#[test]
fn three_step_expression_right_associates_and_beside_uses_bare_holders() {
  let user = Model::entity("User", "crate::rows", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked("name", "String", "String", Shape::One(Ops::Textual)));
  let place = Model::composite("Place", "crate::rows", Ops::Opaque)
    .with_member(asked("city", "String", "String", Shape::One(Ops::Textual)))
    .with_member(asked("owner_id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_relation(
      Relation::new(
        "owner",
        "User",
        "crate::rows::User",
        Tie::Reference(ReferenceTie::new(vec!["owner_id".into()])),
      )
      .with_asked(true),
    );
  let project = Model::entity("Project", "crate::rows", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked("owner_id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked(
      "place",
      "crate::rows::Place",
      "Place",
      Shape::Composite(CompositeShape::new("Place").with_asked(true)),
    ))
    .with_relation(
      Relation::new(
        "owner",
        "User",
        "crate::rows::User",
        Tie::Reference(ReferenceTie::new(vec!["owner_id".into()])),
      )
      .with_asked(true),
    );
  let issue = Model::entity("Issue", "crate::rows", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked("project_id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked(
      "place",
      "crate::rows::Place",
      "Place",
      Shape::Composite(CompositeShape::new("Place").with_asked(true)),
    ))
    .with_relation(
      Relation::new(
        "project",
        "Project",
        "crate::rows::Project",
        Tie::Reference(ReferenceTie::new(vec!["project_id".into()])),
      )
      .with_asked(true),
    )
    .with_sort_path(vec!["project".into(), "owner".into(), "name".into()])
    .with_sort_path(vec!["project".into(), "place".into(), "city".into()])
    .with_sort_path(vec!["place".into(), "owner".into(), "name".into()]);

  let beside = order_model(&issue, &Options::new(), [&project, &place, &user])
    .unwrap()
    .unwrap();
  let expr = |model: &OrderModel, name: &str| {
    model
      .variants()
      .iter()
      .find(|v| v.rust() == name)
      .unwrap()
      .expression()
  };
  assert_eq!(expr(&beside, "Id"), "IssueFields::ID");
  assert_eq!(
    expr(&beside, "ProjectOwnerName"),
    "IssueFields::PROJECT.then(ProjectFields::OWNER.then(UserFields::NAME))"
  );
  assert_eq!(
    expr(&beside, "ProjectPlaceCity"),
    "IssueFields::PROJECT.then(ProjectFields::PLACE.then(PlaceFields::CITY))"
  );
  assert_eq!(
    expr(&beside, "PlaceOwnerName"),
    "IssueFields::PLACE.then(PlaceFields::OWNER.then(UserFields::NAME))"
  );

  let on_type = order_model(
    &issue,
    &Options::new().with_constants(Place::OnType),
    [&project, &place, &user],
  )
  .unwrap()
  .unwrap();
  assert_eq!(
    expr(&on_type, "ProjectOwnerName"),
    "crate::rows::Issue::PROJECT.then(crate::rows::Project::OWNER.then(crate::rows::User::NAME))"
  );
}

#[test]
fn without_prefers_exact_rust_or_wire_match_over_neutral_name() {
  let model = OrderModel::new(
    "ItemOrder",
    "ItemOrderField",
    "",
    "Item",
    vec![
      OrderVariant::new("a_b_code", "ABCode", "A_B_CODE", vec![], false, None),
      OrderVariant::new("ab_code", "AbCode", "AB_CODE", vec![], false, None),
      OrderVariant::new("title", "Title", "TITLE", vec![], false, None),
    ],
    vec![],
  );

  let drop_exact_rust = model.clone().without("ABCode");
  let rust_names: Vec<&str> = drop_exact_rust
    .variants()
    .iter()
    .map(OrderVariant::rust)
    .collect();
  assert_eq!(rust_names, vec!["AbCode", "Title"]);

  let drop_exact_wire = model.clone().without("AB_CODE");
  let wire_names: Vec<&str> = drop_exact_wire
    .variants()
    .iter()
    .map(OrderVariant::rust)
    .collect();
  assert_eq!(wire_names, vec!["ABCode", "Title"]);

  // Exact neutral name drops `Title`; a non-exact string like `_title` takes nothing.
  let drop_neutral = model.clone().without("title");
  let neutral_names: Vec<&str> = drop_neutral
    .variants()
    .iter()
    .map(OrderVariant::rust)
    .collect();
  assert_eq!(neutral_names, vec!["ABCode", "AbCode"]);

  let keep_all = model.without("_title");
  assert_eq!(keep_all.variants().len(), 3);

  // Members `id` (`Id`/`ID`) and `i_d` (`ID`/`I_D`): Rust name wins over wire name, `without`
  // removes at most one variant, and `_id` beside `id` takes nothing.
  let two_ids = Model::entity("Item", "", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked("i_d", "i64", "Int", Shape::One(Ops::Ordered)));
  let ids_model = order_model(&two_ids, &Options::new(), []).unwrap().unwrap();
  assert_eq!(ids_model.clone().without("_id").variants().len(), 2);

  let drop_rust_id = ids_model.clone().without("ID");
  let left_after_id: Vec<(&str, &str)> = drop_rust_id
    .variants()
    .iter()
    .map(|v| (v.rust(), v.wire()))
    .collect();
  assert_eq!(left_after_id, vec![("Id", "ID")]);

  let drop_id = ids_model.without("Id");
  let left_after_pascal: Vec<(&str, &str)> = drop_id
    .variants()
    .iter()
    .map(|v| (v.rust(), v.wire()))
    .collect();
  assert_eq!(left_after_pascal, vec![("ID", "I_D")]);

  // Paths match by their own explicit name or by their joined steps, never by normalizing.
  let project = project_model();
  let place = place_model();
  let with_paths = example_issue()
    .with_sort_by_path(SortBy::new(vec!["place".into(), "city".into()]).with_name("home_city"))
    .with_sort_by_path(SortBy::new(vec!["place".into(), "floor".into()]));
  let paths_model = order_model(&with_paths, &Options::new(), [&project, &place])
    .unwrap()
    .unwrap();
  assert_eq!(paths_model.clone().without("_id").variants().len(), 7);
  assert_eq!(paths_model.clone().without("_title").variants().len(), 7);
  assert_eq!(
    paths_model.clone().without("place_city").variants().len(),
    7
  );
  let after = paths_model
    .without("title")
    .without("home_city")
    .without("place_floor");
  let left: Vec<&str> = after.variants().iter().map(OrderVariant::rust).collect();
  assert_eq!(left, vec!["Id", "Votes", "ProjectId", "ProjectName"]);
}

#[test]
fn sort_by_rejects_wrong_target_sort() {
  let options = Options::new();

  // Reference pointing to a composite model instead of an entity.
  let fake_project = Model::composite("Project", "", Ops::Opaque).with_member(asked(
    "name",
    "String",
    "String",
    Shape::One(Ops::Textual),
  ));
  let issue_ref_composite = example_issue();
  let err = order_model(&issue_ref_composite, &options, [&fake_project])
    .unwrap_err()
    .to_string();
  assert!(
    err.contains("`project.name`")
      && err.contains("(at `project`)")
      && err.contains("its target is no entity"),
    "{err}"
  );

  // Composite member pointing to an entity model instead of a composite.
  let fake_place = Model::entity("Place", "", &["id"], Guarding::Unguarded)
    .with_member(asked("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked("city", "String", "String", Shape::One(Ops::Textual)));
  let project = project_model();
  let issue_comp_entity = example_issue().with_sort_path(vec!["place".into(), "city".into()]);
  let err = order_model(&issue_comp_entity, &options, [&project, &fake_place])
    .unwrap_err()
    .to_string();
  assert!(
    err.contains("`place.city`")
      && err.contains("(at `place`)")
      && err.contains("its target is no composite"),
    "{err}"
  );
}
