use super::*;
use crate::form::Scratch;
use crate::pg::{
  read_bool, read_bytea, read_float8, read_int8, read_numeric, read_text, read_timestamptz,
  read_uuid,
  test_util::{decode_hex, encode_hex, parse_vectors},
  write_bool, write_bytea, write_float8, write_int8, write_numeric, write_text, write_timestamptz,
  write_uuid,
};
use cribble::{Number, NumberBuf};
use cribble_testkit::memory::Metered;
use std::{alloc::Global, format, vec};

#[test]
fn array_vectors_match_postgres() {
  let mut count = 0usize;
  for (kind, label, hex) in parse_vectors() {
    if kind != "array" {
      continue;
    }
    let bytes = decode_hex(hex);
    match label {
      "int8 {1,null,2}" => {
        let mut out = Vec::new();
        let mut w = ArrayWriter::begin(Type::Int8, &mut out).unwrap();
        w.push_with(|buf| write_int8(1, buf)).unwrap();
        w.push_null().unwrap();
        w.push_with(|buf| write_int8(2, buf)).unwrap();
        w.finish();
        assert_eq!(encode_hex(&out), hex);

        let elems: Vec<Option<i64>> = read_array(&bytes, Type::Int8)
          .unwrap()
          .map(|item| item.map(|b| read_int8(b).unwrap()))
          .collect();
        assert_eq!(elems, [Some(1), None, Some(2)]);
      }
      "text {}" => {
        let mut out = Vec::new();
        let w = ArrayWriter::begin(Type::Text, &mut out).unwrap();
        w.finish();
        assert_eq!(encode_hex(&out), hex);

        let iter = read_array(&bytes, Type::Text).unwrap();
        assert_eq!(iter.len(), 0);
        assert_eq!(iter.count(), 0);
      }
      other => panic!("unexpected array vector: {other}"),
    }
    count += 1;
  }
  assert_eq!(count, 2);
}

#[test]
fn empty_array_has_zero_dimensions() {
  for ty in [
    Type::Bool,
    Type::Bytea,
    Type::Int8,
    Type::Text,
    Type::Float8,
    Type::Timestamptz,
    Type::Numeric,
    Type::Uuid,
  ] {
    let mut out = Vec::new();
    let w = ArrayWriter::begin(ty, &mut out).unwrap();
    w.finish();
    assert_eq!(out.len(), 12);
    assert_eq!(&out[0..4], &0i32.to_be_bytes());
    assert_eq!(&out[4..8], &0i32.to_be_bytes());
    assert_eq!(&out[8..12], &ty.oid().to_be_bytes());
    let mut iter = read_array(&out, ty).unwrap();
    assert_eq!(iter.len(), 0);
    assert_eq!(iter.next(), None);
    assert_eq!(iter.next(), None);
  }
}

#[test]
fn array_one_dimension_zero_count_and_arbitrary_lower_bound() {
  // 1-D with count 0 is read as empty.
  let mut empty_1d = Vec::new();
  empty_1d.extend_from_slice(&1i32.to_be_bytes());
  empty_1d.extend_from_slice(&0i32.to_be_bytes());
  empty_1d.extend_from_slice(&Type::Int8.oid().to_be_bytes());
  empty_1d.extend_from_slice(&0i32.to_be_bytes());
  empty_1d.extend_from_slice(&1i32.to_be_bytes());
  let iter = read_array(&empty_1d, Type::Int8).unwrap();
  assert_eq!(iter.len(), 0);
  assert_eq!(iter.count(), 0);

  // Any lower bound is accepted on read.
  for lbound in [i32::MIN, -5, 0, 1, 42, i32::MAX] {
    let mut buf = Vec::new();
    buf.extend_from_slice(&1i32.to_be_bytes());
    buf.extend_from_slice(&0i32.to_be_bytes());
    buf.extend_from_slice(&Type::Int8.oid().to_be_bytes());
    buf.extend_from_slice(&1i32.to_be_bytes());
    buf.extend_from_slice(&lbound.to_be_bytes());
    buf.extend_from_slice(&8i32.to_be_bytes());
    buf.extend_from_slice(&99i64.to_be_bytes());

    let mut iter = read_array(&buf, Type::Int8).unwrap();
    assert_eq!(iter.len(), 1);
    let first = iter.next().unwrap().unwrap();
    assert_eq!(read_int8(first), Ok(99));
    assert_eq!(iter.next(), None);
  }
}

