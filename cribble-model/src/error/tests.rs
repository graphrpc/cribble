use super::*;

#[test]
fn a_model_error_says_its_variant() {
  let err = ModelError::EmptyUnique(EmptyUniqueError::new(String::from("Issue")));
  assert!(err.is_empty_unique() && !err.is_no_value());
  assert_eq!(err.clone().unwrap_empty_unique().definition(), "Issue");
  assert_eq!(err.clone().try_unwrap_no_value(), Err(err));
}
