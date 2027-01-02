use super::*;
use crate::testing::{self, holds_items, points};
use cribble_model::{
  AllocatorParam, BackTie, JoinTie, MethodsAccess, Pair, ReferenceTie, ReferencesTie,
};

fn entity_of(source: &str) -> TokenStream {
  testing::items(derive_entity, source).unwrap()
}

/// An entity with a key and these words and members beside it.
fn entity(on_type: &str, members: &str) -> String {
  format!("#[cribble(unguarded)] {on_type} struct Issue {{ #[cribble(key)] id: i64, {members} }}")
}

fn composite(on_type: &str, members: &str) -> String {
  format!("{on_type} struct Money {{ amount: i64, {members} }}")
}

fn told(source: String) -> Vec<(String, String)> {
  let derive = if source.contains("struct Money") {
    derive_composite
  } else {
    derive_entity
  };
  testing::told(derive, &source)
}

#[test]
fn an_entity_says_its_guard_and_its_key() {
  points! {
    "struct Issue { #[cribble(key)] id: i64 }".to_owned() => "Issue",
      "an entity says whether its rows need a guard: write `#[cribble(guarded)]`, and implement `cribble::Guarded`, or `#[cribble(unguarded)]`";
    entity("#[cribble(guarded)]", "") => "unguarded",
      "one of `guarded` and `unguarded`: a row needs a guard or needs none";
    "#[cribble(guarded)] struct Issue { id: i64 }".to_owned() => "Issue",
      "an entity names its key: write `#[cribble(key)]` on the member, or `#[cribble(key(a, b))]` on the type";
    entity("", "#[cribble(key)] no: i64") => "key",
      "a key of several members stands on the type, where their order is said: `#[cribble(key(a, b))]`";
    entity("#[cribble(key(id))]", "") => "key", "the type names the key already";
    "#[cribble(unguarded, key(a, b, c, d, e, f, g, h, i))] struct Issue { a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8, i: u8 }".to_owned()
      => "i", "`Issue`: a key has 1 to 8 parts, and this one has 9";
  }
}

#[test]
fn an_error_points_at_the_word_that_is_wrong() {
  points! {
    entity("#[cribble(ops = equal)]", "") => "ops",
      "`ops` stands on a scalar or a composite; on an entity stand `allocator`, `backref`, `closed`, `crate`, `fields`, `filter`, `guarded`, `join`, `key`, `name`, `order`, `ref`, `revision`, `unguarded`, `unique`, `was`";
    composite("#[cribble(key(amount))]", "") => "key",
      "`key` stands on an entity or its member; on a composite stand `allocator`, `closed`, `context`, `crate`, `fields`, `filter`, `join`, `name`, `ops`, `range`, `ref`, `was`";
    composite("", "#[cribble(unique)] code: i64") => "unique",
      "`unique` stands on an entity or its member; on a member of a composite stand `all_bits`, `as`, `bytes`, `client_nulls`, `derived`, `list`, `max`, `name`, `nullable`, `nulls`, `open`, `ref`, `restricted`, `set`, `skip`, `was`";
    entity("#[cribble(name = \"\")]", "") => "\"\"",
      "\"\" is no name: a name is not empty and has no control character";
    entity("", "#[cribble(was = \"\")] title: String") => "\"\"",
      "`Issue`: \"\" is no name: a name is not empty and has no control character";
    entity("#[cribble(revision = \"2\")]", "") => "\"2\"", "this is written `revision = 2`";
    entity("#[cribble(revision = 2u8)]", "") => "2u8",
      "a revision is a whole number from 0 to 4294967295, without a suffix";
    entity("", "#[cribble(max = -1)] title: String") => "-1",
      "`max` is a number of bytes, from 0 to 4294967295 and without a suffix";
    entity("", "#[cribble(nulls = middle)] title: Option<String>") => "middle",
      "this is written `nulls = first` or `nulls = last`";
    entity("", "#[cribble(open, restricted)] title: String") => "restricted",
      "one of `open` and `restricted`";
    entity("#[cribble(closed = false)]", "") => "=", "this is written `closed`";
    entity("", "#[cribble(client_nulls = true)] title: Option<String>") => "=", "this is written `client_nulls`";
    entity("", "#[cribble(unique(id))] title: String") => "(", "this is written `unique`";
    entity("", "#[cribble(regex)] title: String") => "regex",
      "cribble does not have `regex` yet; on a member of an entity stand `all_bits`, `as`, `bytes`, `client_nulls`, `derived`, `key`, `list`, `max`, `name`, `nullable`, `nulls`, `open`, `ref`, `restricted`, `set`, `skip`, `unique`, `was`";
    entity("", "#[cribble(skip, max = 2)] title: String") => "max",
      "`max` says nothing of a field that is left out";
    composite("#[cribble(ops = textual)]", "") => "ops",
      "`Money` is a composite, which has no operators `textual`: it has `opaque`, `equal` or `ordered`";
    composite("#[cribble(range(amount))]", "") => "range",
      "a range has two ends: this is written `range(start, end)`";
    composite("#[cribble(range(amount, amount))]", "") => "amount", "`Money`: `range` names `amount` twice";
  }
}

