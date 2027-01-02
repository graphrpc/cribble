use super::*;
use crate::{Options, fixture::issue, names};
use std::string::ToString;

#[test]
fn a_wrong_model_is_told_by_name() {
  assert_eq!(issue().check(), Ok(()));
  let wrong = |f: &dyn Fn(&mut Model)| {
    let mut m = issue();
    f(&mut m);
    m.check().unwrap_err().to_string()
  };
  assert_eq!(
    wrong(&|m| m.guarding = Guarding::Anywhere),
    "`Issue`: an entity says `guarded` or `unguarded`, a composite says neither"
  );
  assert_eq!(
    wrong(&|m| m.key.push("title".into())),
    "`Issue`: its sort counts 1 parts of a key, and its key has 2"
  );
  assert_eq!(
    wrong(&|m| m.unique[0][0] = "nobody".into()),
    "`Issue` has no member `nobody`"
  );
  assert_eq!(
    wrong(&|m| m.relations[1].name = "title".into()),
    "`Issue.title` is there twice"
  );
  assert_eq!(
    wrong(&|m| m.members[0].name = "title".into()),
    "`Issue.title` is there twice"
  );
  assert_eq!(
    wrong(&|m| m.key[0] = "nobody".into()),
    "`Issue` has no member `nobody`"
  );
  assert_eq!(
    wrong(&|m| m.relations[0].tie = Tie::Reference(ReferenceTie::new(vec!["nobody".into()]))),
    "`Issue` has no member `nobody`"
  );
  assert_eq!(
    wrong(&|m| m.members[1].derived = vec!["nobody".into()]),
    "`Issue` has no member `nobody`"
  );
  assert_eq!(
    wrong(&|m| m.unique[0][0] = "title".into()),
    "`Issue`: `unique` names `title` twice"
  );
  assert_eq!(
    wrong(&|m| m.unique.push(vec![])),
    "`Issue`: a `unique` names at least one member"
  );
  assert_eq!(
    wrong(&|m| m.range = Some(("id".into(), "not".into()))),
    "`Issue`: only a composite has `range`, and this is an entity"
  );
  assert_eq!(
    wrong(&|m| m.relations[0].tie = Tie::Reference(ReferenceTie::new(vec![]))),
    "`Issue.project`: this relation has 1 to 8 pairs, and here are 0"
  );
  assert_eq!(
    wrong(&|m| m.relations[1].tie = Tie::Join(JoinTie::new(vec![Pair::new("id", "Issue::ID"); 10]))),
    "`Issue.beside`: this relation has 1 to 9 pairs, and here are 10"
  );
  assert_eq!(
    wrong(&|m| m.skipped = vec!["title".into()]),
    "`Issue`: the field `title` is skipped, and is a member too"
  );
  assert_eq!(
    wrong(&|m| m.members[1].access = Access::Field("ID".into())),
    "`Issue`: two of its members and relations would have the constant `ID`"
  );
  assert_eq!(
    wrong(&|m| m.members[1].access = Access::Methods(MethodsAccess::new("beside"))),
    "`Issue`: two of its members and relations would have the constant `BESIDE`"
  );
  assert_eq!(
    wrong(&|m| m.members[1].name = "a\u{0}b".into()),
    "`Issue`: \"a\\0b\" is no name: a name is not empty and has no control character"
  );
  assert_eq!(
    wrong(&|m| m.was = vec![String::new()]),
    "`Issue`: \"\" is no name: a name is not empty and has no control character"
  );
  assert_eq!(
    wrong(&|m| {
      m.members[1].derived = vec!["not".into()];
      m.members[2].derived = vec!["id".into()]
    }),
    "`Issue.title` is derived from `not`, which is derived itself: name what that one follows from"
  );
  assert_eq!(
    wrong(&|m| {
      let tie = ReferenceTie::new(vec!["id".into(), "id".into()]);
      m.relations[0].tie = Tie::Reference(tie)
    }),
    "`Issue`: `ref` names `id` twice"
  );
  assert!(
    wrong(&|m| m.members[1].derived = vec!["title".into()])
      .starts_with("`Issue.title` is derived from `title`")
  );
  let path = |p: &[&str]| {
    wrong(&|m| m.sort_by = vec![SortBy::new(p.iter().map(|s| (*s).to_owned()).collect())])
  };
  let why = "such a path has 2 to 8 steps, and starts at a composite or at a relation to one";
  assert_eq!(
    path(&["project"]),
    format!("`Issue`: no client can sort by `project`: {why}")
  );
  assert_eq!(
    path(&["beside", "title"]),
    format!("`Issue`: no client can sort by `beside.title`: {why}")
  );
  assert_eq!(
    path(&["project", "a", "b", "c", "d", "e", "f", "g", "h"]),
    format!("`Issue`: no client can sort by `project.a.b.c.d.e.f.g.h`: {why}")
  );
  let mut nine = Model::entity(
    "Issue",
    "rows",
    &["a", "b", "c", "d", "e", "f", "g", "h", "i"],
    Guarding::Unguarded,
  );
  assert_eq!(
    nine.check().unwrap_err().to_string(),
    "`Issue`: a key has 1 to 8 parts, and this one has 9"
  );
  nine = Model::entity("Issue", "rows", &[], Guarding::Unguarded);
  assert_eq!(
    nine.check().unwrap_err().to_string(),
    "`Issue`: a key has 1 to 8 parts, and this one has 0"
  );
  let mut twice = Model::entity("Issue", "rows", &["id", "id"], Guarding::Unguarded);
  twice.members = issue().members;
  assert_eq!(
    twice.check().unwrap_err().to_string(),
    "`Issue`: `key` names `id` twice"
  );
}

