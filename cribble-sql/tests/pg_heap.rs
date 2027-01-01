#![cfg(any(feature = "std", feature = "alloc"))]

use cribble::{Number, NumberBuf};
use cribble_sql::pg::{
  ArrayWriter, ReadError, Scratch, Type, WriteError, read_array, read_bool, read_bytea,
  read_float8, read_int8, read_numeric, read_text, read_timestamptz, read_uuid, write_bool,
  write_bytea, write_float8, write_int8, write_numeric, write_text, write_timestamptz, write_uuid,
};
use cribble_testkit::memory::{Heap, Metered};

#[global_allocator]
static HEAP: Heap = Heap;

#[test]
fn pg_codecs_never_touch_global_heap_when_using_custom_allocator() {
  let wide = NumberBuf::parse(
    "-12345678901234567890123456789012345678901234567890.12345",
    u32::MAX,
  )
  .unwrap();
  let custom = Metered::granting_all();
  let none = Metered::granting(0);

  let (wire_num, wire_arr) = Heap::metered(&none, || {
    let mut num_buf = Vec::new_in(&custom);
    write_numeric(wide.as_number(), &mut num_buf).unwrap();

    let mut scratch = Scratch::new_in(&custom);
    let read_wide = read_numeric(&num_buf, 100, &mut scratch).unwrap();
    assert_eq!(read_wide, wide.as_number());
    assert_eq!(read_wide.scale(), 5);

    let mut small_buf = Vec::new_in(&custom);
    write_numeric(Number::int(642_505).over(1), &mut small_buf).unwrap();
    let mut small_scratch = Scratch::new_in(&none);
    let read_small = read_numeric(&small_buf, 100, &mut small_scratch).unwrap();
    assert_eq!(read_small, Number::int(642_505).over(1));

    let mut ts_buf = Vec::new_in(&custom);
    write_timestamptz(946_684_800_000_001, &mut ts_buf).unwrap();
    assert_eq!(read_timestamptz(&ts_buf), Ok(946_684_800_000_001));

    let mut uuid_buf = Vec::new_in(&custom);
    write_uuid([0x5a; 16], &mut uuid_buf).unwrap();
    assert_eq!(read_uuid(&uuid_buf), Ok([0x5a; 16]));

    let mut scalar_buf = Vec::new_in(&custom);
    write_bool(true, &mut scalar_buf).unwrap();
    assert_eq!(read_bool(&scalar_buf), Ok(true));
    scalar_buf.clear();
    write_int8(-42, &mut scalar_buf).unwrap();
    assert_eq!(read_int8(&scalar_buf), Ok(-42));
    scalar_buf.clear();
    write_float8(3.25, &mut scalar_buf).unwrap();
    assert_eq!(read_float8(&scalar_buf), Ok(3.25));
    scalar_buf.clear();
    write_text("hello", &mut scalar_buf).unwrap();
    assert_eq!(read_text(&scalar_buf), Ok("hello"));
    scalar_buf.clear();
    write_bytea(b"\x00\xff", &mut scalar_buf).unwrap();
    assert_eq!(read_bytea(&scalar_buf), b"\x00\xff");

    let mut arr_buf = Vec::new_in(&custom);
    let mut writer = ArrayWriter::begin(Type::Numeric, &mut arr_buf).unwrap();
    writer
      .push_with(|b| write_numeric(wide.as_number(), b))
      .unwrap();
    writer.push_null().unwrap();
    writer
      .push_with(|b| write_numeric(Number::int(15).over(1), b))
      .unwrap();
    writer.finish();

    let mut iter = read_array(&arr_buf, Type::Numeric).unwrap();
    assert_eq!(iter.len(), 3);
    let _ = iter.next();
    let _ = iter.next();
    let _ = iter.next();

    (num_buf, arr_buf)
  });

  assert_eq!(none.asked(), 0, "global heap was touched");
  assert!(custom.asked() > 0);
  drop(wire_num);
  drop(wire_arr);
  assert_eq!(custom.held(), 0);
}

#[test]
fn random_and_mutated_decodes_are_metered_on_heap() {
  let mut seed = 0xfeed_face_cafe_beefu64;
  let mut next_u8 = || {
    seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    (seed >> 56) as u8
  };

  let samples: Vec<Vec<u8>> = (0..1_000)
    .map(|i| {
      let len = i % 64;
      (0..len).map(|_| next_u8()).collect()
    })
    .collect();

  let none = Metered::granting(0);
  let metered = Metered::granting_all();

  Heap::metered(&none, || {
    for buf in &samples {
      let _ = read_bool(buf);
      let _ = read_int8(buf);
      let _ = read_float8(buf);
      let _ = read_text(buf);
      let _ = read_bytea(buf);
      let _ = read_uuid(buf);
      let _ = read_timestamptz(buf);
      if let Ok(iter) = read_array(buf, Type::Int8) {
        for _ in iter {}
      }
      let mut scratch = Scratch::new_in(&metered);
      let _ = read_numeric(buf, 200, &mut scratch);
    }
  });

  assert_eq!(none.asked(), 0, "decoders touched global heap");
  assert_eq!(metered.held(), 0, "scratch leaked memory");

  // Huge weight numeric rejected with zero allocations on either heap.
  let huge = [0x00, 0x01, 0x7f, 0xff, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01];
  let zero_alloc = Metered::granting(0);
  Heap::metered(&none, || {
    let mut scratch = Scratch::new_in(&zero_alloc);
    assert_eq!(
      read_numeric(&huge, 100, &mut scratch),
      Err(ReadError::Digits)
    );
  });
  assert_eq!(none.asked(), 0);
  assert_eq!(zero_alloc.asked(), 0);

  // Write error on NUL text makes zero allocations.
  let zero_alloc2 = Metered::granting(0);
  Heap::metered(&none, || {
    let mut out = Vec::new_in(&zero_alloc2);
    assert_eq!(write_text("a\0b", &mut out), Err(WriteError::Nul));
    assert!(out.is_empty());
  });
  assert_eq!(none.asked(), 0);
  assert_eq!(zero_alloc2.asked(), 0);
}