#[test]
fn an_earlier_name_is_nobody_elses() {
  points! {
    entity("", "title: String, #[cribble(was = \"title\")] subject: String") => "\"title\"",
      "`Issue.title` is there twice: an earlier name stands once, and is nobody's name now";
    entity("", "#[cribble(was = \"title\")] title: String") => "\"title\"",
      "`Issue.title` is there twice: an earlier name stands once, and is nobody's name now";
    entity("", "#[cribble(was = \"a\")] title: String, #[cribble(was = r\"a\")] subject: String") => "r\"a\"",
      "`Issue.a` is there twice: an earlier name stands once, and is nobody's name now";
    entity("", "#[cribble(was = \"project\", ref(project = Project))] project_id: i64") => "\"project\"",
      "`Issue.project` is there twice: an earlier name stands once, and is nobody's name now";
    entity("#[cribble(was = \"Ticket\", was = r\"Ticket\")]", "") => "r\"Ticket\"",
      "`Issue.Ticket` is there twice: an earlier name stands once, and is nobody's name now";
    composite("#[cribble(was = \"Money\")]", "") => "\"Money\"",
      "`Money.Money` is there twice: an earlier name stands once, and is nobody's name now";
    // two that have the name now are told first
    entity("", "title: String, #[cribble(name = r\"title\")] subject: String, #[cribble(was = \"title\")] no: i64")
      => "r\"title\"", "`Issue.title` is there twice: write `#[cribble(name = \"..\")]` on one";
  }
}

#[test]
fn an_error_points_at_the_member_that_is_wrong() {
  points! {
    entity("#[cribble(unique(id, titel))]", "title: String") => "titel", "`Issue` has no member `titel`";
    entity("#[cribble(unique(id, title))]", "#[cribble(name = \"title\")] subject: String") => "title",
      "the words name a member by its field, which is `subject`";
    entity("#[cribble(unique(id, id))]", "") => "id", "`Issue`: `unique` names `id` twice";
    entity("#[cribble(unique(id, cache))]", "#[cribble(skip)] cache: String") => "cache",
      "`Issue` has no member `cache`";
    entity("#[cribble(unique(id, a::b))]", "") => "a::b", "this is written `unique(project_id, title)`";
    entity("#[cribble(unique)]", "") => "unique", "this is written `unique(project_id, title)`";
    entity("#[cribble(unique(id, stay.start))]", "") => ".", "this is written `unique(project_id, title)`";
    entity("", "#[cribble(derived(nobody))] title: String") => "nobody", "`Issue` has no member `nobody`";
    entity("", "#[cribble(derived(b))] a: i64, #[cribble(derived(id))] b: i64") => "b",
      "`Issue.a` is derived from `b`, which is derived itself: name what that one follows from";
    entity("", "title: String, #[cribble(name = \"title\")] subject: String") => "\"title\"",
      "`Issue.title` is there twice: write `#[cribble(name = \"..\")]` on one";
    entity("", "kind_of: i64, kindOf: i64") => "kindOf",
      "`Issue`: two of its members and relations would have the constant `KIND_OF`: call one of the fields something else";
    "#[cribble(guarded)] enum Issue { A }".to_owned() => "Issue",
      "an entity is a struct; an enum whose variants hold nothing is a scalar";
    "#[cribble(guarded)] struct Issue(i64);".to_owned() => "Issue",
      "an entity has members, which are fields with names; a type over one other is a scalar";
    "struct Money(i64);".to_owned() => "Money",
      "a composite has members, which are fields with names; a type over one other is a scalar, and derives `cribble::Scalar`";
    "struct Money {}".to_owned() => "Money", "`Money` has no member, and a composite has one at least";
    "struct Money<T> { amount: T }".to_owned() => "T",
      "a row takes no parameter, but for the one that `allocator = A` names: its constants stand once";
  }
}