#[test]
fn a_name_that_belongs_to_another_definition_is_a_name_too() {
  let wrong = |f: &dyn Fn(&mut Model)| {
    let mut m = issue();
    f(&mut m);
    m.check().unwrap_err().to_string()
  };
  let money = |name: &str| Shape::Composite(CompositeShape::new(name).with_asked(true));
  let empty = "`Issue`: \"\" is no name: a name is not empty and has no control character";
  assert_eq!(wrong(&|m| m.relations[0].to = String::new()), empty);
  assert_eq!(
    wrong(&|m| m.members[1].asked = Some(AskedAs::new("", Shape::One(Ops::Equal)))),
    empty
  );
  assert_eq!(
    wrong(&|m| m.members[1].asked = Some(AskedAs::new("Money", money("")))),
    empty
  );
  assert_eq!(
    wrong(&|m| {
      let shape = Shape::many(Shape::many_or_null(money("")));
      m.members[1].asked = Some(AskedAs::new("Money", shape))
    }),
    empty
  );
  assert_eq!(wrong(&|m| m.sort_by[0].steps[1] = String::new()), empty);
  assert_eq!(wrong(&|m| m.sort_by[0].name = Some(String::new())), empty);
  assert_eq!(
    wrong(&|m| m.relations[0].to = "a\u{0}b".into()),
    "`Issue`: \"a\\0b\" is no name: a name is not empty and has no control character"
  );
}

#[test]
fn a_part_of_the_key_is_never_null() {
  let null = Err("`Issue.id` is a part of the key, and may be null".to_owned());
  let check = |m: &Model| m.check().map_err(|e| e.to_string());
  let mut m = issue();
  m.members[0].asked = Some(AskedAs::or_null("Int", Shape::One(Ops::Ordered)));
  assert_eq!(check(&m), null);
  m = issue();
  m.members[0].words = Some(Words::Nullable(Box::new(Words::As("Id".into()))));
  assert_eq!(check(&m), null);
  m.members[0].words = Some(Words::As("Id".into()));
  assert_eq!(check(&m), Ok(()));
}

