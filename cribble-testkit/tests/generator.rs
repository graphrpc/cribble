//! What a generator writes out of models. The items lie in `generated/`, so that a change of them is
//! read like any other, and `generated.rs` uses them.
//! `CRIBBLE_BLESS=1 cargo test -p cribble-testkit --test generator` writes them anew.

use cribble_codegen::{filter_input, members, order_input, scalar_enum, scalar_newtype};
use cribble_model::{
  Access, AllocatorParam, AskedAs, BackTie, CatchAll, CompositeShape, EnumModel, EnumValue, Flag,
  Guarding, JoinTie, Member, MethodsAccess, Model, NewtypeModel, NullPlace, Ops, Options, Pair,
  Place, PolicyWord, ReferenceTie, ReferencesTie, Relation, Shape, Store, Tie, Words, filter_model,
  order_model,
};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::{env, fs, path::Path};

fn scalars() -> TokenStream {
  let options = Options::new();
  let of = "crate::rows";
  let memory = || AllocatorParam::new("A", "::std::alloc::Global");
  let state = EnumModel::new(
    "state",
    of,
    vec![
      EnumValue::new("Todo").with_was(vec!["open".into()]),
      EnumValue::new("Done"),
    ],
  );
  let level = EnumModel::new("Level", of, vec![EnumValue::new("Low").with_number(1)])
    .with_store(Store::Number)
    .with_ops(Ops::Ordered)
    .with_unknown(CatchAll::new("Other", "u32"));
  let sort = EnumModel::new("Sort", of, vec![EnumValue::new("Bug")])
    .with_store(Store::Name)
    .with_unknown(CatchAll::new("Other", "::packvec::Utf8Bytes<A>"))
    .with_allocator(memory());
  let enums = [state.with_rust("State"), level, sort];
  let newtypes = [
    NewtypeModel::new("UserId", of, "i64").with_ops(Ops::Equal),
    NewtypeModel::new("Digest", of, "[u8; 4]")
      .with_field("bytes")
      .with_words(Words::Bytes)
      .with_skipped(vec!["seen".into()]),
    NewtypeModel::new("Nick", of, "::packvec::Utf8Bytes<A>")
      .with_borrows_inner(true)
      .with_allocator(memory()),
    NewtypeModel::new("Rights", of, "u32")
      .with_flags(vec![Flag::new("READ", 1), Flag::new("ADMIN", 0x40)]),
  ];
  let enums = enums.iter().map(|m| scalar_enum(m, &options).unwrap());
  let newtypes = newtypes
    .iter()
    .map(|m| scalar_newtype(m, &options).unwrap());
  enums.chain(newtypes).map(TokenStream::from).collect()
}