#[test]
fn an_error_points_at_the_layer_that_is_wrong() {
  points! {
    entity("", "#[cribble(list)] tags: Vec<Tag>") => "list", "this is written `list(as = path::to::Codec)`";
    entity("", "#[cribble(list())] tags: Vec<Tag>") => "list", "this is written `list(as = path::to::Codec)`";
    entity("", "#[cribble(list(Codec))] tags: Vec<Tag>") => "Codec",
      "one word for the next layer stands here: `list(as = path::to::Codec)`";
    entity("", "#[cribble(nullable(bytes, as = Codec))] tags: Vec<Tag>") => "as",
      "one word for the next layer stands here: `nullable(as = path::to::Codec)`";
    entity("", "#[cribble(list(as = Codec), bytes)] tags: Vec<Tag>") => "bytes",
      "one word stands for the outermost layer, and those further in stand in its parentheses: `nullable(list(as = Codec))`";
    entity("", "#[cribble(list(set(bytes)))] tags: Vec<Tag>") => "list",
      "`Issue.tags`: there are no operators on a collection of collections, or on a null in a null: `#[cribble(skip)]` leaves the field out";
    entity("", "#[cribble(set(nullable(list(bytes))))] tags: Vec<Tag>") => "set",
      "`Issue.tags`: there are no operators on a collection of collections, or on a null in a null: `#[cribble(skip)]` leaves the field out";
    entity("", "#[cribble(nullable(nullable(bytes)))] tag: Tag") => "nullable",
      "`Issue.tag`: there are no operators on a collection of collections, or on a null in a null: `#[cribble(skip)]` leaves the field out";
    "#[cribble(unguarded)] struct Issue { #[cribble(key, nullable(as = Code))] id: Option<Code> }".to_owned()
      => "id", "`Issue.id` is a part of the key, and may be null";
  }
}

