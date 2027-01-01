use super::*;
use cribble_testkit::{corpus, memory::Metered};

#[test]
fn bool_round_trip_and_strict_read() {
  for value in [false, true] {
    let mut out = Vec::new();
    write_bool(value, &mut out).unwrap();
    assert_eq!(out, [u8::from(value)]);
    assert_eq!(read_bool(&out), Ok(value));
  }
  assert_eq!(read_bool(&[]), Err(ReadError::Length));
  assert_eq!(read_bool(&[0, 1]), Err(ReadError::Length));
  for b in 2u8..=u8::MAX {
    assert_eq!(read_bool(&[b]), Err(ReadError::Bool));
  }
}

#[test]
fn int8_and_float8_round_trip() {
  for value in [i64::MIN, -1, 0, 1, 42, i64::MAX] {
    let mut out = Vec::new();
    write_int8(value, &mut out).unwrap();
    assert_eq!(out, value.to_be_bytes());
    assert_eq!(read_int8(&out), Ok(value));
  }
  for len in [0, 1, 7, 9] {
    assert_eq!(read_int8(&std::vec![0; len]), Err(ReadError::Length));
    assert_eq!(read_float8(&std::vec![0; len]), Err(ReadError::Length));
  }
  for value in corpus::FLOATS {
    let mut out = Vec::new();
    write_float8(value, &mut out).unwrap();
    assert_eq!(out, value.to_bits().to_be_bytes());
    let read = read_float8(&out).unwrap();
    assert_eq!(read.to_bits(), value.to_bits());
  }
}

#[test]
fn text_and_bytea_round_trip_and_nul_rejection() {
  for &text in corpus::TEXTS {
    let mut out = std::vec![0xaa, 0xbb];
    let wrote = write_text(text, &mut out);
    if text.contains('\0') {
      assert_eq!(wrote, Err(WriteError::Nul), "{text:?}");
      assert_eq!(out, [0xaa, 0xbb]);
      assert_eq!(read_text(text.as_bytes()), Err(ReadError::Nul), "{text:?}");
    } else {
      wrote.unwrap();
      assert_eq!(&out[..2], [0xaa, 0xbb]);
      assert_eq!(read_text(&out[2..]), Ok(text));
    }
  }
  assert_eq!(read_text(&[0xff]), Err(ReadError::Utf8));
  assert_eq!(read_text(&[0xc3, 0x28]), Err(ReadError::Utf8));

  for &bytes in corpus::BYTES {
    let mut out = Vec::new();
    write_bytea(bytes, &mut out).unwrap();
    assert_eq!(out.as_slice(), bytes);
    assert_eq!(read_bytea(&out), bytes);
  }
}

#[test]
fn value_wire_length_is_bounded() {
  assert_eq!(check_value_len(0), Ok(()));
  assert_eq!(check_value_len(MAX_WIRE_LEN), Ok(()));
  assert_eq!(check_value_len(MAX_WIRE_LEN + 1), Err(WriteError::Length));
  assert_eq!(check_value_len(usize::MAX), Err(WriteError::Length));
}

#[test]
fn scalar_failing_allocator_leaves_output_unchanged() {
  fn check<F: Fn(&mut Vec<u8, &Metered>) -> Result<(), WriteError>>(write: F) {
    let all = Metered::granting_all();
    let mut out = Vec::new_in(&all);
    write(&mut out).unwrap();
    assert!(all.asked() > 0);
    drop(out);
    assert_eq!(all.held(), 0);

    for n in 0..all.asked() {
      let m = Metered::without(n);
      let mut buf = Vec::new_in(&m);
      assert_eq!(write(&mut buf), Err(WriteError::OutOfMemory));
      assert!(buf.is_empty());
      drop(buf);
      assert_eq!(m.held(), 0);
    }

    let fixed = Metered::granting(1);
    let mut buf = Vec::new_in(&fixed);
    buf.try_reserve_exact(4).unwrap();
    buf.extend_from_slice(b"KEEP");
    assert_eq!(write(&mut buf), Err(WriteError::OutOfMemory));
    assert_eq!(buf.as_slice(), b"KEEP");
    drop(buf);
    assert_eq!(fixed.held(), 0);
  }

  check(|buf| write_bool(true, buf));
  check(|buf| write_int8(-12345, buf));
  check(|buf| write_float8(3.5, buf));
  check(|buf| write_text("hello world", buf));
  check(|buf| write_bytea(b"\x00\x01\xff", buf));
}

#[test]
fn scalar_mutated_and_random_bytes() {
  let mut seed = 0xabcd_ef01_2345_6789u64;
  let mut next_u8 = || {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (seed >> 56) as u8
  };
  for len in 0..24 {
    for _ in 0..100 {
      let buf: Vec<u8> = (0..len).map(|_| next_u8()).collect();
      let _ = read_bool(&buf);
      let _ = read_int8(&buf);
      let _ = read_float8(&buf);
      let _ = read_text(&buf);
      assert_eq!(read_bytea(&buf), buf.as_slice());
    }
  }
}
