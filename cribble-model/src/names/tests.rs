use super::*;
use crate::{
  BackTie, CompositeShape, CompositeSort, EntitySort, Guarding, ReferenceTie, ReferencesTie, Tie,
  facts::inputs, fixture::issue,
};

fn entity(name: &str, key_parts: u8) -> Definition {
  Definition::new(name, Sort::Entity(EntitySort::new(key_parts)))
}

fn all(d: &Definition, o: &Options) -> String {
  names(d, o)
    .iter()
    .map(|n| n.1)
    .collect::<Vec<_>>()
    .join(" ")
}

fn asked(said: &str, shape: Shape, nullable: bool) -> AskedAs {
  if nullable {
    AskedAs::or_null(said, shape)
  } else {
    AskedAs::new(said, shape)
  }
}

#[test]
fn a_definition_gives_its_names() {
  let o = Options::default();
  assert_eq!(
    all(&entity("Issue", 1), &o),
    "IssueFilter IssueOrder IssueOrderField IssueFields"
  );
  assert_eq!(
    all(&entity("Line", 2), &o),
    "LineFilter LineOrder LineOrderField LineKey LineFields"
  );
  let on_type = Options::new().with_constants(Place::OnType);
  assert_eq!(
    all(
      &Definition::new(
        "Money",
        Sort::Composite(CompositeSort::new().with_ops(Ops::Equal))
      ),
      &o
    ),
    "MoneyFilter MoneyOperand MoneyFields"
  );
  assert_eq!(
    all(
      &Definition::new("Owner", Sort::Composite(CompositeSort::new())),
      &on_type
    ),
    "OwnerFilter"
  );
  let other = Options::new()
    .with_rename("Issue", Role::Filter, "FindIssues")
    .with_left_out(Role::Order);
  assert_eq!(
    all(&entity("Issue", 1), &other),
    "FindIssues IssueOrderField IssueFields"
  );
  assert_eq!(
    (
      names(&entity("Issue", 1), &other).filter(),
      names(&entity("Issue", 1), &other).get(Role::Key)
    ),
    (Some("FindIssues"), None)
  );
}

#[test]
fn a_member_picks_its_input() {
  let o = Options::default();
  let m = |shape, nullable, regex| {
    let m = Member::new("m", "i64")
      .with_regex(regex)
      .with_asked(asked("Int", shape, nullable));
    pick(&m, &o).to_string()
  };
  let int = || Shape::One(Ops::Ordered);
  let money = |asked| Shape::Composite(CompositeShape::new("Money").with_asked(asked));
  assert_eq!(m(int(), false, false), "Ordered<Int>");
  assert_eq!(m(int(), true, false), "OrderedOrNull<Int>");
  assert_eq!(
    [Ops::Equal, Ops::Flags].map(|p| m(Shape::One(p), true, false)),
    ["EqualOrNull<Int>", "FlagsOrNull<Int>"]
  );
  assert_eq!(m(Shape::One(Ops::Textual), false, false), "Textual<Int>");
  assert_eq!(m(Shape::One(Ops::Textual), false, true), "Matching<Int>");
  assert_eq!(m(int(), false, true), "Ordered<Int>");
  assert_eq!(
    m(Shape::many(int()), false, false),
    "Items<Int, Ordered<Int>>"
  );
  assert_eq!(
    m(Shape::many(int()), true, false),
    "ItemsOrNull<Int, Ordered<Int>>"
  );
  assert_eq!(
    m(Shape::many_or_null(int()), false, false),
    "Items<Int, OrderedOrNull<Int>>"
  );
  assert_eq!(
    m(Shape::many_or_null(Shape::One(Ops::Textual)), true, true),
    "ItemsOrNull<Int, MatchingOrNull<Int>>"
  );
  assert_eq!(m(money(true), true, false), "MoneyFilter");
  assert_eq!(
    m(Shape::many(money(true)), false, false),
    "Each<MoneyFilter>"
  );
  assert_eq!(
    m(Shape::many_or_null(money(true)), true, false),
    "EachOrNull<MoneyFilter>"
  );
  assert_eq!(
    m(money(false), false, false),
    "(skipped: a composite without a filter of its own)"
  );
  assert_eq!(
    m(Shape::many(money(false)), false, false),
    "(skipped: a composite without a filter of its own)"
  );
  assert_eq!(
    m(Shape::One(Ops::Opaque), false, false),
    "(skipped: a value without an operator)"
  );
  assert_eq!(
    m(Shape::many(Shape::many(int())), false, false),
    "(skipped: a list of lists)"
  );
  assert_eq!(
    m(Shape::many(Shape::many(Shape::Map)), false, false),
    "(skipped: a list of lists)"
  );
  assert_eq!(m(Shape::Map, false, false), "(skipped: a map)");
  assert_eq!(
    pick(&Member::new("m", "i64"), &o).to_string(),
    "(skipped: its model says nothing for an input)"
  );
  let m = Member::new("m", "Money").with_asked(AskedAs::new("Money", money(true)));
  let without = Options::new().with_left_out(Role::Filter);
  assert_eq!(pick(&m, &without), Pick::Skipped(Skip::FiltersLeftOut));
  assert_eq!(
    pick(&m, &without).to_string(),
    "(skipped: filters are left out)"
  );
  let renamed = Options::new().with_rename("Money", Role::Filter, "FindMoney");
  assert_eq!(pick(&m, &renamed), Pick::Own("FindMoney".into()));
}