#[test]
fn an_error_points_at_the_relation_that_is_wrong() {
  points! {
    entity("", "#[cribble(ref(Project))] project_id: i64") => "Project", "this is written `ref(project = Project)`";
    entity("", "#[cribble(ref(project = Project, by(project_id)))] project_id: i64") => "by",
      "this is written `ref(project = Project)`";
    entity("", "#[cribble(ref(project = Project, open, restricted))] project_id: i64") => "restricted",
      "`open` or `restricted` stands last, and once";
    entity("#[cribble(ref(parent = Issue))]", "") => "ref",
      "the members that hold the key are named: `ref(parent = Issue, by(project_id, parent_no))`";
    entity("#[cribble(ref(parent = Issue, by(id, nobody)))]", "") => "nobody", "`Issue` has no member `nobody`";
    entity("#[cribble(ref(parent = Issue, by(id, no, id)))]", "no: i64") => "id", "`Issue`: `ref` names `id` twice";
    entity("#[cribble(ref(parent = Issue, open, by(id)))]", "") => "by",
      "`open` or `restricted` stands last, and once";
    entity("#[cribble(backref(comments = Comment))]", "") => "Comment",
      "the reference that is read backward is named, on the type that holds it: `backref(comments = Comment::ISSUE)`";
    entity("#[cribble(backref(comments = Comment::ISSUE, one, one))]", "") => "one", "`one` is said twice";
    entity("#[cribble(backref(one(desk = Desk::OWNER), open, one))]", "") => "one",
      "`open` or `restricted` stands last, and once";
    entity("#[cribble(backref(one(desk = Desk::OWNER), one))]", "") => "one",
      "`one` is said twice, around the relation and behind it: say it at one of the two";
    entity("#[cribble(backref(one(desk = Desk::OWNER, open)))]", "") => "open",
      "`one(..)` holds a name and a reference alone, and the other words stand behind it: `backref(one(desk = Desk::OWNER), open)`";
    entity("#[cribble(backref(one(Desk::OWNER)))]", "") => "Desk::OWNER",
      "this is written `backref(one(desk = Desk::OWNER))`";
    entity("#[cribble(backref(one()))]", "") => "one", "this is written `backref(one(desk = Desk::OWNER))`";
    entity("#[cribble(backref(one(desk = Desk)))]", "") => "Desk",
      "the reference that is read backward is named, on the type that holds it: `backref(comments = Comment::ISSUE)`";
    entity("#[cribble(join(one(beside = Comment), on(id = id)))]", "") => "one",
      "this is written `join(beside = Comment, on(project_id = project_id))`";
    composite("#[cribble(backref(comments = Comment::MONEY))]", "") => "backref",
      "`backref` stands on an entity; on a composite stand `allocator`, `closed`, `context`, `crate`, `fields`, `filter`, `join`, `name`, `ops`, `range`, `ref`, `was`";
    entity("#[cribble(join(beside = Comment))]", "") => "join",
      "the members that are equal are named: `join(beside = Comment, on(project_id = project_id))`";
    entity("#[cribble(join(beside = Comment, on(id)))]", "") => "id",
      "this is written `on(project_id = project_id)`";
    entity("#[cribble(join(beside = Comment, on(nobody = issue_id)))]", "") => "nobody",
      "`Issue` has no member `nobody`";
    entity("", "project: i64, #[cribble(ref(project = Project))] project_id: i64") => "project",
      "`Issue.project` is there twice: give the relation another name";
    entity("", "parent_no: i64, #[cribble(ref(parentNo = Issue))] parent: i64") => "parentNo",
      "`Issue`: two of its members and relations would have the constant `PARENT_NO`: give the relation another name";
    entity("#[cribble(ref(far = Far, by(a, b, c, d, e, f, g, h, id)))]", "a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8") => "far",
      "`Issue.far`: this relation has 1 to 8 pairs, and here are 9";
  }
}

#[test]
fn every_error_of_a_type_is_told_at_once() {
  let all = told(
    "#[cribble(gaurded)] struct Issue { #[cribble(primary)] id: i64, #[cribble(list)] tags: Vec<Tag> }"
      .into(),
  );
  let at: Vec<&str> = all.iter().map(|e| &*e.0).collect();
  assert_eq!(at, ["gaurded", "primary", "list"]);
}

/// The options of a derive: the constants stand on the type.
fn on_the_type() -> Options {
  Options::new().with_constants(Place::OnType)
}

