use super::*;
use crate::path::Hop;

#[test]
fn a_subject_says_its_variant() {
  let member = Subject::Member(Steps::one(Hop::Member(1)));
  let key = Subject::Key(3);
  assert!(member.is_member() && !member.is_count());
  assert!(key.is_key() && Subject::Count.is_count());
  assert_eq!(member.unwrap_member(), Steps::one(Hop::Member(1)));
  assert_eq!(Subject::Count.try_unwrap_member(), Err(Subject::Count));
  assert_eq!(key.unwrap_key(), 3);
  assert_eq!(member.try_unwrap_key(), Err(member));
}
