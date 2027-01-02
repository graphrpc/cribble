use crate::{
  derive_composite, derive_entity, derive_filter_input, derive_order_input, derive_scalar,
  filter_input, members, order_input, scalar_enum, scalar_newtype, testing,
};
use cribble_model::{
  Access, AllocatorParam, AskedAs, BackTie, CatchAll, CompositeShape, EnumModel, EnumValue, Flag,
  Guarding, JoinTie, Member, Model, NewtypeModel, NullPlace, Ops, Options, Pair, PolicyWord,
  ReferenceTie, ReferencesTie, Relation, Shape, SortBy, Store, Tie, Words, filter_model,
  order_model,
};
use proc_macro2::TokenStream;
use quote::ToTokens;
use std::{collections::BTreeSet, fs, path::Path as FsPath};
use syn::{Item, Path, UseTree};

/// Every top-level item and module re-exported by `cribble::__private`.
const PRIVATE_NAMES: &[&str] = &[
  "BadValue",
  "Blob",
  "Borrows",
  "Cell",
  "Composite",
  "Entity",
  "EnumMeta",
  "Field",
  "FilterInput",
  "Filterable",
  "Guarded",
  "Holds",
  "KeyPaths",
  "Kind",
  "Length",
  "LiftIn",
  "Link",
  "LinkBy",
  "List",
  "Many",
  "Members",
  "Meta",
  "NullPlace",
  "Nullable",
  "Number",
  "One",
  "Parts",
  "Path",
  "PathTo",
  "PolicyWord",
  "Ranged",
  "Row",
  "Scalar",
  "Set",
  "SortKey",
  "Sortable",
  "Steps",
  "Unstorable",
  "ValueRef",
  "Whole",
  "enums",
  "guard",
  "input",
  "kind",
  "layers",
  "ops",
  "pair",
  "path",
  "read",
];