#[test]
fn a_model_gives_the_items_of_the_derive() {
  let options = on_the_type();
  let same =
    |derived: TokenStream, model: &Model, options: &Options, expected_diffs: &[(&str, &str)]| {
      let model = members(model, options).unwrap();
      holds_items(&model, "::cribble");
      let mut from_model = TokenStream::from(model).to_string();
      for (model_only, derived_form) in expected_diffs {
        assert!(
          from_model.contains(model_only),
          "expected model output to contain {model_only:?}\n{from_model}"
        );
        from_model = from_model.replace(model_only, derived_form);
      }
      assert_eq!(derived.to_string(), from_model);
    };
  let issue = Model::entity("Issue", "", &["project_id", "no"], Guarding::Guarded)
    .with_was(vec!["Ticket".into()])
    .with_revision(3)
    .with_closed(true)
    .with_unique(vec![
      vec!["slug".into()],
      vec!["project_id".into(), "title".into()],
    ])
    .with_members(vec![
      Member::new("project_id", "i64"),
      Member::new("no", "i64"),
      Member::new("parent_no", "Option < i64 >"),
      Member::new("title", "String")
        .with_access(Access::Field("subject".into()))
        .with_doc("What it is about.\nIn one line.")
        .with_was(vec!["name".into(), "headline".into()])
        .with_policy(PolicyWord::Open)
        .with_max(200),
      Member::new("slug", "String").with_derived(vec!["title".into()]),
      Member::new("hash", "Option < Vec < u8 > >")
        .with_words(Words::Nullable(Box::new(Words::Bytes)))
        .with_policy(PolicyWord::Restricted)
        .with_nulls(NullPlace::First)
        .with_client_nulls(true),
      Member::new("codes", "Vec < Code >")
        .with_words(Words::List(Box::new(Words::As("codec :: Code".into())))),
      Member::new("digest", "Option < u64 >").with_all_bits(true),
    ])
    .with_relations(vec![
      Relation::new(
        "project",
        "Project",
        "Project",
        Tie::Reference(ReferenceTie::new(vec!["project_id".into()])),
      )
      .with_policy(PolicyWord::Open),
      Relation::new(
        "parent",
        "Issue",
        "Issue",
        Tie::Reference(ReferenceTie::new(vec![
          "project_id".into(),
          "parent_no".into(),
        ])),
      ),
      Relation::new(
        "parts",
        "Issue",
        "Issue",
        Tie::Back(BackTie::new("Issue :: PARENT")),
      ),
      Relation::new(
        "desk",
        "Desk",
        "Desk",
        Tie::Back(BackTie::new("DeskFields :: ISSUE").with_one(true)),
      ),
      Relation::new(
        "beside",
        "Comment",
        "Comment",
        Tie::Join(
          JoinTie::new(vec![
            Pair::new("project_id", "< Comment > :: PROJECT_ID"),
            Pair::new("no", "Comment :: ISSUE_NO"),
          ])
          .with_one(true),
        ),
      ),
    ]);
  same(
    entity_of(
      "#[cribble(guarded, key(project_id, no), was = \"Ticket\", revision = 3, closed)]
      #[cribble(unique(project_id, subject), ref(parent = Issue, by(project_id, parent_no)))]
      #[cribble(backref(parts = Issue::PARENT), backref(desk = Desk, by(DeskFields::ISSUE), one))]
      #[cribble(join(beside = Comment, one, on(project_id = project_id, no = Comment::ISSUE_NO)))]
      pub struct Issue {
        #[cribble(ref(project = Project, open))]
        project_id: i64,
        no: i64,
        parent_no: Option<i64>,
        /// What it is about.
        /// In one line.
        #[cribble(name = \"title\", was = \"name\", was = \"headline\", open, max = 200)]
        subject: String,
        #[cribble(unique, derived(subject))]
        slug: String,
        #[cribble(nullable(bytes), restricted, nulls = first, client_nulls)]
        hash: Option<Vec<u8>>,
        #[cribble(list(as = codec::Code))]
        codes: Vec<Code>,
        #[cribble(all_bits)]
        digest: Option<u64>,
        #[cribble(skip)]
        open_in: Editor,
      }",
    ),
    &issue,
    &options,
    &[
      (
        ":: cribble :: __private :: Link < Issue , Project , :: cribble :: __private :: One >",
        ":: cribble :: __private :: LinkBy < Issue , Project , i64 >",
      ),
      ("natural :: < i64 >", "natural"),
      ("natural_each :: < i64 >", "natural_each"),
      ("natural :: < Option < i64 > >", "natural"),
      ("natural_each :: < Option < i64 > >", "natural_each"),
      ("natural :: < String >", "natural"),
      ("natural_each :: < String >", "natural_each"),
      ("natural :: < Option < u64 > >", "natural"),
      ("natural_each :: < Option < u64 > >", "natural_each"),
    ],
  );
  let stay = Model::composite("Stay", "", Ops::Ordered)
    .with_rust("Booked")
    .with_guarding(Guarding::Inside("Viewer".into()))
    .with_allocator(AllocatorParam::new("A", "Global"))
    .with_members(vec![
      Member::new("start", "i64"),
      Member::new("end", "i64"),
      Member::new("note", "Text < A >"),
    ])
    .with_range("start", "end");
  same(
    testing::items(
      derive_composite,
      "#[cribble(name = \"Stay\", ops = ordered, context = Viewer, range(start, end), allocator = A)]
      pub struct Booked<A: ::core::alloc::Allocator = Global> { start: i64, end: i64, note: Text<A> }",
    )
    .unwrap(),
    &stay,
    &options,
    &[
      ("natural :: < i64 >", "natural"),
      ("natural_each :: < i64 >", "natural_each"),
      ("natural :: < Text < A > >", "natural"),
      ("natural_each :: < Text < A > >", "natural_each"),
    ],
  );
  // constants of their own type, by both ways
  let tag = Model::entity("Tag", "", &["id"], Guarding::Unguarded)
    .with_members(vec![Member::new("id", "i64")]);
  same(
    entity_of("#[cribble(unguarded, fields)] pub struct Tag { #[cribble(key)] id: i64 }"),
    &tag,
    &Options::new(),
    &[
      ("natural :: < i64 >", "natural"),
      ("natural_each :: < i64 >", "natural_each"),
    ],
  );
}

