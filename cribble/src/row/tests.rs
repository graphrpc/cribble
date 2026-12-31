use super::*;

struct Empty;

impl Row for Empty {
  type Of = Self;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Null
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

#[test]
fn a_cell_says_its_variant() {
  let empty = Empty;
  assert!(Cell::Null.is_null() && !Cell::Null.is_list());
  assert!(Cell::List.is_list());
  assert!(Cell::Value(ValueRef::Bool(true)).is_value());
  assert!(Cell::Row(&empty).is_row());
  assert_eq!(
    Cell::Value(ValueRef::Bool(true)).unwrap_value(),
    ValueRef::Bool(true)
  );
  assert!(Cell::Null.try_unwrap_value().err().unwrap().is_null());
  assert!(Cell::Row(&empty).unwrap_row().cell(0).is_null());
  assert!(Cell::List.try_unwrap_row().err().unwrap().is_list());
}