#[test]
fn a_collection_holds_no_collection_and_a_null_no_null() {
  let of = |words: Words| {
    let mut m = issue();
    m.members[1].words = Some(words);
    m.check().map_err(|why| why.to_string())
  };
  let list = |words| Words::List(Box::new(words));
  let set = |words| Words::Set(Box::new(words));
  let null = |words| Words::Nullable(Box::new(words));
  for right in [
    list(null(Words::Bytes)),
    null(set(Words::Bytes)),
    null(list(null(Words::Bytes))),
  ] {
    assert_eq!(of(right), Ok(()));
  }
  let told =
    "`Issue.title`: there are no operators on a collection of collections, or on a null in a null";
  for wrong in [
    list(set(Words::Bytes)),
    set(null(list(Words::Bytes))),
    null(null(Words::Bytes)),
    list(null(null(Words::Bytes))),
  ] {
    assert_eq!(of(wrong), Err(told.into()));
  }
}

#[test]
fn a_field_is_read_by_one_member() {
  let mut m = issue();
  m.members[2].access = Access::Field("title".into());
  assert_eq!(
    m.check().unwrap_err().to_string(),
    "`Issue`: two members are read by the field `title`"
  );
  // a method and a field may be named alike, but not the constants
  let methods = Access::Methods(MethodsAccess::new("title"));
  m.members[2].access = methods.clone();
  assert_eq!(
    m.check().unwrap_err().to_string(),
    "`Issue`: two of its members and relations would have the constant `TITLE`"
  );
  m.members[1].access = Access::Field("named".into());
  assert_eq!(m.check(), Ok(()));
}

#[test]
fn a_constant_is_named_after_what_is_read() {
  let of = |access| Member::new("kind", "i64").with_access(access).constant();
  assert_eq!(of(Access::Field("kind_of".into())), "KIND_OF");
  assert_eq!(of(Access::Field("kindOf".into())), "KIND_OF");
  assert_eq!(of(Access::Field("r#type".into())), "TYPE");
  assert_eq!(of(Access::Field("größe".into())), "GRÖSSE");
  assert_eq!(of(Access::Methods(MethodsAccess::new("kind"))), "KIND");
  assert_eq!(issue().relations[1].constant(), "BESIDE");
}

#[test]
fn a_composite_has_words_of_its_own() {
  let mut m = Model::composite("Stay", "rows", Ops::Opaque);
  assert_eq!(
    m.check().unwrap_err().to_string(),
    "`Stay` has no member, and a composite has one at least"
  );
  m.members = vec![Member::new("start", "Stamp"), Member::new("end", "Stamp")];
  m.range = Some(("start".into(), "end".into()));
  assert_eq!(m.check(), Ok(()));
  let wrong = |f: &dyn Fn(&mut Model)| {
    let mut m = m.clone();
    f(&mut m);
    m.check().unwrap_err().to_string()
  };
  assert_eq!(
    wrong(&|m| m.guarding = Guarding::Guarded),
    "`Stay`: an entity says `guarded` or `unguarded`, a composite says neither"
  );
  assert_eq!(
    wrong(&|m| m.key = vec!["start".into()]),
    "`Stay`: only an entity has `key`, and this is a composite"
  );
  assert_eq!(
    wrong(&|m| m.unique = vec![vec!["start".into()]]),
    "`Stay`: only an entity has `unique`, and this is a composite"
  );
  assert_eq!(
    wrong(&|m| m.revision = 1),
    "`Stay`: only an entity has `revision`, and this is a composite"
  );
  let back = Tie::Back(BackTie::new("Room::STAY"));
  let back = Relation::new("stays", "Room", "Room", back);
  assert_eq!(
    wrong(&|m| m.relations = vec![back.clone()]),
    "`Stay`: only an entity has `backref`, and this is a composite"
  );
  assert_eq!(
    wrong(&|m| m.range = Some(("start".into(), "start".into()))),
    "`Stay`: `range` names `start` twice"
  );
  let mut textual = Model::composite("Stay", "rows", Ops::Textual);
  textual.members = m.members.clone();
  assert_eq!(
    textual.check().unwrap_err().to_string(),
    "`Stay` is a composite, which has no operators `textual`"
  );
  let mut inside = m.clone();
  inside.guarding = Guarding::Inside("Viewer".into());
  assert_eq!(inside.check(), Ok(()));
}