#[test]
fn every_shared_pick_is_a_shipped_input_with_as_many_arguments() {
  let shapes = |ops| {
    [
      Shape::One(ops),
      Shape::many(Shape::One(ops)),
      Shape::many_or_null(Shape::One(ops)),
      Shape::many(Shape::Composite(
        CompositeShape::new("Money").with_asked(true),
      )),
    ]
  };
  fn ask(p: &Pick) {
    if let Pick::Shared(SharedPick { of, args }) = p {
      assert_eq!(
        inputs()
          .iter()
          .find(|i| i.name() == *of)
          .expect(of)
          .params()
          .len(),
        args.len(),
        "{of}"
      );
      args.iter().for_each(ask);
    }
  }
  let mut n = 0;
  for ops in [
    Ops::Opaque,
    Ops::Equal,
    Ops::Ordered,
    Ops::Textual,
    Ops::Flags,
  ] {
    for shape in shapes(ops) {
      for (nullable, regex) in [(false, false), (false, true), (true, false), (true, true)] {
        let m = Member::new("m", "i64").with_regex(regex).with_asked(asked(
          "Int",
          shape.clone(),
          nullable,
        ));
        ask(&pick(&m, &Options::default()));
        n += 1;
      }
    }
  }
  assert_eq!(n, 80);
}

#[test]
fn a_relation_picks_the_filter_of_its_target() {
  let to = |tie, asked, o: &Options| {
    let r = Relation::new("project", "Project", "rows::Project", tie).with_asked(asked);
    pick_relation(&entity("Issue", 1), &r, o)
      .map(|p| p.to_string())
      .map_err(|e| e.to_string())
  };
  let o = Options::default();
  let back = |one| Tie::Back(BackTie::new("Issue::PROJECT").with_one(one));
  assert_eq!(
    (to(back(true), true, &o), to(back(false), true, &o)),
    (
      Ok("To<ProjectFilter>".into()),
      Ok("Each<ProjectFilter>".into())
    )
  );
  assert_eq!(
    (
      to(Tie::Reference(ReferenceTie::new(vec![])), true, &o),
      to(Tie::References(ReferencesTie::new("x")), true, &o)
    ),
    (
      Ok("To<ProjectFilter>".into()),
      Ok("Each<ProjectFilter>".into())
    )
  );
  let none = "`Issue.project` leads to `Project`, which has no filter: ask for one there, or leave the relation out";
  assert_eq!(to(back(true), false, &o), Err(none.into()));
  assert_eq!(
    to(
      back(true),
      true,
      &Options::new().with_left_out(Role::Filter)
    ),
    Err(none.into())
  );
  let renamed = Options::new().with_rename("Project", Role::Filter, "FindProjects");
  assert_eq!(
    to(back(true), true, &renamed),
    Ok("To<FindProjects>".into())
  );
}