fn all_fixtures(crate_attr: &str, options: &Options) -> Vec<TokenStream> {
  let attr = |words: &str| match (crate_attr.is_empty(), words.is_empty()) {
    (true, true) => String::new(),
    (true, false) => format!("#[cribble({words})]"),
    (false, true) => format!("#[cribble({crate_attr})]"),
    (false, false) => format!("#[cribble({crate_attr}, {words})]"),
  };

  let mut out = vec![
    // Scalar derives: name enum + catch-all, number enum + catch-all, flags, bytes, as, borrows, ops, all_bits
    testing::items(
      derive_scalar,
      &format!(
        "{} enum State {{ Todo, #[cribble(unknown)] Other(String) }}",
        attr("store = name")
      ),
    )
    .unwrap(),
    testing::items(
      derive_scalar,
      &format!(
        "{} enum Level {{ #[cribble(number = 1)] Low, #[cribble(unknown)] Other(u32) }}",
        attr("store = number, ops = ordered")
      ),
    )
    .unwrap(),
    testing::items(
      derive_scalar,
      &format!(
        "{} struct Rights(u32);",
        attr("flags(READ = 1, ADMIN = 0x40)")
      ),
    )
    .unwrap(),
    testing::items(
      derive_scalar,
      &format!(
        "{} struct Digest(#[cribble(bytes)] [u8; 4], #[cribble(skip)] bool);",
        attr("ops = equal")
      ),
    )
    .unwrap(),
    testing::items(
      derive_scalar,
      &format!(
        "{} struct Hash(u64);",
        attr("all_bits, borrows = inner")
      ),
    )
    .unwrap(),
    // Entity derive: guarded, unguarded, fields, filter, order, layers, refs, backref, join, unique, policy, nulls
    testing::items(
      derive_entity,
      &format!(
        "{}
        #[cribble(unique(project_id, title), ref(parent = Issue, by(project_id, parent_no)))]
        #[cribble(backref(parts = Issue::PARENT), join(beside = Comment, one, on(project_id = project_id)))]
        pub struct Issue {{
          #[cribble(ref(project = Project, open))]
          project_id: i64,
          no: i64,
          parent_no: Option<i64>,
          #[cribble(open, max = 80)]
          title: String,
          #[cribble(nullable(bytes), restricted, nulls = last, client_nulls)]
          hash: Option<Vec<u8>>,
          #[cribble(list(as = codec::Code))]
          codes: Vec<Code>,
          #[cribble(set(bytes))]
          tags: Vec<Vec<u8>>,
        }}",
        attr("guarded, key(project_id, no), fields, filter = IssueFilter, order = IssueOrder")
      ),
    )
    .unwrap(),
    testing::items(
      derive_entity,
      &format!(
        "{} struct Simple {{ #[cribble(key)] id: i64 }}",
        attr("unguarded")
      ),
    )
    .unwrap(),
    // Composite derive: ops, context, range, fields, filter, allocator
    testing::items(
      derive_composite,
      &format!(
        "{}
        pub struct Stay<A: ::core::alloc::Allocator = Global> {{
          start: i64,
          end: i64,
          note: Text<A>,
        }}",
        attr("ops = ordered, context = Viewer, range(start, end), fields, filter = StayFilter<_>, allocator = A")
      ),
    )
    .unwrap(),
    testing::items(
      derive_composite,
      &format!("{} struct Place {{ city: String }}", attr("")),
    )
    .unwrap(),
    // FilterInput derive: entity & composite
    testing::items(
      derive_filter_input,
      &format!(
        "{}
        struct IssueFilter {{
          and: Presence<Vec<IssueFilter>>,
          id: Presence<Ordered<i64>>,
          #[cribble(at = Issue::TITLE)]
          title: Presence<Textual<String>>,
        }}",
        attr("of = Issue")
      ),
    )
    .unwrap(),
    // OrderInput derives: enum & struct (with absent direction/nulls)
    testing::items(
      derive_order_input,
      &format!(
        "{}
        enum IssueField {{
          Id,
          #[cribble(desc, nulls = last)]
          Title,
        }}",
        attr("of = Issue")
      ),
    )
    .unwrap(),
    testing::items(
      derive_order_input,
      &format!(
        "{}
        struct IssueOrder {{
          field: IssueField,
        }}",
        attr("of = Issue")
      ),
    )
    .unwrap(),
  ];

  // Model generators: scalar_enum, scalar_newtype, members, filter_input, order_input
  let state = EnumModel::new("State", "", vec![EnumValue::new("Todo")])
    .with_store(Store::Name)
    .with_unknown(CatchAll::new("Other", "String"));
  let rights = NewtypeModel::new("Rights", "", "u32").with_flags(vec![Flag::new("READ", 1)]);
  let project = Model::entity("Project", "", &["id"], Guarding::Unguarded)
    .with_member(Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))))
    .with_member(
      Member::new("name", "String").with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
    );
  let issue = Model::entity("Issue", "", &["id"], Guarding::Unguarded)
    .with_allocator(AllocatorParam::new("A", "::std::alloc::Global"))
    .with_members(vec![
      Member::new("id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
      Member::new("project_id", "i64").with_asked(AskedAs::new("Int", Shape::One(Ops::Ordered))),
      Member::new("tag_ids", "Vec<i64>"),
      Member::new("hash", "Option<Vec<u8>>")
        .with_words(Words::Nullable(Box::new(Words::Bytes)))
        .with_policy(PolicyWord::Restricted)
        .with_nulls(NullPlace::Last),
      Member::new("note", "String")
        .with_access(Access::Field("note".into()))
        .with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
      Member::new("place", "Place").with_asked(AskedAs::new(
        "Place",
        Shape::Composite(CompositeShape::new("Place").with_asked(true)),
      )),
    ])
    .with_relations(vec![
      Relation::new(
        "project",
        "Project",
        "Project",
        Tie::Reference(ReferenceTie::new(vec!["project_id".into()])),
      )
      .with_asked(true),
      Relation::new(
        "tags",
        "Tag",
        "Tag",
        Tie::References(ReferencesTie::new("tag_ids")),
      )
      .with_asked(true),
      Relation::new(
        "parts",
        "Issue",
        "Issue",
        Tie::Back(BackTie::new("IssueFields::PARENT")),
      )
      .with_asked(true),
      Relation::new(
        "around",
        "Issue",
        "Issue",
        Tie::Join(JoinTie::new(vec![Pair::new("id", "IssueFields::ID")])),
      )
      .with_asked(true),
    ])
    .with_sort_by_path(
      SortBy::new(vec!["project".into(), "name".into()])
        .with_desc(true)
        .with_nulls(NullPlace::First),
    );
  let place = Model::composite("Place", "", Ops::Opaque).with_member(
    Member::new("city", "String").with_asked(AskedAs::new("String", Shape::One(Ops::Textual))),
  );
  let filter = filter_model(&issue, options).unwrap().unwrap();
  let order = order_model(&issue, options, [&project, &place])
    .unwrap()
    .unwrap();

  out.push(TokenStream::from(scalar_enum(&state, options).unwrap()));
  out.push(TokenStream::from(scalar_newtype(&rights, options).unwrap()));
  out.push(TokenStream::from(members(&issue, options).unwrap()));
  out.push(TokenStream::from(members(&place, options).unwrap()));
  out.push(TokenStream::from(filter_input(&filter, options).unwrap()));
  out.push(TokenStream::from(order_input(&order, options).unwrap()));
  out
}

