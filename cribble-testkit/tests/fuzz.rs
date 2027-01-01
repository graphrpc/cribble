//! Runs the four fuzz harnesses under the testkit's metered global [`Heap`] over fixed seeds,
//! proving both independent-oracle equivalence and bounded memory under limits.
use cribble_testkit::{fuzz, memory::Heap};

#[global_allocator]
static HEAP: Heap = Heap;

fn seed_bytes(mut state: u64, len: usize) -> Vec<u8> {
  let mut out = Vec::with_capacity(len);
  while out.len() < len {
    state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    out.extend_from_slice(&z.to_le_bytes());
  }
  out.truncate(len);
  out
}

#[test]
fn filter_laws_hold_under_metered_heap() {
  for seed in 0..256u64 {
    fuzz::filter(&seed_bytes(seed ^ 0x1111_2222_3333_4444, 128));
  }
}

#[test]
fn number_laws_hold_under_metered_heap() {
  for seed in 0..256u64 {
    fuzz::number(&seed_bytes(seed ^ 0x2222_3333_4444_5555, 64));
  }
}

#[test]
fn token_laws_hold_under_metered_heap() {
  for seed in 0..256u64 {
    fuzz::token(&seed_bytes(seed ^ 0x3333_4444_5555_6666, 48));
  }
}

#[test]
fn page_laws_hold_under_metered_heap() {
  for seed in 0..256u64 {
    fuzz::page(&seed_bytes(seed ^ 0x4444_5555_6666_7777, 48));
  }
}
