use super::*;
use crate::testing::{self, holds_items, points};
use cribble_model::{
  Access, AllocatorParam, AskedAs, BackTie, CompositeShape, Guarding, Member, Model, Ops, Options,
  Place, ReferenceTie, Relation, Shape, Tie, filter_model,
};

fn derived(source: &str) -> TokenStream {
  testing::items(derive_filter_input, source).unwrap()
}

fn told(source: &str) -> Vec<(String, String)> {
  testing::told(derive_filter_input, source)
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
  let fields = "
    and: Presence<Vec<IssueFilter>>,
    or: Presence<Vec<IssueFilter>>,
    not: Presence<Box<IssueFilter>>,
    id: Presence<Ordered<String>>,
    votes: Presence<Ordered<i32>>,
    title: Presence<TextualOrNull<String>>,
    state: Presence<Equal<State>>,
    place: Presence<PlaceFilter>,
    tags: Presence<Items<String, Textual<String>>>,
    project_id: Presence<Ordered<String>>,
    project: Presence<To<ProjectFilter>>,
    comments: Presence<Each<CommentFilter>>,
  ";

  for (place, attr) in [
    (Place::OnType, "#[cribble(of = Issue)]"),
    (
      Place::Beside,
      "#[cribble(of = Issue, fields = IssueFields)]",
    ),
  ] {
    let options = Options::new().with_constants(place);
    let model = filter_model(&issue, &options).unwrap().unwrap();
    let generated = filter_input(&model, &options).unwrap();
    holds_items(&generated, "::cribble");
    let from_derive = derived(&format!("{attr} struct IssueFilter {{ {fields} }}"));
    assert_eq!(
      from_derive.to_string(),
      TokenStream::from(generated).to_string(),
      "{place:?}"
    );
  }
}