#[test]
fn a_constant_is_as_visible_as_its_type() {
  for vis in ["", "pub ", "pub (crate) "] {
    let source = "struct Tag { #[cribble(key)] pub id: i64 }";
    let text = entity_of(&format!("#[cribble(unguarded)] {vis}{source}")).to_string();
    assert!(text.contains(&format!("] {vis}const ID :")), "{text}");
  }
}

#[test]
fn one_says_the_same_around_a_reference_and_behind_it() {
  let of = |way: &str| {
    let source = "struct User { #[cribble(key)] id: i64 }";
    entity_of(&format!("#[cribble(unguarded, backref({way}))] {source}")).to_string()
  };
  for (behind, around) in [
    ("desk = Desk::OWNER, one", "one(desk = Desk::OWNER)"),
    (
      "desk = Desk::OWNER, one, open",
      "one(desk = Desk::OWNER), open",
    ),
    (
      "desk = Desk, by(DeskFields::OWNER), one",
      "one(desk = Desk), by(DeskFields::OWNER)",
    ),
    (
      "seat = Room::SEAT.to(Seat::OF), one",
      "one(seat = Room::SEAT.to(Seat::OF))",
    ),
  ] {
    let text = of(behind);
    assert!(text.contains(". back_to_one (0"), "{text}");
    assert_eq!(text, of(around));
  }
  // a relation may be called so
  assert!(of("one = Desk::OWNER").contains(". back (0 , \"one\")"));
  assert!(of("one(one = Desk::OWNER)").contains(". back_to_one (0 , \"one\")"));
}

