use super::*;
use crate::pg::test_util::{decode_hex, encode_hex, parse_vectors};
use cribble_testkit::memory::Metered;

#[test]
fn timestamptz_vectors_match_postgres() {
  let mut count = 0usize;
  for (kind, label, hex) in parse_vectors() {
    if kind != "timestamptz" {
      continue;
    }
    let bytes = decode_hex(hex);
    if label == "infinity" {
      assert_eq!(read_timestamptz(&bytes), Err(ReadError::NotFinite), "{hex}");
    } else {
      let unix: i64 = label.parse().unwrap();
      let mut out = Vec::new();
      write_timestamptz(unix, &mut out).unwrap();
      assert_eq!(encode_hex(&out), hex, "{label}");
      assert_eq!(read_timestamptz(&bytes), Ok(unix), "{label}");
    }
    count += 1;
  }
  assert_eq!(count, 5);
}

#[test]
fn timestamptz_bounds_and_infinities() {
  // Lower bound inclusive: 4714-11-24 BC
  let mut out = Vec::new();
  write_timestamptz(MIN_UNIX_MICROS, &mut out).unwrap();
  assert_eq!(encode_hex(&out), "fd0f7cc1411fa000");
  assert_eq!(read_timestamptz(&out), Ok(MIN_UNIX_MICROS));

  // One microsecond earlier is refused before touching out
  let mut prefixed = std::vec![0xde, 0xad];
  assert_eq!(
    write_timestamptz(MIN_UNIX_MICROS - 1, &mut prefixed),
    Err(WriteError::Range)
  );
  assert_eq!(prefixed, [0xde, 0xad]);
  assert_eq!(
    write_timestamptz(i64::MIN, &mut prefixed),
    Err(WriteError::Range)
  );
  assert_eq!(prefixed, [0xde, 0xad]);

  // Wire value one microsecond before 4714-11-24 BC
  let below_min = (MIN_PG_MICROS - 1).to_be_bytes();
  assert_eq!(read_timestamptz(&below_min), Err(ReadError::Range));

  // Both wire infinities
  assert_eq!(
    read_timestamptz(&i64::MIN.to_be_bytes()),
    Err(ReadError::NotFinite)
  );
  assert_eq!(
    read_timestamptz(&i64::MAX.to_be_bytes()),
    Err(ReadError::NotFinite)
  );

  // Upper representable i64 since 1970
  let mut out = Vec::new();
  write_timestamptz(i64::MAX, &mut out).unwrap();
  assert_eq!(encode_hex(&out), "7ffca2fec4c81fff");
  assert_eq!(read_timestamptz(&out), Ok(i64::MAX));
}

#[test]
fn timestamptz_upper_range_overflow_is_refused() {
  for hex in ["7ffca2fec4c82000", "7ffca2fec4c82001", "7ffffffffffffffe"] {
    let bytes = decode_hex(hex);
    assert_eq!(read_timestamptz(&bytes), Err(ReadError::Range), "{hex}");
  }
}

#[test]
fn timestamptz_mutated_and_random_bytes() {
  let mut seed = 0x9e37_79b9_7f4a_7c15u64;
  let mut next_u8 = || {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (seed >> 56) as u8
  };

  for (kind, _, hex) in parse_vectors() {
    if kind != "timestamptz" {
      continue;
    }
    let bytes = decode_hex(hex);
    for len in 0..bytes.len() {
      assert_eq!(read_timestamptz(&bytes[..len]), Err(ReadError::Length));
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(read_timestamptz(&longer), Err(ReadError::Length));
    for i in 0..bytes.len() {
      for mask in [0x01u8, 0x80, 0xff] {
        let mut mutated = bytes.clone();
        mutated[i] ^= mask;
        let _ = read_timestamptz(&mutated);
      }
    }
  }

  for len in 0..24 {
    for _ in 0..200 {
      let buf: Vec<u8> = (0..len).map(|_| next_u8()).collect();
      let res = read_timestamptz(&buf);
      if len != 8 {
        assert_eq!(res, Err(ReadError::Length));
      } else if let Ok(unix) = res {
        let mut round = Vec::new();
        write_timestamptz(unix, &mut round).unwrap();
        assert_eq!(round, buf);
      }
    }
  }
}

#[test]
fn timestamptz_failing_allocator_leaves_output_unchanged() {
  let sample = 946_684_800_000_001i64;
  let all = Metered::granting_all();
  let mut out = Vec::new_in(&all);
  write_timestamptz(sample, &mut out).unwrap();
  assert!(all.asked() > 0);
  drop(out);
  assert_eq!(all.held(), 0);

  for n in 0..all.asked() {
    let m = Metered::without(n);
    let mut buf = Vec::new_in(&m);
    assert_eq!(
      write_timestamptz(sample, &mut buf),
      Err(WriteError::OutOfMemory)
    );
    assert!(buf.is_empty());
    drop(buf);
    assert_eq!(m.held(), 0);
  }

  let fixed = Metered::granting(1);
  let mut buf = Vec::new_in(&fixed);
  buf.try_reserve_exact(4).unwrap();
  buf.extend_from_slice(b"KEEP");
  assert_eq!(
    write_timestamptz(sample, &mut buf),
    Err(WriteError::OutOfMemory)
  );
  assert_eq!(buf.as_slice(), b"KEEP");
  drop(buf);
  assert_eq!(fixed.held(), 0);
}