#[test]
fn a_key_has_a_type() {
  let o = Options::default();
  let with_key = |key: &[&str]| {
    Model::entity("Issue", "rows", key, Guarding::Guarded).with_members(issue().members().to_vec())
  };
  let two = with_key(&["title", "id"]);
  let renamed = Options::new().with_rename("Issue", Role::Key, "IssueRef");
  let without = Options::new().with_left_out(Role::Key);
  assert_eq!(
    [
      key_type(&issue(), &o),
      key_type(&two, &o),
      key_type(&two, &renamed),
      key_type(&two, &without)
    ]
    .map(Option::unwrap),
    ["i64", "IssueKey", "IssueRef", "(String, i64)"]
  );
  let lost = with_key(&["nobody"]);
  assert_eq!(
    [
      key_type(&Model::composite("Money", "rows", Ops::Equal), &o),
      key_type(&lost, &o)
    ],
    [None, None]
  );
}

#[test]
fn a_rust_name_has_one_neutral_form() {
  for (rust, neutral) in [
    ("Issue", "issue"),
    ("OrderLine", "order_line"),
    ("HTTPLog", "http_log"),
    ("Utf8Bytes", "utf8_bytes"),
    ("V2Key", "v2_key"),
    ("InReview", "in_review"),
    ("ID", "id"),
    ("already_snake", "already_snake"),
    ("A", "a"),
    ("", ""),
    ("ABTest", "ab_test"),
    ("X1Y", "x1_y"),
    ("Order_Line", "order_line"),
    ("ÉtatCivil", "État_civil"),
  ] {
    assert_eq!(snake(rust), neutral, "{rust}");
    assert_eq!(snake(neutral), neutral);
  }
}

/// The rule once more, over a list of the letters.
#[test]
fn snake_chars() {
  let slow = |rust: &str| {
    let c: Vec<char> = rust.chars().collect();
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
      let starts = i > 0 && x.is_ascii_uppercase() && c[i - 1] != '_';
      let word = starts && !c[i - 1].is_ascii_uppercase();
      if word || (starts && c.get(i + 1).is_some_and(char::is_ascii_lowercase)) {
        out.push('_')
      }
      out.push(x.to_ascii_lowercase())
    }
    out
  };
  let (letters, mut seed) = (['a', 'B', 'C', 'd', '_', '7', 'É', 'ß'], 7u64);
  for _ in 0..100_000 {
    let mut rust = String::new();
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    let mut left = seed >> 24;
    for _ in 0..left % 11 {
      left /= 11;
      rust.push(letters[left as usize % 8])
    }
    assert_eq!(snake(&rust), slow(&rust), "{rust}")
  }
}

#[test]
fn a_pick_says_its_variant() {
  let scalar = Pick::Scalar("Int".into());
  let skipped = Pick::Skipped(Skip::Unsaid);
  assert!(scalar.is_scalar() && !scalar.is_skipped() && skipped.is_skipped());
  assert_eq!(scalar.clone().unwrap_scalar(), "Int");
  assert_eq!(skipped.clone().try_unwrap_scalar(), Err(skipped.clone()));
  assert_eq!(skipped.unwrap_skipped(), Skip::Unsaid);
  assert_eq!(scalar.clone().try_unwrap_own(), Err(scalar));
  let flag = Pick::Flag;
  let list = Pick::List(Box::new(Pick::Own("IssueFilter".into())));
  assert!(flag.is_flag() && list.is_list());
  assert_eq!(flag.to_string(), "bool");
  assert_eq!(list.to_string(), "[IssueFilter]");
  assert_eq!(*list.unwrap_list(), Pick::Own("IssueFilter".into()));
}
