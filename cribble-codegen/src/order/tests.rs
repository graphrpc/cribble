use super::*;
use crate::testing::{self, holds_items, points};
use cribble_model::{
  Access, AskedAs, BackTie, CompositeShape, Guarding, Member, Model, NullPlace, Ops, Options,
  Place, ReferenceTie, Relation, Shape, SortBy, Tie, order_model,
};

fn derived(source: &str) -> TokenStream {
  testing::items(derive_order_input, source).unwrap()
}

fn told(source: &str) -> Vec<(String, String)> {
  testing::told(derive_order_input, source)
}

fn project_model() -> Model {
  Model::entity("Project", "", &["id"], Guarding::Unguarded)
    .with_member(
      Member::new("id", "String").with_asked(AskedAs::new("ID", Shape::One(Ops::Ordered))),
    )
    .with_member(
      Member::new("name", "String").with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
    )
}

fn example_issue() -> Model {
  let asked = |name: &str, rust: &str, said: &str, shape: Shape| {
    Member::new(name, rust).with_asked(AskedAs::new(said, shape))
  };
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
fn derive_and_generator_write_the_same_for_the_example_entity() {
  let issue = example_issue();
  let project = project_model();
  for (place, enum_attr, project_at) in [
    (
      Place::OnType,
      "#[cribble(of = Issue)]",
      "Issue::PROJECT.then(Project::NAME)",
    ),
    (
      Place::Beside,
      "#[cribble(of = Issue, fields = IssueFields)]",
      "IssueFields::PROJECT.then(ProjectFields::NAME)",
    ),
  ] {
    let options = Options::new().with_constants(place);
    let model = order_model(&issue, &options, [&project]).unwrap().unwrap();
    let generated = order_input(&model, &options).unwrap();
    holds_items(&generated, "::cribble");

    let from_enum = derived(&format!(
      "{enum_attr} enum IssueOrderField {{
        Id,
        Votes,
        Title,
        ProjectId,
        #[cribble(at = {project_at})]
        ProjectName,
      }}"
    ));
    let from_struct = derived(
      "#[cribble(of = Issue)] struct IssueOrder {
        field: IssueOrderField,
        direction: Presence<Direction>,
        nulls: Presence<Nulls>,
      }",
    );
    let combined = quote! {
      #from_enum
      #from_struct
    };
    assert_eq!(
      combined.to_string(),
      TokenStream::from(generated).to_string(),
      "{place:?}"
    );
  }
}

#[test]
fn errors_point_at_the_type_word_variant_or_field() {
  points! {
    "enum IssueField { Id }" => "IssueField",
      "an order names the entity it sorts: write `#[cribble(of = Issue)]`";
    "struct IssueOrder { field: IssueField }" => "IssueOrder",
      "an order names the entity it sorts: write `#[cribble(of = Issue)]`";
    "#[cribble(of = Issue)] struct IssueOrder(IssueField);" => "IssueOrder",
      "an order is a struct with named fields: `field`, and `direction` and `nulls` if the client may say them";
    "#[cribble(of = Issue)] union IssueOrder { a: u8 }" => "IssueOrder",
      "an order is an enum of variants without data, or a struct with `field`, `direction` and `nulls`";
    "#[cribble(of = Issue)] enum IssueField { Id(i64) }" => "(i64)",
      "a variant of an order holds no data: it names one member to sort by";
    "#[cribble(of = Issue)] enum IssueField { Id { a: i64 } }" => "{ a: i64 }",
      "a variant of an order holds no data: it names one member to sort by";
    "#[cribble(of = Issue)] enum IssueField { #[cribble(nulls = middle)] Id }" => "middle",
      "this is written `nulls = first` or `nulls = last`";
    "#[cribble(of = Issue)] enum IssueField { #[cribble(desc, desc)] Id }" => "desc",
      "`desc` is said twice";
    "#[cribble(of = Issue)] struct IssueOrder { field: IssueField, extra: i32 }" => "extra",
      "an order takes `field`, `direction` and `nulls`; put `#[cribble(skip)]` on any other field";
    "#[cribble(of = Issue)] struct IssueOrder { direction: Presence<Direction> }" => "IssueOrder",
      "an order needs a `field` naming what to sort by";
    "#[cribble(of = Issue)] struct IssueOrder { field: IssueField, #[cribble(bogus)] extra: i32 }" => "bogus",
      "cribble has no such word; on a field of an order stand `skip`";
    "#[cribble(of = Issue, fields = IssueFields)] struct IssueOrder { field: IssueField }" => "fields",
      "`fields` stands on an entity, a composite, a filter or an order; on an order stand `crate`, `of`";
    "#[cribble(of = Issue)] struct IssueOrder { #[cribble(skip)] field: IssueField }" => "skip",
      "`skip` is for fields other than `field`";
    "#[cribble(of = Issue)] struct IssueOrder { field: IssueField, #[cribble(skip)] direction: Presence<Direction> }" => "skip",
      "`skip` is for fields other than `direction`";
    "#[cribble(of = Issue)] struct IssueOrder { field: IssueField, #[cribble(skip)] nulls: Presence<Nulls> }" => "skip",
      "`skip` is for fields other than `nulls`";
    "#[cribble(of = Issue)] enum IssueField { ABCode, AbCode }" => "AbCode",
      "`AbCode` and `ABCode` both look for `AB_CODE`; write `#[cribble(at = ..)]` on one of them";
  }
}

