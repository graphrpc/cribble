use super::*;
use crate::{
  Access, AskedAs, BackTie, CompositeShape, Guarding, Member, MethodsAccess, Ops, ReferenceTie,
  Relation, Shape, Tie, fixture::issue,
};
use std::string::ToString;

fn asked_member(name: &str, rust: &str, said: &str, shape: Shape) -> Member {
  Member::new(name, rust).with_asked(AskedAs::new(said, shape))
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
    .with_member(asked_member("id", "String", "ID", Shape::One(Ops::Ordered)))
    .with_member(asked_member(
      "votes",
      "i32",
      "Int",
      Shape::One(Ops::Ordered),
    ))
    .with_member(
      Member::new("title", "Option<String>")
        .with_asked(AskedAs::or_null("String", Shape::One(Ops::Textual))),
    )
    .with_member(asked_member(
      "state",
      "State",
      "State",
      Shape::One(Ops::Equal),
    ))
    .with_member(
      Member::new("place", "Option<Place>").with_asked(AskedAs::or_null(
        "Place",
        Shape::Composite(CompositeShape::new("Place").with_asked(true)),
      )),
    )
    .with_member(asked_member(
      "tags",
      "Vec<String>",
      "String",
      Shape::many(Shape::One(Ops::Textual)),
    ))
    .with_member(
      asked_member("projectId", "String", "ID", Shape::One(Ops::Ordered))
        .with_access(Access::Field("project_id".into())),
    )
    .with_relation(project)
    .with_relation(comments)
}

#[test]
fn the_example_entity_gives_every_field_in_order() {
  let issue = example_issue();
  for (place, holder) in [(Place::OnType, "Issue"), (Place::Beside, "IssueFields")] {
    let options = Options::new().with_constants(place);
    let model = filter_model(&issue, &options).unwrap().unwrap();
    assert_eq!(model.name(), "IssueFilter");
    assert_eq!(model.path(), "IssueFilter");
    assert_eq!(model.of(), "Issue");
    assert!(model.skipped().is_empty());
    let rows: Vec<_> = model
      .fields()
      .iter()
      .map(|f| {
        (
          f.rust(),
          f.wire(),
          f.input().to_string(),
          f.constant().map(str::to_owned),
        )
      })
      .collect();
    let at = |c: &str| Some(format!("{holder}::{c}"));
    assert_eq!(
      rows,
      vec![
        ("and", "and", "[IssueFilter]".into(), None),
        ("or", "or", "[IssueFilter]".into(), None),
        ("not", "not", "IssueFilter".into(), None),
        ("id", "id", "Ordered<ID>".into(), at("ID")),
        ("votes", "votes", "Ordered<Int>".into(), at("VOTES")),
        (
          "title",
          "title",
          "TextualOrNull<String>".into(),
          at("TITLE")
        ),
        ("state", "state", "Equal<State>".into(), at("STATE")),
        ("place", "place", "PlaceFilter".into(), at("PLACE")),
        (
          "tags",
          "tags",
          "Items<String, Textual<String>>".into(),
          at("TAGS")
        ),
        (
          "project_id",
          "projectId",
          "Ordered<ID>".into(),
          at("PROJECT_ID")
        ),
        (
          "project",
          "project",
          "To<ProjectFilter>".into(),
          at("PROJECT")
        ),
        (
          "comments",
          "comments",
          "Each<CommentFilter>".into(),
          at("COMMENTS")
        ),
      ]
    );
    assert!(model.fields()[0].kind().is_group());
    assert!(model.fields()[3].kind().is_member());
    assert!(model.fields()[10].kind().is_relation());
    assert_eq!(
      model.fields()[3].kind().clone().unwrap_member(),
      format!("{holder}::ID")
    );
    assert_eq!(
      model.fields()[10].kind().clone().unwrap_relation(),
      format!("{holder}::PROJECT")
    );
    assert!(
      model.fields()[0]
        .kind()
        .clone()
        .try_unwrap_member()
        .is_err()
    );
  }
}

