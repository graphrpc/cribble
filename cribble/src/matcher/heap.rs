//! A sort that ends in some order, whatever the comparison says. That of the standard library may
//! panic if an order changes beneath it, as that of a row by hand can.
use core::cmp::Ordering;

#[cfg(test)]
mod tests;

/// Lays them so that none comes before those beneath it: the last of all is the first of these.
pub(super) fn heap<T>(all: &mut [T], order: &impl Fn(&T, &T) -> Ordering) {
  for at in (0..all.len() / 2).rev() {
    sink(all, at, order)
  }
}

/// Sorts what lies as a heap.
pub(super) fn sorted<T>(heap: &mut [T], order: &impl Fn(&T, &T) -> Ordering) {
  for end in (1..heap.len()).rev() {
    heap.swap(0, end);
    sink(&mut heap[..end], 0, order)
  }
}

/// Lets what stands at that place of a heap down to where nothing beneath it comes later.
pub(super) fn sink<T>(heap: &mut [T], mut at: usize, order: &impl Fn(&T, &T) -> Ordering) {
  loop {
    let mut last = at;
    for below in [2 * at + 1, 2 * at + 2] {
      if below < heap.len() && order(&heap[below], &heap[last]).is_gt() {
        last = below
      }
    }
    if last == at {
      return;
    }
    heap.swap(at, last);
    at = last
  }
}