#[test]
fn derive_and_generator_write_the_same_for_a_composite() {
  let asked = |name: &str, rust: &str, said: &str, shape: Shape| {
    Member::new(name, rust).with_asked(AskedAs::new(said, shape))
  };
  let stay = Model::composite("Stay", "", Ops::Ordered)
    .with_member(asked("start", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_member(asked("end", "i64", "Int", Shape::One(Ops::Ordered)))
    .with_range("start", "end");
  let fields = "
    and: Presence<Vec<StayFilter>>,
    or: Presence<Vec<StayFilter>>,
    not: Presence<Box<StayFilter>>,
    is_null: Presence<bool>,
    differs_from: Presence<Stay>,
    eq: Presence<Stay>,
    ne: Presence<Stay>,
    is_in: Presence<Vec<Stay>>,
    not_in: Presence<Vec<Stay>>,
    overlaps: Presence<Span<i64>>,
    encloses: Presence<Span<i64>>,
    enclosed_by: Presence<Span<i64>>,
    start: Presence<Ordered<i64>>,
    end: Presence<Ordered<i64>>,
  ";
  for (place, attr) in [
    (Place::OnType, "#[cribble(of = Stay)]"),
    (Place::Beside, "#[cribble(of = Stay, fields = StayFields)]"),
  ] {
    let options = Options::new().with_constants(place);
    let model = filter_model(&stay, &options).unwrap().unwrap();
    let generated = filter_input(&model, &options).unwrap();
    holds_items(&generated, "::cribble");
    let from_derive = derived(&format!("{attr} struct StayFilter {{ {fields} }}"));
    assert_eq!(
      from_derive.to_string(),
      TokenStream::from(generated).to_string(),
      "{place:?}"
    );
  }
}

#[test]
fn errors_point_at_the_struct_word_or_field() {
  points! {
    "struct IssueFilter { id: Presence<Ordered<i64>> }" => "IssueFilter",
      "a filter names the entity or composite it is about: write `#[cribble(of = Issue)]`";
    "#[cribble(of = Issue)] struct IssueFilter(Presence<Ordered<i64>>);" => "IssueFilter",
      "a filter is a struct with named fields, one for each member that a client may ask";
    "#[cribble(of = Issue)] enum IssueFilter { A }" => "IssueFilter",
      "a filter is a struct with named fields, not an enum";
    "#[cribble(of = Issue)] union IssueFilter { a: u8 }" => "IssueFilter",
      "a filter is a struct with named fields, not a union";
    "#[cribble(of = Issue, fields)] struct IssueFilter {}" => "fields",
      "this is written `fields = IssueFields`";
    "#[cribble(of = 1)] struct IssueFilter {}" => "1",
      "this is written `of = Issue`";
    "#[cribble(of = Issue)] struct IssueFilter { #[cribble(at = Issue::ID, skip)] id: u8 }" => "skip",
      "at most one of `at`, `with` and `skip` stands on a field: `skip` stands beside `at`";
    "#[cribble(of = Issue)] struct IssueFilter { #[cribble(with = read_it, at = Issue::ID)] id: u8 }" => "at",
      "at most one of `at`, `with` and `skip` stands on a field: `at` stands beside `with`";
    "#[cribble(of = Issue)] struct IssueFilter { #[cribble(skip, with = read_it)] id: u8 }" => "with",
      "at most one of `at`, `with` and `skip` stands on a field: `with` stands beside `skip`";
    "#[cribble(of = Issue)] struct IssueFilter { #[cribble(bogus)] id: u8 }" => "bogus",
      "cribble has no such word; on a field of a filter stand `at`, `skip`, `with`";
    "#[cribble(of = Issue, closed)] struct IssueFilter {}" => "closed",
      "`closed` stands on an entity or a composite; on a filter stand `allocator`, `crate`, `fields`, `of`";
  }
}

#[test]
fn does_not_write_is_absent_and_handles_empty_cfg_with_and_generics() {
  let empty = derived("#[cribble(of = Issue)] struct EmptyFilter {}").to_string();
  assert!(!empty.contains("is_absent"), "{empty}");
  assert!(empty.contains("type Of = Issue ;"), "{empty}");

  let unit = derived("#[cribble(of = Issue)] struct UnitFilter;").to_string();
  assert!(!unit.contains("is_absent"), "{unit}");

  let rich = derived(
    "#[cribble(of = Issue, crate = my::cribble, allocator = A)]
    struct IssueFilter<'a, T, A: Allocator = Global, __A = ()> {
      #[cfg(feature = \"extra\")]
      #[cribble(at = Issue::PROJECT.then(Project::NAME))]
      project_name: Presence<Textual<&'a str>>,
      #[cribble(with = crate::filters::overdue)]
      overdue: Presence<bool>,
      #[cribble(skip)]
      local: T,
      r#type: Presence<Equal<String>>,
      #[cribble(skip)]
      _marker: PhantomData<(A, __A)>,
    }",
  )
  .to_string();
  assert!(!rich.contains("is_absent"), "{rich}");
  assert!(!rich.contains("local"), "{rich}");
  assert!(
    rich.contains("my :: cribble :: __private :: FilterInput"),
    "{rich}"
  );
  assert!(
    rich.contains("my :: cribble :: __private :: read :: Reader"),
    "{rich}"
  );
  assert!(
    rich.contains("fn read < __A0 : :: core :: alloc :: Allocator + :: core :: clone :: Clone >"),
    "{rich}"
  );
  assert!(rich.contains("# [cfg (feature = \"extra\")] __r . member (Issue :: PROJECT . then (Project :: NAME) , & self . project_name) ;"), "{rich}");
  assert!(
    rich.contains("let () = crate :: filters :: overdue (& self . overdue , __r) ;"),
    "{rich}"
  );
  assert!(
    rich.contains("__r . member (Issue :: TYPE , & self . r#type) ;"),
    "{rich}"
  );
}

#[test]
fn generator_handles_raw_keyword_allocator_and_custom_cribble_path() {
  let issue = Model::entity("Issue", "crate::rows", &["id"], Guarding::Unguarded)
    .with_member(Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))))
    .with_member(
      Member::new("type", "String")
        .with_access(Access::Field("r#type".into()))
        .with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
    );
  let options = Options::new().with_cribble("crate::kept::cribble");
  let model = filter_model(&issue, &options)
    .unwrap()
    .unwrap()
    .with_module("")
    .with_allocator(AllocatorParam::new("A", "::std::alloc::Global"));
  let items = filter_input(&model, &options).unwrap();
  holds_items(&items, "crate::kept::cribble");
  let text = TokenStream::from(items).to_string();
  assert!(text.contains("for IssueFilter < A >"), "{text}");
  assert!(
    text.contains("type Of = crate :: rows :: Issue ;"),
    "{text}"
  );
  assert!(
    text.contains("__r . member (IssueFields :: TYPE , & self . r#type) ;"),
    "{text}"
  );
  assert!(!text.contains("is_absent"), "{text}");

  let bad = model.with_module("not valid");
  let err = filter_input(&bad, &options).unwrap_err().to_string();
  assert!(err.contains("is not the path of a type in Rust"), "{err}");
}

#[test]
fn avoids_raw_idents_reader_name_and_crate_path_and_checks_field_idents() {
  // Callback named `__r` and crate path containing `__A`
  let clash = derived(
    "#[cribble(of = Issue, crate = __A::cribble)]
    struct IssueFilter {
      #[cribble(with = __r)]
      overdue: Presence<bool>,
    }",
  )
  .to_string();
  assert!(
    clash.contains("fn read < __A0 : :: core :: alloc :: Allocator + :: core :: clone :: Clone > (& self , __r0 : & mut __A :: cribble :: __private :: read :: Reader < '_ , Self :: Of , __A0 > ,)"),
    "{clash}"
  );
  assert!(
    clash.contains("let () = __r (& self . overdue , __r0) ;"),
    "{clash}"
  );

  // `field_ident` table: exact identifiers, raw keywords (including `gen`), blanks, `_`, invalid
  let cases: [(&str, Option<&str>); 9] = [
    ("id", Some("id")),
    ("id ", None),
    ("_", None),
    ("type", Some("r#type")),
    ("type ", None),
    ("gen", Some("r#gen")),
    ("self", None),
    ("1a", None),
    ("", None),
  ];
  for (text, want) in cases {
    let got = field_ident("IssueFilter", text);
    match want {
      Some(expected) => assert_eq!(got.unwrap().to_string(), expected, "{text:?}"),
      None => assert!(got.is_err(), "{text:?} -> {got:?}"),
    }
  }
}