#[test]
fn a_composite_gets_the_operators_that_its_sort_and_range_have() {
  let options = Options::new();

  let opaque = Model::composite("Place", "crate::rows", Ops::Opaque)
    .with_member(asked_member(
      "city",
      "String",
      "String",
      Shape::One(Ops::Textual),
    ))
    .with_member(asked_member("eq", "i64", "Int", Shape::One(Ops::Equal)))
    .with_member(asked_member(
      "overlaps",
      "bool",
      "Boolean",
      Shape::One(Ops::Equal),
    ));
  let model = filter_model(&opaque, &options).unwrap().unwrap();
  assert_eq!(model.path(), "crate::rows::PlaceFilter");
  assert_eq!(model.of(), "crate::rows::Place");
  let names: Vec<_> = model
    .fields()
    .iter()
    .map(|f| (f.rust(), f.wire()))
    .collect();
  assert_eq!(
    names,
    vec![
      ("and", "and"),
      ("or", "or"),
      ("not", "not"),
      ("is_null", "isNull"),
      ("city", "city"),
      ("eq", "eq"),
      ("overlaps", "overlaps"),
    ]
  );
  assert!(model.fields()[3].kind().is_operator());
  assert_eq!(model.fields()[3].input(), &Pick::Flag);

  let equal = Model::composite("Money", "", Ops::Equal)
    .with_member(asked_member(
      "amount",
      "i64",
      "Int",
      Shape::One(Ops::Ordered),
    ))
    .with_member(asked_member(
      "currency",
      "String",
      "String",
      Shape::One(Ops::Equal),
    ));
  let model = filter_model(&equal, &options).unwrap().unwrap();
  let rows: Vec<_> = model
    .fields()
    .iter()
    .map(|f| (f.rust(), f.wire(), f.input().to_string()))
    .collect();
  assert_eq!(
    rows,
    vec![
      ("and", "and", "[MoneyFilter]".into()),
      ("or", "or", "[MoneyFilter]".into()),
      ("not", "not", "MoneyFilter".into()),
      ("is_null", "isNull", "bool".into()),
      ("differs_from", "differsFrom", "MoneyOperand".into()),
      ("eq", "eq", "MoneyOperand".into()),
      ("ne", "ne", "MoneyOperand".into()),
      ("is_in", "in", "[MoneyOperand]".into()),
      ("not_in", "notIn", "[MoneyOperand]".into()),
      ("amount", "amount", "Ordered<Int>".into()),
      ("currency", "currency", "Equal<String>".into()),
    ]
  );

  let ranged = Model::composite("Stay", "", Ops::Ordered)
    .with_member(asked_member(
      "start",
      "i64",
      "Int",
      Shape::One(Ops::Ordered),
    ))
    .with_member(asked_member("end", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_range("start", "end");
  let model = filter_model(&ranged, &options).unwrap().unwrap();
  let ops: Vec<_> = model
    .fields()
    .iter()
    .filter(|f| f.kind().is_operator())
    .map(|f| (f.rust(), f.wire(), f.input().to_string()))
    .collect();
  assert_eq!(
    ops,
    vec![
      ("is_null", "isNull", "bool".into()),
      ("differs_from", "differsFrom", "StayOperand".into()),
      ("eq", "eq", "StayOperand".into()),
      ("ne", "ne", "StayOperand".into()),
      ("is_in", "in", "[StayOperand]".into()),
      ("not_in", "notIn", "[StayOperand]".into()),
      ("overlaps", "overlaps", "Span<Int>".into()),
      ("encloses", "encloses", "Span<Int>".into()),
      ("enclosed_by", "enclosedBy", "Span<Int>".into()),
    ]
  );

  let opaque_ranged = Model::composite("Window", "", Ops::Opaque)
    .with_member(asked_member(
      "start",
      "i64",
      "Int",
      Shape::One(Ops::Ordered),
    ))
    .with_member(asked_member("end", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_range("start", "end");
  let model = filter_model(&opaque_ranged, &options).unwrap().unwrap();
  let ops: Vec<_> = model
    .fields()
    .iter()
    .filter(|f| f.kind().is_operator())
    .map(|f| (f.rust(), f.wire(), f.input().to_string()))
    .collect();
  assert_eq!(
    ops,
    vec![
      ("is_null", "isNull", "bool".into()),
      ("overlaps", "overlaps", "Span<Int>".into()),
      ("encloses", "encloses", "Span<Int>".into()),
      ("enclosed_by", "enclosedBy", "Span<Int>".into()),
    ]
  );
}

#[test]
fn a_field_is_called_by_the_neutral_name_and_keeps_the_members_constant() {
  let issue = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(
      asked_member("title", "String", "String", Shape::One(Ops::Textual))
        .with_access(Access::Field("subject".into())),
    )
    .with_member(
      asked_member("displayName", "String", "String", Shape::One(Ops::Textual))
        .with_access(Access::Methods(MethodsAccess::new("label"))),
    );
  let model = filter_model(&issue, &Options::new().with_constants(Place::OnType))
    .unwrap()
    .unwrap();
  let members: Vec<_> = model
    .fields()
    .iter()
    .filter(|f| f.kind().is_member())
    .map(|f| (f.rust(), f.wire(), f.constant().unwrap()))
    .collect();
  assert_eq!(
    members,
    vec![
      ("id", "id", "Issue::ID"),
      ("title", "title", "Issue::SUBJECT"),
      ("display_name", "displayName", "Issue::LABEL"),
    ]
  );
}

#[test]
fn skipped_members_stand_in_the_model_and_filters_can_be_left_out() {
  let issue = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
    // skipped by `NoOperator`, so its name `and` causes no clash
    .with_member(asked_member(
      "and",
      "Blob",
      "Bytes",
      Shape::One(Ops::Opaque),
    ))
    .with_member(Member::new("unsaid", "String"))
    .with_member(asked_member(
      "spot",
      "Spot",
      "Spot",
      Shape::Composite(CompositeShape::new("Spot")),
    ))
    .with_member(asked_member("meta", "Map", "Map", Shape::Map))
    .with_member(asked_member(
      "grid",
      "Vec<Vec<i64>>",
      "Int",
      Shape::many(Shape::many(Shape::One(Ops::Ordered))),
    ));
  let model = filter_model(&issue, &Options::new()).unwrap().unwrap();
  let skipped: Vec<_> = model
    .skipped()
    .iter()
    .map(|s| (s.member(), s.why()))
    .collect();
  assert_eq!(
    skipped,
    vec![
      ("and", Skip::NoOperator),
      ("unsaid", Skip::Unsaid),
      ("spot", Skip::NoFilter),
      ("meta", Skip::Map),
      ("grid", Skip::ListOfLists),
    ]
  );
  assert_eq!(model.fields().len(), 4);

  let without = Options::new().with_left_out(Role::Filter);
  assert_eq!(filter_model(&issue, &without), Ok(None));

  let renamed = Options::new().with_rename("Issue", Role::Filter, "FindIssues");
  let model = filter_model(&issue, &renamed)
    .unwrap()
    .unwrap()
    .with_module("crate::filters")
    .with_allocator(AllocatorParam::new("A", "::std::alloc::Global"));
  assert_eq!(model.name(), "FindIssues");
  assert_eq!(model.path(), "crate::filters::FindIssues");
  assert_eq!(model.allocator().unwrap().name(), "A");
}

#[test]
fn two_fields_of_one_name_are_an_error_that_names_both_and_says_how_to_mend() {
  let options = Options::new();

  // fixture::issue() has a member named `not`
  let err = filter_model(&issue(), &options).unwrap_err();
  assert!(err.is_same_field(), "{err}");
  let msg = err.to_string();
  assert!(
    msg.contains("group `not`") && msg.contains("member `not`") && msg.contains("name = \"..\""),
    "{msg}"
  );

  // member colliding with group in Rust or wire, and mending with another neutral name
  for group in ["and", "or", "not", "And"] {
    let bad = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
      .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
      .with_member(asked_member(group, "i64", "Int", Shape::One(Ops::Equal)));
    let err = filter_model(&bad, &options).unwrap_err();
    assert!(err.is_same_field(), "{group}: {err}");
    let msg = err.to_string();
    assert!(
      msg.contains(&format!("member `{group}`"))
        && msg.contains(&format!("group `{}`", snake(group)))
        && msg.contains("name = \"..\""),
      "{msg}"
    );
    let mended = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
      .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
      .with_member(
        asked_member("other", "i64", "Int", Shape::One(Ops::Equal))
          .with_access(Access::Field(group.into())),
      );
    assert!(filter_model(&mended, &options).unwrap().is_some());
  }

  // relation colliding with group
  let bad_rel = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_relation(
      Relation::new(
        "or",
        "Project",
        "Project",
        Tie::Reference(ReferenceTie::new(vec!["id".into()])),
      )
      .with_asked(true),
    );
  let err = filter_model(&bad_rel, &options).unwrap_err().to_string();
  assert!(
    err.contains("group `or`")
      && err.contains("relation `or`")
      && err.contains("give the relation another name"),
    "{err}"
  );

  // composite operators: both Rust name (`is_in`, `is_null`, `enclosed_by`) and wire name (`in`,
  // `isNull`, `enclosedBy`)
  for op in [
    "is_null",
    "isNull",
    "differs_from",
    "differsFrom",
    "eq",
    "ne",
    "is_in",
    "in",
    "not_in",
    "notIn",
    "overlaps",
    "encloses",
    "enclosed_by",
    "enclosedBy",
  ] {
    let bad = Model::composite("Stay", "", Ops::Ordered)
      .with_member(asked_member(
        "start",
        "i64",
        "Int",
        Shape::One(Ops::Ordered),
      ))
      .with_member(asked_member("end", "i64", "Int", Shape::One(Ops::Ordered)))
      .with_member(asked_member(op, "i64", "Int", Shape::One(Ops::Equal)))
      .with_range("start", "end");
    let err = filter_model(&bad, &options).unwrap_err();
    assert!(err.is_same_field(), "{op}: {err}");
    let msg = err.to_string();
    assert!(
      msg.contains("operator `")
        && msg.contains(&format!("member `{op}`"))
        && msg.contains("name = \"..\""),
      "{op}: {msg}"
    );
  }

  // two members whose neutral names differ on the wire but collide in Rust snake_case
  let snake_clash = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(
      asked_member("foo_bar", "i64", "Int", Shape::One(Ops::Equal))
        .with_access(Access::Field("a".into())),
    )
    .with_member(
      asked_member("fooBar", "i64", "Int", Shape::One(Ops::Equal))
        .with_access(Access::Field("b".into())),
    );
  let err = filter_model(&snake_clash, &options)
    .unwrap_err()
    .to_string();
  assert!(
    err.contains("member `foo_bar`")
      && err.contains("member `fooBar`")
      && err.contains("`foo_bar`")
      && err.contains("name = \"..\""),
    "{err}"
  );

  // an entity member with a composite operator name does NOT collide
  let on_entity = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked_member("eq", "i64", "Int", Shape::One(Ops::Equal)))
    .with_member(asked_member(
      "is_null",
      "bool",
      "Boolean",
      Shape::One(Ops::Equal),
    ))
    .with_member(asked_member(
      "overlaps",
      "bool",
      "Boolean",
      Shape::One(Ops::Equal),
    ));
  assert!(filter_model(&on_entity, &options).unwrap().is_some());

  // a relation whose target has no filter fails with NoFilter
  let no_target_filter = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_member(asked_member("id", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_relation(Relation::new(
      "project",
      "Project",
      "Project",
      Tie::Reference(ReferenceTie::new(vec!["id".into()])),
    ));
  assert!(
    filter_model(&no_target_filter, &options)
      .unwrap_err()
      .is_no_filter()
  );
}