#[test]
fn array_null_flag_and_header_rules() {
  // Flag 1 with no null element is valid.
  let mut flag1_no_null = Vec::new();
  flag1_no_null.extend_from_slice(&1i32.to_be_bytes());
  flag1_no_null.extend_from_slice(&1i32.to_be_bytes());
  flag1_no_null.extend_from_slice(&Type::Int8.oid().to_be_bytes());
  flag1_no_null.extend_from_slice(&1i32.to_be_bytes());
  flag1_no_null.extend_from_slice(&1i32.to_be_bytes());
  flag1_no_null.extend_from_slice(&8i32.to_be_bytes());
  flag1_no_null.extend_from_slice(&7i64.to_be_bytes());
  let vals: Vec<Option<i64>> = read_array(&flag1_no_null, Type::Int8)
    .unwrap()
    .map(|e| e.map(|b| read_int8(b).unwrap()))
    .collect();
  assert_eq!(vals, [Some(7)]);

  // Flag 0 with a null element is refused with ReadError::Null.
  let mut flag0_with_null = Vec::new();
  flag0_with_null.extend_from_slice(&1i32.to_be_bytes());
  flag0_with_null.extend_from_slice(&0i32.to_be_bytes());
  flag0_with_null.extend_from_slice(&Type::Int8.oid().to_be_bytes());
  flag0_with_null.extend_from_slice(&1i32.to_be_bytes());
  flag0_with_null.extend_from_slice(&1i32.to_be_bytes());
  flag0_with_null.extend_from_slice(&(-1i32).to_be_bytes());
  assert_eq!(
    read_array(&flag0_with_null, Type::Int8).unwrap_err(),
    ReadError::Null
  );

  // Invalid dimensions (-1, 2)
  for ndim in [-1i32, 2, 100] {
    let mut buf = Vec::new();
    buf.extend_from_slice(&ndim.to_be_bytes());
    buf.extend_from_slice(&0i32.to_be_bytes());
    buf.extend_from_slice(&Type::Int8.oid().to_be_bytes());
    assert_eq!(
      read_array(&buf, Type::Int8).unwrap_err(),
      ReadError::Dimensions
    );
  }

  // Invalid flags (-1, 2)
  for flags in [-1i32, 2, i32::MAX] {
    let mut buf = Vec::new();
    buf.extend_from_slice(&0i32.to_be_bytes());
    buf.extend_from_slice(&flags.to_be_bytes());
    buf.extend_from_slice(&Type::Int8.oid().to_be_bytes());
    assert_eq!(read_array(&buf, Type::Int8).unwrap_err(), ReadError::Flags);
  }

  // Mismatched element OID
  let mut wrong_oid = Vec::new();
  let w = ArrayWriter::begin(Type::Text, &mut wrong_oid).unwrap();
  w.finish();
  assert_eq!(
    read_array(&wrong_oid, Type::Int8).unwrap_err(),
    ReadError::Type
  );
}

