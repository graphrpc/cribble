//! The model as another crate's generator uses it.
//!
//! case_a_member_by_a_literal: E0451
//! case_options_by_a_literal: E0451
//! case_filter_model_by_a_literal: E0451
//! case_filter_field_by_a_literal: E0451
//! case_order_model_by_a_literal: E0451
//! case_order_variant_by_a_literal: E0451
//! case_order_field_by_a_literal: E0451
//! case_order_step_by_a_literal: E0451
//! case_sort_by_by_a_literal: E0451
//! case_every_sort_is_known: E0004
//! case_every_reason_is_known: E0004
//! case_every_filter_field_kind_is_known: E0004
#![cfg(any(feature = "std", feature = "alloc"))]
#![allow(unexpected_cfgs, dead_code)]

use cribble_model::*;

fn sort(s: Sort) -> &'static str {
  match s {
    Sort::Entity(_) => "rows",
    Sort::Composite(_) => "a value",
    #[cfg(not(case_every_sort_is_known))]
    _ => "a later sort",
  }
}

fn why(e: &ModelError) -> bool {
  match e {
    ModelError::Twice(_) => true,
    #[cfg(not(case_every_reason_is_known))]
    _ => false,
  }
}

fn kind(k: &FilterFieldKind) -> &'static str {
  match k {
    FilterFieldKind::Group => "group",
    FilterFieldKind::Operator => "operator",
    FilterFieldKind::Member(_) => "member",
    FilterFieldKind::Relation(_) => "relation",
    #[cfg(not(case_every_filter_field_kind_is_known))]
    _ => "a later field kind",
  }
}

#[cfg(case_filter_model_by_a_literal)]
fn literal(m: FilterModel) -> FilterModel {
  FilterModel {
    name: String::new(),
    ..m
  }
}

#[cfg(case_filter_field_by_a_literal)]
fn literal(f: FilterField) -> FilterField {
  FilterField {
    rust: String::new(),
    ..f
  }
}

#[cfg(case_order_model_by_a_literal)]
fn literal(m: OrderModel) -> OrderModel {
  OrderModel {
    name: String::new(),
    ..m
  }
}

#[cfg(case_order_variant_by_a_literal)]
fn literal(v: OrderVariant) -> OrderVariant {
  OrderVariant {
    rust: String::new(),
    ..v
  }
}

#[cfg(case_order_field_by_a_literal)]
fn literal(f: OrderField) -> OrderField {
  OrderField {
    rust: String::new(),
    ..f
  }
}

#[cfg(case_order_step_by_a_literal)]
fn literal(s: OrderStep) -> OrderStep {
  OrderStep {
    on: String::new(),
    ..s
  }
}

#[cfg(case_sort_by_by_a_literal)]
fn literal(s: SortBy) -> SortBy {
  SortBy {
    steps: Vec::new(),
    ..s
  }
}

#[cfg(case_a_member_by_a_literal)]
fn literal(m: Member) -> Member {
  Member { max: Some(1), ..m }
}

#[cfg(case_options_by_a_literal)]
fn literal() -> Options {
  Options {
    private: true,
    ..Default::default()
  }
}

#[test]
fn a_generator_makes_a_model_and_asks_for_its_names() {
  let title = Member::new("title", "::std::string::String")
    .with_max(200)
    .with_asked(AskedAs::new("String", Shape::One(Ops::Textual)));
  let issue = Model::entity("Issue", "crate::rows", &["id"], Guarding::Guarded)
    .with_member(Member::new("id", "i64"))
    .with_member(title);
  assert_eq!(
    (issue.check(), issue.path(), sort(issue.definition().sort())),
    (Ok(()), "crate::rows::Issue".into(), "rows")
  );
  let options = Options::new().with_rename("Issue", Role::Filter, "FindIssues");
  let names = names(issue.definition(), &options);
  assert_eq!(
    (names.filter(), names.get(Role::Order), names.get(Role::Key)),
    (Some("FindIssues"), Some("IssueOrder"), None)
  );
  let Pick::Shared(shared) = pick(&issue.members()[1], &options) else {
    panic!("a text takes a shipped input");
  };
  assert_eq!(
    (shared.of(), shared.args()),
    ("Textual", &[Pick::Scalar("String".into())][..])
  );
  assert_eq!(key_type(&issue, &options).as_deref(), Some("i64"));
  let filter = filter_model(&issue, &options).unwrap().unwrap();
  assert_eq!(filter.name(), "FindIssues");
  assert_eq!(kind(filter.fields()[0].kind()), "group");
  assert_eq!(kind(filter.fields()[3].kind()), "member");
  assert_eq!(filter.skipped().len(), 1);
  let order = order_model(&issue, &options, []).unwrap().unwrap();
  assert_eq!(order.name(), "IssueOrder");
  assert_eq!(order.variants().len(), 1);
  assert_eq!(order.variants()[0].name(), "title");
  assert_eq!(order.variants()[0].rust(), "Title");
  assert_eq!(order.fields().len(), 3);
  let issue = issue.with_member(Member::new("title", "i64"));
  assert!(why(&issue.check().unwrap_err()));
}