#[test]
fn an_earlier_name_of_a_member_is_no_name_of_another() {
  let twice = |f: &dyn Fn(&mut Model)| {
    let mut m = issue();
    f(&mut m);
    let told = |why: ModelError| String::from(why.unwrap_twice().name());
    m.check().map_err(told)
  };
  let is = |name: &str| Err(String::from(name));
  // a member may be called as the type was, and the other way round
  let fine = twice(&|m| {
    m.members[1].was = vec!["Issue".into(), "headline".into()];
    m.was = vec!["Ticket".into(), "headline".into()];
  });
  assert_eq!(fine, Ok(()));
  assert_eq!(twice(&|m| m.members[1].was = vec!["id".into()]), is("id"));
  assert_eq!(
    twice(&|m| m.members[1].was = vec!["title".into()]),
    is("title")
  );
  assert_eq!(
    twice(&|m| m.members[1].was = vec!["project".into()]),
    is("project")
  );
  let alike = twice(&|m| {
    m.members[0].was = vec!["no".into()];
    m.members[1].was = vec!["no".into()];
  });
  assert_eq!(alike, is("no"));
  assert_eq!(twice(&|m| m.was = vec!["Issue".into()]), is("Issue"));
  assert_eq!(twice(&|m| m.was = vec!["A".into(), "A".into()]), is("A"));
}

#[test]
fn a_type_may_have_another_name_than_its_definition() {
  let mut m = issue();
  assert_eq!(m.path(), "rows::Issue");
  m.rust = Some("IssueRow".into());
  assert_eq!(
    (m.path(), names(&m.definition, &Options::new()).filter()),
    ("rows::IssueRow".into(), Some("IssueFilter"))
  );
  m.module = String::new();
  assert_eq!(m.path(), "IssueRow");
}

#[test]
fn a_wrong_enum_is_told_by_name() {
  let value = |variant: &str, number| {
    let mut v = EnumValue::new(variant);
    v.number = number;
    v
  };
  let state = |store, unknown: Option<&str>, values: &[(&str, Option<u32>)]| {
    let mut m = EnumModel::new(
      "State",
      "rows",
      values.iter().map(|v| value(v.0, v.1)).collect(),
    );
    m.store = store;
    m.unknown = unknown.map(|t| CatchAll::new("Other", t));
    m.check().map_err(|e| e.to_string())
  };
  let two = [("Todo", Some(1)), ("InReview", Some(2))];
  assert_eq!(EnumValue::new("InReview").name, "in_review");
  assert_eq!(
    [
      state(None, None, &[("Todo", None), ("InReview", None)]),
      state(Some(Store::Name), None, &two),
      state(Some(Store::Number), None, &two),
      state(Some(Store::Number), Some("u32"), &two),
      state(Some(Store::Name), Some("String"), &[("Todo", None)])
    ],
    [const { Ok(()) }; 5]
  );
  assert_eq!(
    state(None, Some("u32"), &two),
    Err(
      concat!(
        "`State` is open and does not say how it is stored. Write one of:\n",
        "  #[cribble(store = number)]  an unknown value is stored, read and found; ",
        "the column holds numbers, and every variant states its own\n",
        "  #[cribble(store = name)]    the column holds names; ",
        "an unknown value that has only a number cannot be written, and an unknown name cannot be read\n",
        "Changing it later converts the column. ",
        "`number` is the safer start for an enum that may grow."
      )
      .into()
    )
  );
  // one number is enough: it may be meant for the column
  for some in [&two[..], &[("Todo", None), ("Done", Some(7))]] {
    assert_eq!(
      state(None, None, some),
      Err(
        concat!(
          "`State` has numbers and does not say how it is stored. Write one of:\n",
          "  #[cribble(store = number)]  the column holds numbers, and every variant states its own\n",
          "  #[cribble(store = name)]    the column holds names, and the numbers stand in the metadata alone\n",
          "Changing it later converts the column."
        )
        .into()
      )
    );
  }
  assert_eq!(
    state(
      Some(Store::Number),
      None,
      &[("Todo", Some(1)), ("Done", None)]
    ),
    Err("`State.done` has no number, and `State` is stored by number".into())
  );
  assert_eq!(
    state(
      Some(Store::Number),
      None,
      &[("Todo", Some(1)), ("Done", Some(1))]
    ),
    Err("`State` gives the number 1 twice".into())
  );
  assert_eq!(state(None, None, &[]), Err("`State` has no value".into()));
  assert_eq!(
    state(None, None, &[("Todo", None), ("todo", None)]),
    Err("`State.todo` is there twice".into())
  );
  let mut m = EnumModel::new("State", "", vec![value("Todo", None), value("Done", None)]);
  m.values[1].name = "TODO".into();
  assert_eq!(
    m.check().unwrap_err().to_string(),
    "`State`: `todo` and `TODO` differ in case alone, and an input may write a name in any case"
  );
  // beside a catch-all too, where the column holds numbers and an input the names
  m.unknown = Some(CatchAll::new("Other", "u32"));
  m.store = Some(Store::Number);
  assert!(m.check().unwrap_err().is_folded());
  // by name each is read as it is written, whatever the catch-all holds
  m.store = Some(Store::Name);
  assert_eq!((m.check(), m.path()), (Ok(()), "State".into()));
  m.values[1].name = "\0".into();
  assert_eq!(
    m.check().unwrap_err().to_string(),
    "`State`: \"\\0\" is no name: a name is not empty and has no control character"
  );
}

