use super::*;
use std::format;

#[test]
fn write_error_views_and_messages() {
  let all = [
    WriteError::Scale,
    WriteError::Digits,
    WriteError::Range,
    WriteError::Nul,
    WriteError::Length,
    WriteError::OutOfMemory,
  ];
  assert!(WriteError::Scale.is_scale());
  assert!(WriteError::Digits.is_digits());
  assert!(WriteError::Range.is_range());
  assert!(WriteError::Nul.is_nul());
  assert!(WriteError::Length.is_length());
  assert!(WriteError::OutOfMemory.is_out_of_memory());
  assert_eq!(WriteError::from(OutOfMemory), WriteError::OutOfMemory);
  for err in all {
    assert!(!format!("{err}").is_empty());
    assert!(!format!("{err:?}").is_empty());
    let _: &dyn core::error::Error = &err;
  }
}

#[test]
fn read_error_views_and_messages() {
  let all = [
    ReadError::Length,
    ReadError::Sign,
    ReadError::NotFinite,
    ReadError::Digit,
    ReadError::Scale,
    ReadError::Digits,
    ReadError::Range,
    ReadError::Bool,
    ReadError::Utf8,
    ReadError::Nul,
    ReadError::Dimensions,
    ReadError::Flags,
    ReadError::Type,
    ReadError::Null,
    ReadError::OutOfMemory,
  ];
  assert!(ReadError::Length.is_length());
  assert!(ReadError::Sign.is_sign());
  assert!(ReadError::NotFinite.is_not_finite());
  assert!(ReadError::Digit.is_digit());
  assert!(ReadError::Scale.is_scale());
  assert!(ReadError::Digits.is_digits());
  assert!(ReadError::Range.is_range());
  assert!(ReadError::Bool.is_bool());
  assert!(ReadError::Utf8.is_utf8());
  assert!(ReadError::Nul.is_nul());
  assert!(ReadError::Dimensions.is_dimensions());
  assert!(ReadError::Flags.is_flags());
  assert!(ReadError::Type.is_type());
  assert!(ReadError::Null.is_null());
  assert!(ReadError::OutOfMemory.is_out_of_memory());
  assert_eq!(ReadError::from(OutOfMemory), ReadError::OutOfMemory);
  for err in all {
    assert!(!format!("{err}").is_empty());
    assert!(!format!("{err:?}").is_empty());
    let _: &dyn core::error::Error = &err;
  }
}
