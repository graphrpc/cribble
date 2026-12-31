//! A mapping and a value for SQL of your own, as a service writes them: what belongs to another
//! entity, or to another member's type, does not compile.
//!
//! case_a_table_of_another_entity: E0308, "mismatched types", at "Issue::TITLE, "x""
//! case_a_text_for_an_enum: E0277, "Option<&State>: From<&str>", at ""done");"
//! case_a_path_through_a_reference: E0277, "no member of", at "Issue::PROJECT.then(Project::NAME)"
//! case_a_collection: E0277, "cannot be borrowed for", at "Issue::TAGS, "x""
//! case_a_reference_to_an_option: E0283, "annotations needed", at "encode(ISSUES, Issue::TITLE"
//! case_a_form_through_a_reference: E0277, "names no member", at "Issue::PROJECT.then(Project::ID)"
//! case_a_form_of_a_composite: E0277, "Scalar", at "Issue::HOME, Storage"
//! case_a_form_of_a_collection: E0277, "Scalar", at "Issue::TAGS, Storage"
//! case_a_relation_to_another_entity: E0308, "mismatched types", at "COMMENTS); // another entity"
//! case_like_another_entity: E0308, "mismatched types", at "PROJECTS); // like"
//! case_a_member_of_another_element: E0308, "mismatched types", at "Phone::NUMBER, "no""
//! case_an_index_of_another_element: E0308, "mismatched types", at "Phone::NUMBER)))"
//! case_an_index_of_another_entity: E0308, "mismatched types", at "Comment::BODY)); // index"
#![cfg(any(feature = "std", feature = "alloc"))]
#![allow(unexpected_cfgs, dead_code)]

use cribble_sql::{Elements, Index, Name, Param, Sqlite, Storage, Table, Tables};

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct ProjectId(u64);

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
enum State {
  Todo,
  Done,
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Project {
  #[cribble(key)]
  id: ProjectId,
  name: String,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, key(project_id, no))]
struct Issue {
  #[cribble(ref(project = Project))]
  project_id: ProjectId,
  no: i64,
  title: Option<String>,
  state: State,
  tags: Vec<String>,
  phones: Vec<Phone>,
  home: Option<Home>,
}

#[derive(cribble::Composite)]
struct Phone {
  kind: Option<String>,
  number: String,
}

#[derive(cribble::Composite)]
struct Home {
  city: Option<String>,
  #[cribble(ref(country = Project))]
  country_id: Option<ProjectId>,
}

#[derive(cribble::Entity)]
#[cribble(unguarded, ref(issue = Issue, by(project_id, issue_no)))]
struct Comment {
  #[cribble(key)]
  id: i64,
  project_id: ProjectId,
  issue_no: i64,
  body: String,
}

const ISSUES: Name<Issue> = Name::new("issue");
const OPEN: Name<Issue> = Name::new("open_issue");
const PROJECTS: Name<Project> = Name::new("project");
const COMMENTS: Name<Comment> = Name::qualified("talk", "comment");

/// Each word of a mapping that a service may need, and each way to give a value.
#[test]
fn a_service() {
  let tags = Elements::new()
    .table("tag")
    .parent(["project", "issue"])
    .column(Issue::TAGS.item(), "tag")
    .index(Index::on(Issue::TAGS.item()));
  let phones = Elements::new()
    .position("place")
    .column(Phone::NUMBER, "no")
    .index(Index::on(Phone::NUMBER).and(Phone::KIND));
  let issues = Table::new(ISSUES)
    .column(Issue::HOME.then(Home::CITY), "city")
    .stored(Issue::PROJECT_ID, Storage::unsigned(64))
    .null_when_empty(Issue::HOME)
    .values_checked(Issue::STATE)
    .unchecked(Issue::PROJECT_ID)
    .elements(Issue::TAGS, tags)
    .elements(Issue::PHONES, phones)
    .lacks(Issue::HOME.to(Home::COUNTRY))
    .enforced(Issue::PROJECT)
    .index(
      Index::on(Issue::PROJECT_ID)
        .and(Issue::STATE)
        .by([Issue::NO.desc()]),
    )
    .large();
  let open = Table::view(OPEN).like(ISSUES).lacks(Issue::HOME);
  let comments = Table::new(COMMENTS)
    .stored(Comment::PROJECT_ID, Storage::unsigned(64))
    .reads(Comment::ISSUE, ISSUES)
    .unindexed(Comment::ISSUE);
  let tables = Tables::builder(Sqlite)
    .with(issues)
    .with(open)
    .with(comments)
    .with(Table::new(PROJECTS).stored(Project::ID, Storage::unsigned(64)))
    .build();
  let tables = tables.unwrap_or_else(|faults| panic!("{faults}"));

  let title = Some(String::from("a title"));
  let made = [
    tables.encode(ISSUES, Issue::TITLE, "a title"),
    tables.encode(OPEN, Issue::TITLE, title.as_ref()),
    tables.encode(OPEN, Issue::TITLE, title.as_deref()),
    tables.encode_element(ISSUES, Issue::TAGS, Issue::TAGS.item(), "a title"),
    tables.encode_element(ISSUES, Issue::PHONES, Phone::NUMBER, "a title"),
  ];
  for made in made {
    assert_eq!(made.unwrap().param(), Param::Text("a title"));
  }
  let id = tables.encode(COMMENTS, Comment::PROJECT_ID, &ProjectId(1 << 63));
  let id = id.unwrap();
  assert_eq!(id.param(), Param::Bytes(&[0x80, 0, 0, 0, 0, 0, 0, 0]));
}

#[cfg(any(
  case_a_table_of_another_entity,
  case_a_text_for_an_enum,
  case_a_path_through_a_reference,
  case_a_collection,
  case_a_reference_to_an_option
))]
fn values(tables: &Tables<Sqlite>, title: Option<String>) {
  #[cfg(case_a_table_of_another_entity)]
  let _ = tables.encode(PROJECTS, Issue::TITLE, "x");
  #[cfg(case_a_text_for_an_enum)]
  let _ = tables.encode(ISSUES, Issue::STATE, "done");
  #[cfg(case_a_path_through_a_reference)]
  let _ = tables.encode(ISSUES, Issue::PROJECT.then(Project::NAME), "x");
  #[cfg(case_a_collection)]
  let _ = tables.encode(ISSUES, Issue::TAGS, "x");
  #[cfg(case_a_reference_to_an_option)]
  let _ = tables.encode(ISSUES, Issue::TITLE, &title);
}

fn words() {
  let issues = || Table::new(ISSUES);
  #[cfg(case_a_form_through_a_reference)]
  let _ = issues().stored(Issue::PROJECT.then(Project::ID), Storage::I64);
  #[cfg(case_a_form_of_a_composite)]
  let _ = issues().stored(Issue::HOME, Storage::I64);
  #[cfg(case_a_form_of_a_collection)]
  let _ = issues().stored(Issue::TAGS, Storage::I64);
  #[cfg(case_a_relation_to_another_entity)]
  let _ = issues().reads(Issue::PROJECT, COMMENTS); // another entity
  #[cfg(case_like_another_entity)]
  let _ = issues().like(PROJECTS); // like
  #[cfg(case_a_member_of_another_element)]
  let _ = issues().elements(Issue::TAGS, Elements::new().column(Phone::NUMBER, "no"));
  #[cfg(case_an_index_of_another_element)]
  let _ = issues().elements(Issue::TAGS, Elements::new().index(Index::on(Phone::NUMBER)));
  #[cfg(case_an_index_of_another_entity)]
  let _ = issues().index(Index::on(Comment::BODY)); // index
  let _ = issues();
}
