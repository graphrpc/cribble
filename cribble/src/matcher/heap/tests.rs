use super::*;
use crate::fixture::entities::Dice;
use std::vec::Vec;

#[test]
fn it_sorts() {
  let mut dice = Dice(0x4EA9);
  for n in 0..200 {
    let mut all: Vec<u64> = (0..n % 40).map(|_| dice.roll(12)).collect();
    let mut want = all.clone();
    want.sort_unstable();
    heap(&mut all, &u64::cmp);
    assert_eq!(all.first(), want.last());
    sorted(&mut all, &u64::cmp);
    assert_eq!(all, want)
  }
}

/// A comparison that says anything at all ends it in some order, with everything still there.
#[test]
fn it_ends_whatever_is_said() {
  let dice = core::cell::RefCell::new(Dice(0x4EB));
  let order =
    |_: &u64, _: &u64| [Ordering::Less, Ordering::Greater][dice.borrow_mut().roll(2) as usize];
  for _ in 0..200 {
    let mut all: Vec<u64> = (0..60).collect();
    heap(&mut all, &order);
    sorted(&mut all, &order);
    all.sort_unstable();
    assert!(all.into_iter().eq(0..60))
  }
}