#[test]
fn malformed_array_is_rejected_without_allocation() {
  // Huge element count (i32::MAX) with no element bytes must fail immediately.
  let mut huge_count = Vec::new();
  huge_count.extend_from_slice(&1i32.to_be_bytes());
  huge_count.extend_from_slice(&0i32.to_be_bytes());
  huge_count.extend_from_slice(&Type::Int8.oid().to_be_bytes());
  huge_count.extend_from_slice(&i32::MAX.to_be_bytes());
  huge_count.extend_from_slice(&1i32.to_be_bytes());
  assert_eq!(
    read_array(&huge_count, Type::Int8).unwrap_err(),
    ReadError::Length
  );

  // Negative element count
  let mut neg_count = huge_count.clone();
  neg_count[12..16].copy_from_slice(&(-1i32).to_be_bytes());
  assert_eq!(
    read_array(&neg_count, Type::Int8).unwrap_err(),
    ReadError::Length
  );

  // Count = 1, element length = i32::MAX with only 4 bytes left
  let mut huge_elem = Vec::new();
  huge_elem.extend_from_slice(&1i32.to_be_bytes());
  huge_elem.extend_from_slice(&0i32.to_be_bytes());
  huge_elem.extend_from_slice(&Type::Bytea.oid().to_be_bytes());
  huge_elem.extend_from_slice(&1i32.to_be_bytes());
  huge_elem.extend_from_slice(&1i32.to_be_bytes());
  huge_elem.extend_from_slice(&i32::MAX.to_be_bytes());
  huge_elem.extend_from_slice(b"abcd");
  assert_eq!(
    read_array(&huge_elem, Type::Bytea).unwrap_err(),
    ReadError::Length
  );

  // Element length = -2 (only -1 is null)
  let mut neg_elem = huge_elem.clone();
  neg_elem[20..24].copy_from_slice(&(-2i32).to_be_bytes());
  neg_elem.truncate(24);
  assert_eq!(
    read_array(&neg_elem, Type::Bytea).unwrap_err(),
    ReadError::Length
  );

  // Trailing bytes after empty array and after 1-D array
  let mut trailing_empty = Vec::new();
  ArrayWriter::begin(Type::Text, &mut trailing_empty)
    .unwrap()
    .finish();
  trailing_empty.push(0);
  assert_eq!(
    read_array(&trailing_empty, Type::Text).unwrap_err(),
    ReadError::Length
  );

  let mut trailing_1d = Vec::new();
  let mut w = ArrayWriter::begin(Type::Bool, &mut trailing_1d).unwrap();
  w.push_with(|buf| write_bool(true, buf)).unwrap();
  w.finish();
  trailing_1d.push(0);
  assert_eq!(
    read_array(&trailing_1d, Type::Bool).unwrap_err(),
    ReadError::Length
  );

  // Debug never shows raw secret element bytes.
  let mut secret = Vec::new();
  let mut w = ArrayWriter::begin(Type::Text, &mut secret).unwrap();
  w.push_with(|buf| write_text("TOP_SECRET_CANARY", buf))
    .unwrap();
  w.finish();
  let iter = read_array(&secret, Type::Text).unwrap();
  let dbg = format!("{iter:?}");
  assert!(!dbg.contains("TOP_SECRET_CANARY"), "{dbg}");
}

