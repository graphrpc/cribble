use super::*;
use crate::{filter, order, rows, scalar};
use std::collections::BTreeSet;

#[test]
fn every_word_is_known_and_stands_somewhere() {
  assert!(WORDS.is_sorted_by(|a, b| a.0 < b.0));
  let places = || {
    scalar::PLACES
      .iter()
      .chain(rows::PLACES)
      .chain(filter::PLACES)
      .chain(order::PLACES)
  };
  for place in places() {
    assert!(place.words.is_sorted_by(|a, b| a < b), "{}", place.on);
    assert!(place.again.iter().all(|w| place.words.contains(w)));
  }
  let stand: BTreeSet<&str> = places().flat_map(|p| p.words).copied().collect();
  let known: BTreeSet<&str> = WORDS.iter().map(|w| w.0).collect();
  assert_eq!(stand, known);
  assert!(LATER.iter().all(|w| !known.contains(w)));
}
