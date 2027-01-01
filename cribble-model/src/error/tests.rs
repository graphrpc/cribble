use super::*;

#[test]
fn a_model_error_says_its_variant() {
  let err = ModelError::EmptyUnique(EmptyUniqueError::new(String::from("Issue")));
  assert!(err.is_empty_unique() && !err.is_no_value());
  assert_eq!(err.clone().unwrap_empty_unique().definition(), "Issue");
  assert_eq!(err.clone().try_unwrap_no_value(), Err(err));

  let dup = ModelError::SameUnique(SameUniqueError::new(
    String::from("Issue"),
    std::vec![String::from("a"), String::from("b")],
  ));
  assert!(dup.is_same_unique());
  assert_eq!(
    std::format!("{dup}"),
    "`Issue`: `unique(a, b)` is there twice"
  );

  let clash = ModelError::SameField(SameFieldError::new(
    String::from("Issue"),
    String::from("IssueFilter"),
    String::from("not"),
    String::from("group `not`"),
    String::from("member `not`"),
    "write `name = \"..\"` on the member",
  ));
  assert!(clash.is_same_field());
  assert_eq!(
    std::format!("{clash}"),
    "`Issue` (`IssueFilter`): group `not` and member `not` both have the name `not`: write `name = \"..\"` on the member"
  );
}