#[test]
fn array_round_trip_for_all_eight_types() {
  // bool[]
  let mut out = Vec::new();
  let mut w = ArrayWriter::begin(Type::Bool, &mut out).unwrap();
  w.push_with(|b| write_bool(false, b)).unwrap();
  w.push_null().unwrap();
  w.push_with(|b| write_bool(true, b)).unwrap();
  w.finish();
  let got: Vec<Option<bool>> = read_array(&out, Type::Bool)
    .unwrap()
    .map(|e| e.map(|b| read_bool(b).unwrap()))
    .collect();
  assert_eq!(got, [Some(false), None, Some(true)]);

  // bytea[]
  out.clear();
  let mut w = ArrayWriter::begin(Type::Bytea, &mut out).unwrap();
  w.push_with(|b| write_bytea(b"", b)).unwrap();
  w.push_null().unwrap();
  w.push_with(|b| write_bytea(b"\x00\xff", b)).unwrap();
  w.finish();
  let got: Vec<Option<&[u8]>> = read_array(&out, Type::Bytea)
    .unwrap()
    .map(|e| e.map(read_bytea))
    .collect();
  assert_eq!(got, [Some(&b""[..]), None, Some(&b"\x00\xff"[..])]);

  // text[]
  out.clear();
  let mut w = ArrayWriter::begin(Type::Text, &mut out).unwrap();
  w.push_with(|b| write_text("", b)).unwrap();
  w.push_null().unwrap();
  w.push_with(|b| write_text("café", b)).unwrap();
  w.finish();
  let got: Vec<Option<&str>> = read_array(&out, Type::Text)
    .unwrap()
    .map(|e| e.map(|b| read_text(b).unwrap()))
    .collect();
  assert_eq!(got, [Some(""), None, Some("café")]);

  // float8[]
  out.clear();
  let mut w = ArrayWriter::begin(Type::Float8, &mut out).unwrap();
  w.push_with(|b| write_float8(-0.0, b)).unwrap();
  w.push_null().unwrap();
  w.push_with(|b| write_float8(f64::INFINITY, b)).unwrap();
  w.finish();
  let got: Vec<Option<u64>> = read_array(&out, Type::Float8)
    .unwrap()
    .map(|e| e.map(|b| read_float8(b).unwrap().to_bits()))
    .collect();
  assert_eq!(
    got,
    [
      Some((-0.0f64).to_bits()),
      None,
      Some(f64::INFINITY.to_bits())
    ]
  );

  // timestamptz[]
  out.clear();
  let mut w = ArrayWriter::begin(Type::Timestamptz, &mut out).unwrap();
  w.push_with(|b| write_timestamptz(0, b)).unwrap();
  w.push_null().unwrap();
  w.push_with(|b| write_timestamptz(i64::MAX, b)).unwrap();
  w.finish();
  let got: Vec<Option<i64>> = read_array(&out, Type::Timestamptz)
    .unwrap()
    .map(|e| e.map(|b| read_timestamptz(b).unwrap()))
    .collect();
  assert_eq!(got, [Some(0), None, Some(i64::MAX)]);

  // numeric[]
  let wide = NumberBuf::parse("1234567890123456789012345678901234567890.25", u32::MAX).unwrap();
  out.clear();
  let mut w = ArrayWriter::begin(Type::Numeric, &mut out).unwrap();
  w.push_with(|b| write_numeric(Number::int(150).over(2), b))
    .unwrap();
  w.push_null().unwrap();
  w.push_with(|b| write_numeric(wide.as_number(), b)).unwrap();
  w.finish();
  let mut iter = read_array(&out, Type::Numeric).unwrap();
  let mut scratch = Scratch::new_in(Global);
  let first = read_numeric(iter.next().unwrap().unwrap(), 100, &mut scratch).unwrap();
  assert_eq!(first, Number::int(150).over(2));
  assert_eq!(first.scale(), 2);
  assert_eq!(iter.next(), Some(None));
  let third = read_numeric(iter.next().unwrap().unwrap(), 100, &mut scratch).unwrap();
  assert_eq!(third, wide.as_number());
  assert_eq!(third.scale(), 2);
  assert_eq!(iter.next(), None);

  // uuid[]
  let id = [0x11u8; 16];
  out.clear();
  let mut w = ArrayWriter::begin(Type::Uuid, &mut out).unwrap();
  w.push_with(|b| write_uuid(id, b)).unwrap();
  w.push_null().unwrap();
  w.push_bytes(&[0x22u8; 16]).unwrap();
  w.finish();
  let got: Vec<Option<[u8; 16]>> = read_array(&out, Type::Uuid)
    .unwrap()
    .map(|e| e.map(|b| read_uuid(b).unwrap()))
    .collect();
  assert_eq!(got, [Some(id), None, Some([0x22u8; 16])]);
}

#[test]
fn array_writer_error_rolls_back_output() {
  let mut out = vec![0xde, 0xad];
  {
    let mut w = ArrayWriter::begin(Type::Text, &mut out).unwrap();
    w.push_with(|buf| write_text("first", buf)).unwrap();
    assert_eq!(
      w.push_with(|buf| write_text("bad\0text", buf)),
      Err(WriteError::Nul)
    );
    // Dropping without calling finish rolls the whole array back to `start`.
  }
  assert_eq!(out, [0xde, 0xad]);

  // Recovering from an element error and still finishing produces a valid array without the failed
  // element.
  let mut w = ArrayWriter::begin(Type::Text, &mut out).unwrap();
  w.push_with(|buf| write_text("ok", buf)).unwrap();
  assert_eq!(
    w.push_with(|buf| write_text("no\0way", buf)),
    Err(WriteError::Nul)
  );
  w.finish();
  assert_eq!(&out[..2], [0xde, 0xad]);
  let got: Vec<Option<&str>> = read_array(&out[2..], Type::Text)
    .unwrap()
    .map(|e| e.map(|b| read_text(b).unwrap()))
    .collect();
  assert_eq!(got, [Some("ok")]);
}