#[test]
fn a_reference_through_a_composite_leads_to_its_holder() {
  let text = entity_of(
    "#[cribble(unguarded, backref(residents = User::HOME.to(Place::COUNTRY)))]
    struct Country { #[cribble(key)] id: i64 }",
  );
  let text = text.to_string();
  assert!(
    text.contains("Link < Country , User , :: cribble :: __private :: Many >"),
    "{text}"
  );
  assert!(
    text.contains("User :: HOME . to (Place :: COUNTRY) . back (0 , \"residents\")"),
    "{text}"
  );
}

#[test]
fn a_generator_says_where_cribble_and_the_type_are() {
  let options = Options::new()
    .with_cribble("crate::kept::cribble")
    .with_private(true);
  let label = Relation::new(
    "labels",
    "Label",
    "crate::rows::Label",
    Tie::References(ReferencesTie::new("label_ids")),
  );
  let title =
    Member::new("title", "String").with_access(Access::Methods(MethodsAccess::new("named")));
  let model = Model::entity("Issue", "crate::rows", &["id"], Guarding::Unguarded)
    .with_rust("Row")
    .with_members(vec![
      Member::new("id", "i64"),
      title,
      Member::new("label_ids", "Vec<i64>"),
    ])
    .with_relations(vec![label]);
  let items = members(&model, &options).unwrap();
  holds_items(&items, "crate::kept::cribble");
  assert_eq!(items.types(), ["IssueFields"]);
  assert_eq!(items.constants(), ["ID", "NAMED", "LABEL_IDS", "LABELS"]);
  let text = TokenStream::from(items).to_string();
  for part in [
    "pub (crate) enum IssueFields { }",
    "impl IssueFields {",
    "pub (crate) const NAMED :",
    // both methods and fields from a model are held to the type that the model says
    "natural :: < String > (self . named ())",
    "natural_each :: < String > (self . named () , __f)",
    "natural :: < i64 > (& self . id)",
    "Link < crate :: rows :: Row , crate :: rows :: Label , crate :: kept :: cribble :: __private :: Many >",
    "held (0 , \"labels\" , IssueFields :: LABEL_IDS)",
    "for crate :: rows :: Row {",
  ] {
    assert!(text.contains(part), "{part}\n{text}");
  }
}

#[test]
fn a_text_that_is_no_rust_is_told_and_never_written() {
  let options = on_the_type();
  let id = || Member::new("id", "i64");
  let model = |more: Member| {
    Model::entity("Issue", "", &["id"], Guarding::Unguarded).with_members(vec![id(), more])
  };
  let why = |model: &Model| members(model, &options).unwrap_err().to_string();
  assert_eq!(
    why(&model(Member::new("title", "Vec<"))),
    "`Issue`: \"Vec<\" is not a type in Rust"
  );
  assert_eq!(
    why(&model(Member::new("sub-title", "String"))),
    "`Issue`: \"sub-title\" is not the name of a field in Rust"
  );
  let read = Member::new("title", "String").with_access(Access::Methods(MethodsAccess::new("a b")));
  assert_eq!(
    why(&model(read)),
    "`Issue`: \"a b\" is not the name of a method in Rust"
  );
  let words = Member::new("title", "Code").with_words(Words::As("1".into()));
  assert_eq!(why(&model(words)), "`Issue`: \"1\" is not a type in Rust");
  let tie = Tie::Back(BackTie::new("Comment::("));
  let back = Relation::new("comments", "Comment", "Comment", tie);
  assert_eq!(
    why(&model(Member::new("title", "String")).with_relations(vec![back])),
    "`Issue`: \"Comment::(\" is not a constant in Rust"
  );
  assert_eq!(
    why(&Model::composite("Money", "", Ops::Opaque)),
    "`Money` has no member, and a composite has one at least"
  );
}

#[test]
fn duplicate_unique_points_at_second_unique() {
  let dup = told(
    "#[cribble(unguarded, unique(email), unique(email))] struct User { #[cribble(key)] id: i64, email: String }"
      .into(),
  );
  assert_eq!(dup.len(), 1);
  assert_eq!(dup[0].0, "unique");
  assert!(
    dup[0].1.contains("`unique(email)` is there twice"),
    "{dup:?}"
  );

  let mixed = told(
    "#[cribble(unguarded, unique(email))] struct User { #[cribble(key)] id: i64, #[cribble(unique)] email: String }"
      .into(),
  );
  assert_eq!(mixed.len(), 1);
  assert_eq!(mixed[0].0, "unique");
  assert!(
    mixed[0].1.contains("`unique(email)` is there twice"),
    "{mixed:?}"
  );

  let swapped = entity_of(
    "#[cribble(unguarded, unique(a, b), unique(b, a))] struct Pair { #[cribble(key)] id: i64, a: i64, b: i64 }",
  );
  assert!(!swapped.is_empty());
}

#[test]
fn const_self_fn_ptr_and_unsized_allocator_codegen() {
  let plain = entity_of(
    "#[cribble(unguarded, fields)]
    struct Packet where fn(&Self): Copy {
      #[cribble(key)] id: i64,
      #[cribble(bytes)] payload: [u8; Self::WIDTH],
      digest: Digest<{ Self::WIDTH }>,
    }",
  )
  .to_string();
  assert!(plain.contains("[u8 ; Packet :: WIDTH]"), "{plain}");
  assert!(plain.contains("Digest < { Packet :: WIDTH } >"), "{plain}");
  assert!(plain.contains("fn (& Packet) : Copy"), "{plain}");

  let generic = entity_of(
    "#[cribble(unguarded, fields, allocator = A)]
    struct GenericPacket<A: Allocator + ?Sized = Global> where fn(&Self): Copy {
      #[cribble(key)] id: i64,
      #[cribble(bytes)] payload: [u8; Self::WIDTH],
      digest: Digest<{ Self::WIDTH }>,
      #[cribble(skip)] alloc: PhantomData<A>,
    }",
  )
  .to_string();
  assert!(
    generic.contains("[u8 ; < GenericPacket < A > > :: WIDTH]"),
    "{generic}"
  );
  assert!(
    generic.contains("Digest < { < GenericPacket < A > > :: WIDTH } >"),
    "{generic}"
  );
  assert!(
    generic.contains("fn (& GenericPacket < A >) : Copy"),
    "{generic}"
  );
  assert!(
    generic.contains(":: core :: alloc :: Allocator + ? :: core :: marker :: Sized"),
    "{generic}"
  );
}

#[test]
fn filter_word_writes_filterable_for_every_memory() {
  let plain = entity_of(
    "#[cribble(unguarded, filter = IssueFilter)] struct Issue { #[cribble(key)] id: i64 }",
  )
  .to_string();
  assert!(
    plain.contains(
      "impl < __M : :: core :: alloc :: Allocator > :: cribble :: __private :: Filterable < __M > for Issue { type Filter = IssueFilter ; }"
    ),
    "{plain}"
  );

  let alloc_composite = testing::items(
    derive_composite,
    "#[cribble(filter = PlaceFilter<_>)] struct Place { city: String }",
  )
  .unwrap()
  .to_string();
  assert!(
    alloc_composite.contains(
      "impl < __M : :: core :: alloc :: Allocator > :: cribble :: __private :: Filterable < __M > for Place { type Filter = PlaceFilter < __M > ; }"
    ),
    "{alloc_composite}"
  );

  let avoids = testing::items(
    derive_composite,
    "#[cribble(filter = __M<_>)] struct Place { city: String }",
  )
  .unwrap()
  .to_string();
  assert!(
    avoids.contains(
      "impl < __M0 : :: core :: alloc :: Allocator > :: cribble :: __private :: Filterable < __M0 > for Place { type Filter = __M < __M0 > ; }"
    ),
    "{avoids}"
  );

  // Raw identifier `r#__M` and crate path containing `__M`
  let avoids_raw_and_crate = testing::items(
    derive_composite,
    "#[cribble(crate = __M::cribble, filter = PlaceFilter<r#__M, _>)] struct Place { city: String }",
  )
  .unwrap()
  .to_string();
  assert!(
    avoids_raw_and_crate.contains(
      "impl < __M0 : :: core :: alloc :: Allocator > __M :: cribble :: __private :: Filterable < __M0 > for Place { type Filter = PlaceFilter < r#__M , __M0 > ; }"
    ),
    "{avoids_raw_and_crate}"
  );

  let scalar_err = testing::told(
    crate::derive_scalar,
    "#[cribble(filter = StateFilter)] enum State { Todo }",
  );
  assert_eq!(scalar_err.len(), 1);
  assert_eq!(scalar_err[0].0, "filter");
  assert!(
    scalar_err[0]
      .1
      .contains("`filter` stands on an entity or a composite"),
    "{scalar_err:?}"
  );

  let with_order =
    entity_of("#[cribble(unguarded, order = IssueOrder)] struct Issue { #[cribble(key)] id: i64 }")
      .to_string();
  assert!(
    with_order
      .contains("impl :: cribble :: __private :: Sortable for Issue { type Order = IssueOrder ; }"),
    "{with_order}"
  );

  let composite_err = testing::told(
    derive_composite,
    "#[cribble(order = PlaceOrder)] struct Place { city: String }",
  );
  assert_eq!(composite_err.len(), 1);
  assert_eq!(composite_err[0].0, "order");
  assert!(
    composite_err[0].1.contains("`order` stands on an entity"),
    "{composite_err:?}"
  );
}
