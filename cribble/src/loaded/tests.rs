use super::*;
use crate::{Cell, fixture::entities::*, loaded::Loose};
use std::{format, vec};

fn labels(ids: &[i64]) -> Vec<Label> {
  let label = |id: &i64| Label {
    id: *id,
    ..Label::default()
  };
  ids.iter().map(label).collect()
}

fn ids<A: Allocator>(of: &Loaded<'_, A>) -> Option<Vec<i64>> {
  let rows = of.of(Meta::of::<Label>())?;
  let id = |row: Loose<'_>| match row.cell(0) {
    Cell::Value(crate::ValueRef::Number(n)) => n.integer().unwrap() as i64,
    _ => panic!(),
  };
  Some(rows.map(id).collect())
}

/// An empty slice is an answer, and none is not.
#[test]
fn an_entity_has_the_rows_of_each_slice() {
  let (one, two, users) = (labels(&[3, 1]), labels(&[1, 2]), [User::default()]);
  assert_eq!(ids(&Loaded::new()), None);
  assert_eq!(ids(&Loaded::new().with(&users)), None);
  assert_eq!(ids(&Loaded::new().with::<Label>(&[])), Some(vec![]));
  let all = Loaded::new_in(Global).with(&one).with(&users).with(&two);
  assert_eq!(ids(&all), Some(vec![3, 1, 1, 2]));
  assert_eq!(all.of(Meta::of::<User>()).unwrap().count(), 1);
  assert_eq!(all.whole(), Ok(()))
}

#[test]
fn it_shows_no_value() {
  let labels = labels(&[77]);
  assert_eq!(format!("{:?}", Loaded::new().with(&labels)), r#"["Label"]"#)
}