#[test]
fn array_whole_wire_length_is_bounded() {
  // Four 512 MiB bytea elements pass individually, but the fourth pushes the whole array past
  // i32::MAX bytes.
  let elem_wire = 4 + 512 * 1024 * 1024;
  let mut cur = 20usize;
  for _ in 0..3 {
    assert_eq!(check_array_len(0, cur, elem_wire, MAX_WIRE_LEN), Ok(()));
    cur += elem_wire;
  }
  assert_eq!(
    check_array_len(0, cur, elem_wire, MAX_WIRE_LEN),
    Err(WriteError::Length)
  );

  // Exact i32::MAX boundary with a non-zero prefix, plus arithmetic overflow/underflow guards.
  assert_eq!(
    check_array_len(100, 100 + MAX_WIRE_LEN - 4, 4, MAX_WIRE_LEN),
    Ok(())
  );
  assert_eq!(
    check_array_len(100, 100 + MAX_WIRE_LEN - 4, 5, MAX_WIRE_LEN),
    Err(WriteError::Length)
  );
  assert_eq!(
    check_array_len(0, 20, usize::MAX, MAX_WIRE_LEN),
    Err(WriteError::Length)
  );
  assert_eq!(
    check_array_len(20, 10, 0, MAX_WIRE_LEN),
    Err(WriteError::Length)
  );

  // Exercise all three push paths against a small limit without allocating gigabytes.
  let mut out = vec![0xde, 0xad, 0xbe, 0xef];
  {
    let mut w = ArrayWriter::begin(Type::Bytea, &mut out)
      .unwrap()
      .with_limit(32); // 20-byte header + 12 bytes of element space
    w.push_bytes(b"abcd").unwrap(); // +8 => 28 array bytes
    let snapshot = w.out.clone();

    assert_eq!(w.push_bytes(b"x"), Err(WriteError::Length)); // +5 => 33 > 32
    assert_eq!(*w.out, snapshot);

    assert_eq!(
      w.push_with(|buf| write_bytea(b"x", buf)),
      Err(WriteError::Length)
    );
    assert_eq!(*w.out, snapshot);

    // Null fits in the last 4 bytes (28 + 4 == 32).
    w.push_null().unwrap();
    let full = w.out.clone();

    // At the exact limit, every push path refuses and leaves the buffer unchanged.
    assert_eq!(w.push_null(), Err(WriteError::Length));
    assert_eq!(*w.out, full);
    assert_eq!(w.push_bytes(b""), Err(WriteError::Length));
    assert_eq!(*w.out, full);
    assert_eq!(
      w.push_with(|buf| write_bytea(b"", buf)),
      Err(WriteError::Length)
    );
    assert_eq!(*w.out, full);

    w.finish();
  }
  assert_eq!(&out[..4], [0xde, 0xad, 0xbe, 0xef]);
  let got: Vec<Option<&[u8]>> = read_array(&out[4..], Type::Bytea)
    .unwrap()
    .map(|e| e.map(read_bytea))
    .collect();
  assert_eq!(got, [Some(&b"abcd"[..]), None]);

  // A rejected push_null must not flip the array's null flag, and push_with hitting the exact
  // limit succeeds while one byte over truncates back.
  let mut exact = Vec::new();
  let mut w = ArrayWriter::begin(Type::Bytea, &mut exact)
    .unwrap()
    .with_limit(28); // 20-byte header + 8 bytes of element space
  assert_eq!(
    w.push_with(|buf| write_bytea(b"12345", buf)),
    Err(WriteError::Length)
  );
  assert_eq!(w.out.len(), 20);
  w.push_with(|buf| write_bytea(b"1234", buf)).unwrap();
  assert_eq!(w.push_null(), Err(WriteError::Length));
  w.finish();
  assert_eq!(&exact[4..8], &0i32.to_be_bytes());
  let got: Vec<Option<&[u8]>> = read_array(&exact, Type::Bytea)
    .unwrap()
    .map(|e| e.map(read_bytea))
    .collect();
  assert_eq!(got, [Some(&b"1234"[..])]);
}

