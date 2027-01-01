use super::*;
use cribble_testkit::memory::Metered;

#[test]
fn uuid_round_trip_and_length_checks() {
  let samples = [
    [0u8; 16],
    [0xffu8; 16],
    [
      0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32,
      0x10,
    ],
  ];
  for sample in samples {
    let mut out = Vec::new();
    write_uuid(sample, &mut out).unwrap();
    assert_eq!(out.as_slice(), &sample);
    assert_eq!(read_uuid(&out), Ok(sample));
  }
  for len in [0, 1, 8, 15, 17, 32] {
    let bytes = std::vec![0xaa; len];
    assert_eq!(read_uuid(&bytes), Err(ReadError::Length));
  }
}

#[test]
fn uuid_mutated_and_random_bytes() {
  let mut seed = 0x1234_5678_9abc_def0u64;
  let mut next_u8 = || {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (seed >> 56) as u8
  };
  for len in 0..32 {
    for _ in 0..50 {
      let buf: Vec<u8> = (0..len).map(|_| next_u8()).collect();
      let res = read_uuid(&buf);
      if len == 16 {
        let mut out = Vec::new();
        write_uuid(res.unwrap(), &mut out).unwrap();
        assert_eq!(out, buf);
      } else {
        assert_eq!(res, Err(ReadError::Length));
      }
    }
  }
}

#[test]
fn uuid_failing_allocator_leaves_output_unchanged() {
  let sample = [0x42u8; 16];
  let all = Metered::granting_all();
  let mut out = Vec::new_in(&all);
  write_uuid(sample, &mut out).unwrap();
  assert!(all.asked() > 0);
  drop(out);
  assert_eq!(all.held(), 0);

  for n in 0..all.asked() {
    let m = Metered::without(n);
    let mut buf = Vec::new_in(&m);
    assert_eq!(write_uuid(sample, &mut buf), Err(WriteError::OutOfMemory));
    assert!(buf.is_empty());
    drop(buf);
    assert_eq!(m.held(), 0);
  }

  let fixed = Metered::granting(1);
  let mut buf = Vec::new_in(&fixed);
  buf.try_reserve_exact(4).unwrap();
  buf.extend_from_slice(b"KEEP");
  assert_eq!(write_uuid(sample, &mut buf), Err(WriteError::OutOfMemory));
  assert_eq!(buf.as_slice(), b"KEEP");
  drop(buf);
  assert_eq!(fixed.held(), 0);
}
