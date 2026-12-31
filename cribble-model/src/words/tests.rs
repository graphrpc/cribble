use super::*;

#[test]
fn a_name_is_not_empty_and_has_no_control_character() {
  let mut b = [0; 8];
  for c in '\0'..=char::MAX {
    // alone, and behind another
    b[0] = b'a';
    let n = c.encode_utf8(&mut b[1..]).len();
    let text = core::str::from_utf8(&b[..=n]).unwrap();
    assert_eq!(is_name(&text[1..]), !c.is_control(), "{c:?}");
    assert_eq!(is_name(text), !c.is_control(), "a{c:?}");
  }
  const { assert!(is_name("é") && !is_name("") && !is_name("a\u{85}b")) }
}

#[test]
fn a_sort_says_its_variant() {
  let entity = Sort::Entity(EntitySort::new(2));
  let composite = Sort::Composite(CompositeSort::new());
  assert!(entity.is_entity() && !entity.is_composite() && composite.is_composite());
  assert_eq!(entity.unwrap_entity().key_parts(), 2);
  assert_eq!(composite.try_unwrap_entity(), Err(composite));
  assert!(!composite.unwrap_composite().operand());
  assert_eq!(entity.try_unwrap_composite(), Err(entity));
}