fn rows() -> TokenStream {
  let of = "crate::rows";
  let (id, text) = (
    |name: &str| Member::new(name, "i64"),
    "::std::string::String",
  );
  let refers = |name: &str, to: &str, by: &[&str]| {
    let by = by.iter().map(|m| (*m).to_owned()).collect();
    let target = format!("{of}::{to}");
    Relation::new(name, to, target, Tie::Reference(ReferenceTie::new(by)))
  };
  let name = Member::new("name", text)
    .with_doc("What people call it.")
    .with_was(vec!["title".into()])
    .with_max(80);
  let project = Model::entity("Project", of, &["id"], Guarding::Unguarded)
    .with_members(vec![id("id"), name])
    .with_unique(vec![vec!["name".into()]]);
  let layer = |words| Words::Nullable(Box::new(words));
  let hash = Member::new("hash", "::core::option::Option<::std::vec::Vec<u8>>")
    .with_words(layer(Words::Bytes))
    .with_policy(PolicyWord::Restricted)
    .with_nulls(NullPlace::Last);
  let around = JoinTie::new(vec![Pair::new("project_id", "IssueFields::PROJECT_ID")]);
  let issue = Model::entity("Issue", of, &["project_id", "no"], Guarding::Guarded)
    .with_was(vec!["Ticket".into()])
    .with_revision(2)
    .with_members(vec![
      id("project_id"),
      id("no"),
      Member::new("parent_no", "::core::option::Option<i64>"),
      hash,
      Member::new("also_in", "::std::vec::Vec<i64>"),
      Member::new("stay", "crate::rows::Stay"),
    ])
    .with_relations(vec![
      refers("project", "Project", &["project_id"]).with_doc("Where it is worked on."),
      refers("parent", "Issue", &["project_id", "parent_no"]),
      Relation::new(
        "others",
        "Project",
        "crate::rows::Project",
        Tie::References(ReferencesTie::new("also_in")),
      ),
      Relation::new("around", "Issue", "crate::rows::Issue", Tie::Join(around))
        .with_policy(PolicyWord::Open),
      Relation::new(
        "parts",
        "Issue",
        "crate::rows::Issue",
        Tie::Back(BackTie::new("IssueFields::PARENT")),
      ),
    ]);
  let read = |name: &str| id(name).with_access(Access::Methods(MethodsAccess::new(name)));
  let stay = Model::composite("Stay", of, Ops::Ordered)
    .with_members(vec![read("start"), read("end")])
    .with_range("start", "end");
  let note = Model::composite("Note", of, Ops::Opaque)
    .with_members(vec![Member::new("text", "::packvec::Utf8Bytes<A>")])
    .with_allocator(AllocatorParam::new("A", "::std::alloc::Global"));
  let options = Options::new();
  let all = [project, issue, stay, note];
  let all = all.iter().map(|m| members(m, &options).unwrap());
  all.map(TokenStream::from).collect()
}