#[test]
fn handles_desc_nulls_cfg_absent_fields_skip_and_custom_crate() {
  let enm = derived(
    "#[cribble(of = Issue, crate = my::cribble)]
    enum IssueField {
      #[cribble(desc)]
      No,
      #[cribble(nulls = first)]
      Title,
      #[cfg(feature = \"extra\")]
      #[cribble(at = Issue::PROJECT.then(Project::NAME), desc, nulls = last)]
      ProjectName,
    }",
  )
  .to_string();
  assert!(
    enm.contains("my :: cribble :: __private :: SortKey < Issue >"),
    "{enm}"
  );
  assert!(
    enm.contains("IssueField :: No => Issue :: NO . desc ()"),
    "{enm}"
  );
  assert!(
    enm.contains("IssueField :: Title => Issue :: TITLE . asc () . nulls_first ()"),
    "{enm}"
  );
  assert!(
    enm.contains("# [cfg (feature = \"extra\")] IssueField :: ProjectName => Issue :: PROJECT . then (Project :: NAME) . desc () . nulls_last ()"),
    "{enm}"
  );

  let only_field = derived(
    "#[cribble(of = Issue, crate = my::cribble)]
    struct SimpleOrder {
      field: IssueField,
      #[cribble(skip)]
      note: String,
    }",
  )
  .to_string();
  assert!(
    only_field.contains("sorted (my :: cribble :: __private :: input :: Presence :: Absent , my :: cribble :: __private :: input :: Presence :: Absent)"),
    "{only_field}"
  );
  assert!(!only_field.contains("note"), "{only_field}");

  let with_dir = derived(
    "#[cribble(of = Issue)]
    struct DirOnly {
      field: IssueField,
      direction: Presence<Direction>,
    }",
  )
  .to_string();
  assert!(
    with_dir.contains(
      ". sorted (__by . direction , :: cribble :: __private :: input :: Presence :: Absent)"
    ),
    "{with_dir}"
  );

  // Generator supports desc + nulls + custom cribble path
  let issue = example_issue().with_sort_by(vec![
    SortBy::new(vec!["project".into(), "name".into()])
      .with_desc(true)
      .with_nulls(NullPlace::Last),
  ]);
  let project = project_model();
  let options = Options::new()
    .with_constants(Place::OnType)
    .with_cribble("crate::kept::cribble");
  let model = order_model(&issue, &options, [&project]).unwrap().unwrap();
  let items = order_input(&model, &options).unwrap();
  holds_items(&items, "crate::kept::cribble");
  let text = TokenStream::from(items).to_string();
  assert!(
    text.contains(
      "IssueOrderField :: ProjectName => Issue :: PROJECT . then (Project :: NAME) . desc () . nulls_last ()"
    ),
    "{text}"
  );

  // Crate path containing `__by` and `at` path containing `__by` pick a fresh parameter name.
  let clash_enum = derived(
    "#[cribble(of = Issue, crate = __by::cribble)]
    enum IssueField {
      #[cribble(at = __by::ID)]
      Id,
    }",
  )
  .to_string();
  assert!(
    clash_enum.contains(
      "fn from (__by0 : IssueField) -> Self { let _ = :: core :: marker :: PhantomData :: << Issue as __by :: cribble :: __private :: Entity > :: Key > ; match __by0 {"
    ),
    "{clash_enum}"
  );
  let clash_struct = derived(
    "#[cribble(of = Issue, crate = __by::cribble)]
    struct IssueOrder {
      field: IssueField,
    }",
  )
  .to_string();
  assert!(
    clash_struct.contains("fn from (__by0 : IssueOrder) -> Self"),
    "{clash_struct}"
  );

  // Identical variant name under distinct `cfg` stays allowed, and `at` resolves distinct names
  // sharing a constant.
  let cfg_dup = derived(
    "#[cribble(of = Issue)]
    enum CfgDupField {
      #[cfg(feature = \"a\")]
      Code,
      #[cfg(not(feature = \"a\"))]
      Code,
      ABCode,
      #[cribble(at = Issue::OTHER_CODE)]
      AbCode,
    }",
  )
  .to_string();
  assert!(
    cfg_dup.contains("# [cfg (feature = \"a\")] CfgDupField :: Code => Issue :: CODE . asc ()"),
    "{cfg_dup}"
  );
  assert!(
    cfg_dup
      .contains("# [cfg (not (feature = \"a\"))] CfgDupField :: Code => Issue :: CODE . asc ()"),
    "{cfg_dup}"
  );
  assert!(
    cfg_dup.contains("CfgDupField :: AbCode => Issue :: OTHER_CODE . asc ()"),
    "{cfg_dup}"
  );

  // `raw_ident` rejects blanks and `_` and writes `r#gen`
  assert_eq!(
    raw_ident("IssueOrder", "the name of a variant", "gen")
      .unwrap()
      .to_string(),
    "r#gen"
  );
  assert!(raw_ident("IssueOrder", "the name of a variant", "Id ").is_err());
  assert!(raw_ident("IssueOrder", "the name of a variant", "_").is_err());

  // Both enum and struct forms check `Entity` inside `from` without helper items or `dead_code`.
  assert!(
    enm.contains(
      "let _ = :: core :: marker :: PhantomData :: << Issue as my :: cribble :: __private :: Entity > :: Key > ;"
    ),
    "{enm}"
  );
  assert!(
    only_field.contains(
      "let _ = :: core :: marker :: PhantomData :: << Issue as my :: cribble :: __private :: Entity > :: Key > ;"
    ),
    "{only_field}"
  );
  assert!(
    !enm.contains("__entity") && !enm.contains("dead_code"),
    "{enm}"
  );
  assert!(
    !only_field.contains("__entity") && !only_field.contains("dead_code"),
    "{only_field}"
  );
}