#[test]
fn an_earlier_name_of_a_value_is_no_name_of_another() {
  let state = |values: &[(&str, &[&str])], was: &[&str]| {
    let own = |was: &[&str]| was.iter().map(|w| String::from(*w)).collect();
    let values = values
      .iter()
      .map(|v| EnumValue::new(v.0).with_was(own(v.1)))
      .collect();
    let model = EnumModel::new("State", "", values).with_was(own(was));
    let told = |why: ModelError| String::from(why.unwrap_twice().name());
    model.check().map_err(told)
  };
  let twice = |name: &str| Err(String::from(name));
  // a value may be called as the type was, and the other way round
  let fine = state(
    &[("Todo", &["open", "State"]), ("Done", &["Status"])],
    &["todo", "open"],
  );
  assert_eq!(fine, Ok(()));
  assert_eq!(
    state(&[("Todo", &["done"]), ("Done", &[])], &[]),
    twice("done")
  );
  assert_eq!(
    state(&[("Todo", &["a"]), ("Done", &["a"])], &[]),
    twice("a")
  );
  assert_eq!(state(&[("Todo", &["a", "a"])], &[]), twice("a"));
  assert_eq!(state(&[("Todo", &["todo"])], &[]), twice("todo"));
  assert_eq!(state(&[("Todo", &[])], &["State"]), twice("State"));
  assert_eq!(
    state(&[("Todo", &[])], &["Status", "Status"]),
    twice("Status")
  );
}

#[test]
fn model_enums_say_their_variant() {
  let one = Shape::One(Ops::Ordered);
  assert!(one.is_one() && !one.is_map() && Shape::Map.is_map());
  assert_eq!(one.clone().unwrap_one(), Ops::Ordered);
  assert_eq!(Shape::Map.try_unwrap_one(), Err(Shape::Map));

  let words = Words::As("Codec".into());
  assert!(words.is_as() && !words.is_bytes() && Words::Bytes.is_bytes());
  assert_eq!(words.clone().unwrap_as(), "Codec");
  assert_eq!(Words::Bytes.try_unwrap_as(), Err(Words::Bytes));

  let access = Access::Field("id".into());
  assert!(access.is_field() && !access.is_methods());
  assert_eq!(access.clone().unwrap_field(), "id");
  assert_eq!(access.clone().try_unwrap_methods(), Err(access));

  let tie = Tie::References(ReferencesTie::new("ids"));
  assert!(tie.is_references() && !tie.is_back());
  assert_eq!(tie.clone().unwrap_references().list(), "ids");
  assert_eq!(tie.clone().try_unwrap_back(), Err(tie));

  let inside = Guarding::Inside("Ctx".into());
  assert!(inside.is_inside() && !inside.is_guarded() && Guarding::Guarded.is_guarded());
  assert_eq!(inside.clone().unwrap_inside(), "Ctx");
  assert_eq!(
    Guarding::Guarded.try_unwrap_inside(),
    Err(Guarding::Guarded)
  );
}