fn orders() -> TokenStream {
  let options = Options::new();
  let mut out = Vec::new();

  // Issue from `rows()` (`crate::rows` with `Place::Beside` -> bare `IssueFields` / `ProjectFields` / `StayFields`).
  let of = "crate::rows";
  let project = Model::entity("Project", of, &["id"], Guarding::Unguarded)
    .with_member(Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))))
    .with_member(
      Member::new("name", "::std::string::String")
        .with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
    );
  let stay = Model::composite("Stay", of, Ops::Ordered)
    .with_member(
      Member::new("start", "i64")
        .with_access(Access::Methods(MethodsAccess::new("start")))
        .with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
    )
    .with_member(
      Member::new("end", "i64")
        .with_access(Access::Methods(MethodsAccess::new("end")))
        .with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
    )
    .with_range("start", "end");
  let issue = Model::entity("Issue", of, &["project_id", "no"], Guarding::Guarded)
    .with_members(vec![
      Member::new("project_id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
      Member::new("no", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
      Member::new("parent_no", "::core::option::Option<i64>")
        .with_asked(AskedAs::or_null("Int", Shape::One(Ops::Ordered))),
      Member::new("stay", "crate::rows::Stay").with_asked(AskedAs::new(
        "Stay",
        Shape::Composite(CompositeShape::new("Stay")),
      )),
    ])
    .with_relations(vec![
      Relation::new(
        "project",
        "Project",
        "crate::rows::Project",
        Tie::Reference(ReferenceTie::new(vec!["project_id".into()])),
      )
      .with_asked(true),
      Relation::new(
        "parent",
        "Issue",
        "crate::rows::Issue",
        Tie::Reference(ReferenceTie::new(vec![
          "project_id".into(),
          "parent_no".into(),
        ])),
      )
      .with_asked(true),
    ])
    .with_sort_path(vec!["project".into(), "name".into()])
    .with_sort_path(vec!["stay".into(), "end".into()]);
  let issue_order = order_model(&issue, &options, [&project, &stay])
    .unwrap()
    .unwrap();
  out.push(TokenStream::from(
    order_input(&issue_order, &options).unwrap(),
  ));

  // Three-step order paths: relation+relation, relation+composite, composite+relation.
  let deep = "crate::deep_rows";
  let owner = Model::entity("Owner", deep, &["id"], Guarding::Unguarded)
    .with_member(Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))))
    .with_member(
      Member::new("name", "::std::string::String")
        .with_max(80)
        .with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
    );
  let place = Model::composite("Place", deep, Ops::Opaque)
    .with_member(
      Member::new("city", "::std::string::String")
        .with_max(80)
        .with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
    )
    .with_member(
      Member::new("owner_id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
    )
    .with_relation(
      Relation::new(
        "owner",
        "Owner",
        "crate::deep_rows::Owner",
        Tie::Reference(ReferenceTie::new(vec!["owner_id".into()])),
      )
      .with_asked(true),
    );
  let team = Model::entity("Team", deep, &["id"], Guarding::Unguarded)
    .with_member(Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))))
    .with_member(
      Member::new("owner_id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
    )
    .with_member(
      Member::new("place", "crate::deep_rows::Place").with_asked(AskedAs::new(
        "Place",
        Shape::Composite(CompositeShape::new("Place")),
      )),
    )
    .with_relation(
      Relation::new(
        "owner",
        "Owner",
        "crate::deep_rows::Owner",
        Tie::Reference(ReferenceTie::new(vec!["owner_id".into()])),
      )
      .with_asked(true),
    );
  let task = Model::entity("Task", deep, &["id"], Guarding::Unguarded)
    .with_member(Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))))
    .with_member(
      Member::new("team_id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
    )
    .with_member(
      Member::new("place", "crate::deep_rows::Place").with_asked(AskedAs::new(
        "Place",
        Shape::Composite(CompositeShape::new("Place")),
      )),
    )
    .with_relation(
      Relation::new(
        "team",
        "Team",
        "crate::deep_rows::Team",
        Tie::Reference(ReferenceTie::new(vec!["team_id".into()])),
      )
      .with_asked(true),
    )
    .with_sort_path(vec!["team".into(), "owner".into(), "name".into()])
    .with_sort_path(vec!["team".into(), "place".into(), "city".into()])
    .with_sort_path(vec!["place".into(), "owner".into(), "name".into()]);
  for m in [&owner, &place, &team, &task] {
    out.push(TokenStream::from(members(m, &options).unwrap()));
  }
  let task_order = order_model(&task, &options, [&owner, &place, &team])
    .unwrap()
    .unwrap();
  out.push(TokenStream::from(
    order_input(&task_order, &options).unwrap(),
  ));

  out.into_iter().collect()
}

fn filters() -> TokenStream {
  let issue = Model::entity("Issue", "crate::memory_rows", &["id"], Guarding::Unguarded)
    .with_members(vec![
      Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
      Member::new("title", "::packvec::Utf8Bytes<A>")
        .with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
    ])
    .with_allocator(AllocatorParam::new("A", "::std::alloc::Global"));
  let options = Options::new().with_constants(Place::OnType);
  let row = members(&issue, &options).unwrap();
  let filter = filter_model(&issue, &options).unwrap().unwrap();
  let filter = filter_input(&filter, &options).unwrap();
  [row, filter].into_iter().map(TokenStream::from).collect()
}

/// Each input that cribble ships, made of nothing and filled by the names of its fields. A decoder
/// knows no more of them.
fn setters() -> TokenStream {
  let mut out = String::new();
  for input in cribble_model::inputs() {
    let params = vec!["i64"; input.params().len()].join(", ");
    out += &format!("let mut input = {}::<{params}>::default();", input.name());
    for field in input.fields() {
      out += &format!("input.set_{}(Presence::Null);", field.rust())
    }
    out += "said(&input);"
  }
  let all = format!("pub fn fill(mut said: impl FnMut(&dyn Debug)) {{ {out} }}");
  all.parse().unwrap()
}