fn collect_use_names(tree: &UseTree, out: &mut BTreeSet<String>) {
  match tree {
    UseTree::Path(path) => collect_use_names(&path.tree, out),
    UseTree::Group(group) => {
      for item in &group.items {
        collect_use_names(item, out);
      }
    }
    UseTree::Name(name) => {
      out.insert(name.ident.to_string());
    }
    UseTree::Rename(rename) => {
      out.insert(rename.rename.to_string());
    }
    UseTree::Glob(_) => panic!("`__private` must not contain a glob re-export"),
  }
}

#[test]
fn every_emitted_crate_path_goes_through_private() {
  let default_prefix: Path = syn::parse_str("::cribble").unwrap();
  let mut default_count = 0;
  for tokens in all_fixtures("", &Options::new()) {
    let (count, _) = testing::private_paths(&tokens, &default_prefix);
    assert!(count > 0, "fixture emitted no crate path: {tokens}");
    default_count += count;
  }
  assert!(
    default_count > 100,
    "unexpectedly low count: {default_count}"
  );

  // Every derive and model generator under a re-exported crate name emits zero `cribble::` paths.
  let custom_prefix: Path = syn::parse_str("reexported::at").unwrap();
  let custom_options = Options::new().with_cribble("reexported::at");
  let mut custom_count = 0;
  for tokens in all_fixtures("crate = reexported::at", &custom_options) {
    let (count, _) = testing::private_paths(&tokens, &custom_prefix);
    assert!(count > 0, "custom fixture emitted no crate path: {tokens}");
    custom_count += count;
  }
  assert_eq!(custom_count, default_count);
}

#[test]
fn private_module_holds_only_what_generated_code_names() {
  let prefix: Path = syn::parse_str("::cribble").unwrap();
  let mut emitted = BTreeSet::new();
  for tokens in all_fixtures("", &Options::new()) {
    let (_, names) = testing::private_paths(&tokens, &prefix);
    emitted.extend(names);
  }
  let listed: BTreeSet<String> = PRIVATE_NAMES.iter().map(|s| (*s).to_owned()).collect();
  assert_eq!(
    emitted, listed,
    "mismatch between emitted `__private` names and `PRIVATE_NAMES`"
  );

  // In a workspace checkout, also verify `cribble/src/lib.rs`'s `pub mod __private` re-exports
  // exactly this set of names and contains re-exports alone.
  let cribble_lib = FsPath::new(env!("CARGO_MANIFEST_DIR")).join("../cribble/src/lib.rs");
  if cribble_lib.exists() {
    let source = fs::read_to_string(&cribble_lib).unwrap();
    let file = syn::parse_file(&source).unwrap();
    let mut declared = BTreeSet::new();
    let mut found_mod = false;
    for item in &file.items {
      if let Item::Mod(module) = item
        && module.ident == "__private"
      {
        found_mod = true;
        let (_, items) = module.content.as_ref().expect("inline `__private` module");
        for inner in items {
          match inner {
            Item::Use(item_use) => collect_use_names(&item_use.tree, &mut declared),
            other => panic!(
              "`__private` must contain re-exports alone, found: {}",
              other.to_token_stream()
            ),
          }
        }
      }
    }
    assert!(
      found_mod,
      "`pub mod __private` not found in cribble/src/lib.rs"
    );
    assert_eq!(
      declared, listed,
      "mismatch between `cribble::__private` re-exports and fixture output"
    );
  }
}