#[test]
fn an_enum_is_compared_by_equality_or_has_an_order() {
  let state = |ops| {
    EnumModel::new("State", "", vec![EnumValue::new("Todo")])
      .with_ops(ops)
      .check()
      .map_err(|e| e.to_string())
  };
  let plain = EnumModel::new("State", "", vec![EnumValue::new("Todo")]);
  assert_eq!((plain.ops(), plain.allocator()), (Ops::Equal, None));
  for ops in [Ops::Opaque, Ops::Equal, Ops::Ordered] {
    assert_eq!(state(ops), Ok(()));
  }
  for (ops, word) in [(Ops::Textual, "textual"), (Ops::Flags, "flags")] {
    let told = format!("`State` is an enum, which has no operators `{word}`");
    assert_eq!((state(ops), ops.as_str()), (Err(told), word));
  }
}

#[test]
fn earlier_names_cannot_collide_after_case_folding() {
  let clash = EnumModel::new(
    "State",
    "",
    vec![
      EnumValue::new("Pending").with_was(vec!["OPEN".into()]),
      EnumValue::new("Open"),
    ],
  );
  let err = clash.check().unwrap_err().unwrap_folded();
  assert_eq!((err.first(), err.second()), ("open", "OPEN"));

  // Two earlier names that differ only by ASCII case also collide.
  let both = EnumModel::new(
    "State",
    "",
    vec![
      EnumValue::new("Todo").with_was(vec!["old".into()]),
      EnumValue::new("Done").with_was(vec!["OLD".into()]),
    ],
  );
  let err = both.check().unwrap_err().unwrap_folded();
  assert_eq!((err.first(), err.second()), ("old", "OLD"));

  // Open enum stored by number still folds names, so earlier names collide too.
  let numbered = EnumModel::new(
    "State",
    "",
    vec![
      EnumValue::new("Pending")
        .with_number(1)
        .with_was(vec!["OPEN".into()]),
      EnumValue::new("Open").with_number(2),
    ],
  )
  .with_store(Store::Number)
  .with_unknown(CatchAll::new("Other", "u32"));
  assert!(numbered.check().unwrap_err().is_folded());

  // Open enum stored by name is case-sensitive, so different cases are distinct.
  let open_name = clash
    .with_store(Store::Name)
    .with_unknown(CatchAll::new("Other", "String"));
  assert_eq!(open_name.check(), Ok(()));
}