/// The items as a reader wants them: a line for each statement, each arm of a `match` and each brace.
fn lines(tokens: TokenStream, indent: usize, out: &mut String) {
  let mut line = TokenStream::new();
  let (mut has_arrow, mut depth) = (false, 0);
  for tree in tokens {
    match &tree {
      TokenTree::Group(of) if of.delimiter() == Delimiter::Brace && of.stream().is_empty() => {
        write(&mut line, " {}", indent, out);
        continue;
      }
      TokenTree::Group(of) if of.delimiter() == Delimiter::Brace => {
        write(&mut line, " {", indent, out);
        lines(of.stream(), indent + 2, out);
        out.push_str(&format!("{:indent$}}}\n", ""));
        has_arrow = false;
        continue;
      }
      // what ends a block stands behind it
      TokenTree::Punct(p) if line.is_empty() && matches!(p.as_char(), ',' | ';') => {
        out.pop();
        out.push(p.as_char());
        out.push('\n');
        continue;
      }
      _ => {}
    }
    let ends = match &tree {
      TokenTree::Punct(p) => match p.as_char() {
        ';' => true,
        ',' => has_arrow && depth == 0,
        '<' => {
          depth += 1;
          false
        }
        // the head of an arrow ends no list of types
        '>' if !line.to_string().ends_with(['=', '-']) => {
          depth -= 1;
          false
        }
        _ => false,
      },
      _ => false,
    };
    line.extend([tree]);
    has_arrow |= line.to_string().ends_with("=>");
    if ends {
      write(&mut line, "", indent, out);
      has_arrow = false;
    }
  }
  if !line.is_empty() {
    write(&mut line, "", indent, out);
  }
}

fn write(line: &mut TokenStream, end: &str, indent: usize, out: &mut String) {
  let mut text = std::mem::take(line).to_string();
  // a path that begins at a crate keeps the blank before it
  for root in ["cribble", "core", "std", "packvec"] {
    text = text.replace(&format!(":: {root} "), &format!("\u{1}{root} "));
  }
  for (wide, tight) in [
    (" :: ", "::"),
    (" . ", "."),
    (" ?", "?"),
    ("? .", "?."),
    (" ;", ";"),
    (" ,", ","),
    (" :", ":"),
    ("& ", "&"),
    ("&&", "&& "),
    (" = < ", " = \u{2}"),
    (", < ", ", \u{2}"),
    (" << ", "<\u{2}"),
    (" -> < ", " -> \u{2}"),
    (": < ", ": \u{2}"),
    ("Result < ", "Result\u{2}"),
    ("# [", "#["),
    (" (", "("),
    ("=(", "= ("),
    (":(", ": ("),
    (" < ", "<"),
    ("< ", "<"),
    (" >", ">"),
    ("] ", "]\n"),
    ("\u{1}", "::"),
    ("\u{2}", "<"),
  ] {
    text = text.replace(wide, tight);
  }
  let text = text.replace('\n', &format!("\n{:indent$}", ""));
  out.push_str(&format!("{:indent$}{text}{end}\n", ""));
}

#[test]
fn the_file_is_what_the_models_give() {
  for (name, items) in [
    ("scalars.rs", scalars()),
    ("rows.rs", rows()),
    ("filters.rs", filters()),
    ("orders.rs", orders()),
    ("setters.rs", setters()),
  ] {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
      .join("tests/generated")
      .join(name);
    let mut now = String::new();
    lines(items, 0, &mut now);
    if env::var_os("CRIBBLE_BLESS").is_some() {
      fs::write(&file, &now).unwrap();
    }
    let kept = fs::read_to_string(&file).unwrap();
    let other = kept.lines().zip(now.lines()).position(|(a, b)| a != b);
    assert!(
      kept == now,
      "the items in {name} changed, at line {:?}: the head of this file says how they are written anew",
      other.map(|i| i + 1)
    );
  }
}