#[test]
fn array_mutated_and_random_bytes() {
  let mut seed = 0x243f_6a88_85a3_08d3u64;
  let mut next_u8 = || {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (seed >> 56) as u8
  };

  for (kind, label, hex) in parse_vectors() {
    if kind != "array" {
      continue;
    }
    let ty = if label.starts_with("int8") {
      Type::Int8
    } else {
      Type::Text
    };
    let bytes = decode_hex(hex);
    for len in 0..bytes.len() {
      assert!(read_array(&bytes[..len], ty).is_err());
    }
    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(read_array(&longer, ty).unwrap_err(), ReadError::Length);
    for i in 0..bytes.len() {
      for mask in [0x01u8, 0x80, 0xff] {
        let mut mutated = bytes.clone();
        mutated[i] ^= mask;
        if let Ok(iter) = read_array(&mutated, ty) {
          let expected_len = iter.len();
          assert_eq!(iter.count(), expected_len);
        }
      }
    }
  }

  for _ in 0..2_000 {
    let len = (next_u8() as usize) % 80;
    let buf: Vec<u8> = (0..len).map(|_| next_u8()).collect();
    if let Ok(iter) = read_array(&buf, Type::Int8) {
      let expected_len = iter.len();
      assert_eq!(iter.count(), expected_len);
    }
  }
}

#[test]
fn array_failing_allocator_leaves_output_unchanged() {
  let wide = NumberBuf::parse("-9876543210987654321098765432109876543210.5", u32::MAX).unwrap();

  fn run<'m>(memory: &'m Metered, wide: Number<'_>) -> Result<Vec<u8, &'m Metered>, WriteError> {
    let mut out = Vec::new_in(memory);
    out
      .try_reserve_exact(4)
      .map_err(|_| WriteError::OutOfMemory)?;
    out.extend_from_slice(b"KEEP");
    let mut w = ArrayWriter::begin(Type::Numeric, &mut out)?;
    w.push_with(|buf| write_numeric(Number::int(15).over(1), buf))?;
    w.push_null()?;
    w.push_with(|buf| write_numeric(wide, buf))?;
    w.finish();
    Ok(out)
  }

  let all = Metered::granting_all();
  let baseline = run(&all, wide.as_number()).unwrap();
  assert!(all.asked() > 2);
  assert_eq!(&baseline[..4], b"KEEP");
  drop(baseline);
  assert_eq!(all.held(), 0);

  // Skip index 0 (the initial `b"KEEP"` allocation), test every single array allocation failure.
  for fail_at in 1..all.asked() {
    for memory in [Metered::without(fail_at), Metered::granting(fail_at)] {
      let mut out = Vec::new_in(&memory);
      out.try_reserve_exact(4).unwrap();
      out.extend_from_slice(b"KEEP");
      let res = (|| -> Result<(), WriteError> {
        let mut w = ArrayWriter::begin(Type::Numeric, &mut out)?;
        w.push_with(|buf| write_numeric(Number::int(15).over(1), buf))?;
        w.push_null()?;
        w.push_with(|buf| write_numeric(wide.as_number(), buf))?;
        w.finish();
        Ok(())
      })();
      assert_eq!(res, Err(WriteError::OutOfMemory), "fail_at={fail_at}");
      assert_eq!(out.as_slice(), b"KEEP", "fail_at={fail_at}");
      drop(out);
      assert_eq!(memory.held(), 0, "leak at fail_at={fail_at}");
    }
  }
}