#[test]
fn raw_prefix_leaves_default_names_and_stays_in_rust_identifiers() {
  let value = EnumValue::new("r#type");
  assert_eq!((value.name(), value.variant()), ("type", "r#type"));

  let enum_model = EnumModel::new("match", "rows", vec![value]).with_rust("r#match");
  assert_eq!(
    (enum_model.name(), enum_model.rust(), enum_model.path()),
    ("match", Some("r#match"), String::from("rows::r#match"))
  );
  assert_eq!(enum_model.check(), Ok(()));

  let member = Member::new("type", "String").with_access(Access::Field(String::from("r#type")));
  assert_eq!(
    (member.name(), member.access(), member.constant()),
    (
      "type",
      &Access::Field(String::from("r#type")),
      String::from("TYPE"),
    )
  );

  let entity = Model::entity("type", "rows", &["id"], Guarding::Unguarded)
    .with_rust("r#type")
    .with_members(vec![Member::new("id", "i64"), member]);
  assert_eq!(
    (entity.definition().name(), entity.rust(), entity.path()),
    ("type", Some("r#type"), String::from("rows::r#type"))
  );
  assert_eq!(entity.check(), Ok(()));

  let composite = Model::composite("fn", "rows", Ops::Equal)
    .with_rust("r#fn")
    .with_members(vec![
      Member::new("in", "i64").with_access(Access::Field(String::from("r#in"))),
    ]);
  assert_eq!(
    (
      composite.definition().name(),
      composite.rust(),
      composite.path()
    ),
    ("fn", Some("r#fn"), String::from("rows::r#fn"))
  );
  assert_eq!(composite.check(), Ok(()));

  // Explicit names starting with `r#` are refused by `check`.
  let bad_entity = Model::entity("r#type", "rows", &["id"], Guarding::Unguarded)
    .with_members(vec![Member::new("id", "i64")]);
  assert_eq!(
    bad_entity.check().unwrap_err().to_string(),
    "\"r#type\" is no name: a name does not begin with `r#`"
  );

  let bad_composite =
    Model::composite("r#fn", "rows", Ops::Equal).with_members(vec![Member::new("x", "i64")]);
  assert!(bad_composite.check().unwrap_err().is_name());

  let bad_entity_was = Model::entity("Issue", "rows", &["id"], Guarding::Unguarded)
    .with_was(vec!["r#old".into()])
    .with_members(vec![Member::new("id", "i64")]);
  assert!(bad_entity_was.check().unwrap_err().is_name());

  let bad_member = Model::entity("Issue", "rows", &["id"], Guarding::Unguarded).with_members(vec![
    Member::new("id", "i64"),
    Member::new("r#title", "String"),
  ]);
  assert_eq!(
    bad_member.check().unwrap_err().to_string(),
    "`Issue`: \"r#title\" is no name: a name does not begin with `r#`"
  );

  let bad_member_was =
    Model::entity("Issue", "rows", &["id"], Guarding::Unguarded).with_members(vec![
      Member::new("id", "i64"),
      Member::new("title", "String").with_was(vec!["r#old".into()]),
    ]);
  assert!(bad_member_was.check().unwrap_err().is_name());

  let bad_rel = Model::entity("Issue", "rows", &["id"], Guarding::Unguarded)
    .with_members(vec![
      Member::new("id", "i64"),
      Member::new("owner_id", "i64"),
    ])
    .with_relations(vec![Relation::new(
      "r#owner",
      "User",
      "rows::User",
      Tie::Reference(ReferenceTie::new(vec!["owner_id".into()])),
    )]);
  assert!(bad_rel.check().unwrap_err().is_name());

  let bad_enum = EnumModel::new("r#State", "rows", vec![EnumValue::new("Open")]);
  assert!(bad_enum.check().unwrap_err().is_name());

  let bad_enum_was =
    EnumModel::new("State", "rows", vec![EnumValue::new("Open")]).with_was(vec!["r#old".into()]);
  assert!(bad_enum_was.check().unwrap_err().is_name());

  let bad_variant = EnumModel::new(
    "State",
    "rows",
    vec![EnumValue::new("Open").with_name("r#open")],
  );
  assert!(bad_variant.check().unwrap_err().is_name());

  let bad_variant_was = EnumModel::new(
    "State",
    "rows",
    vec![EnumValue::new("Open").with_was(vec!["r#old".into()])],
  );
  assert!(bad_variant_was.check().unwrap_err().is_name());
}

#[test]
fn duplicate_unique_requires_same_members_in_same_order() {
  let base = Model::entity("User", "crate", &["id"], Guarding::Unguarded).with_members(vec![
    Member::new("id", "i64"),
    Member::new("a", "String"),
    Member::new("b", "String"),
  ]);

  let same_single = base
    .clone()
    .with_unique(vec![vec!["a".into()], vec!["a".into()]]);
  let err = same_single.check().unwrap_err().unwrap_same_unique();
  assert_eq!(
    (err.definition(), err.members()),
    ("User", &["a".to_owned()][..])
  );

  let same_pair = base.clone().with_unique(vec![
    vec!["a".into(), "b".into()],
    vec!["a".into(), "b".into()],
  ]);
  let err = same_pair.check().unwrap_err().unwrap_same_unique();
  assert_eq!(err.members(), &["a".to_owned(), "b".to_owned()][..]);

  // Different order is distinct and allowed.
  let swapped = base.with_unique(vec![
    vec!["a".into(), "b".into()],
    vec!["b".into(), "a".into()],
  ]);
  assert_eq!(swapped.check(), Ok(()));
}
