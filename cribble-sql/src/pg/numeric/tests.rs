use super::*;
use crate::pg::test_util::{decode_hex, encode_hex, parse_vectors};
use cribble_testkit::memory::{Metered, whole_or_out_of_memory};
use std::{
  alloc::Global,
  format,
  string::{String, ToString},
  vec,
};

struct Rng(u64);

impl Rng {
  fn next_u64(&mut self) -> u64 {
    self.0 = self
      .0
      .wrapping_mul(6_364_136_223_846_793_005)
      .wrapping_add(1_442_695_040_888_963_407);
    self.0
  }

  fn next_usize(&mut self, bound: usize) -> usize {
    ((self.next_u64() >> 16) as usize) % bound
  }

  fn next_u8(&mut self) -> u8 {
    (self.next_u64() >> 56) as u8
  }
}

/// Independent oracle converting plain decimal text directly to PostgreSQL's shortest binary
/// `numeric` wire bytes, sharing no code with `pg::numeric`.
fn oracle_encode_text(text: &str) -> Vec<u8> {
  let (negative, unsigned) = match text.strip_prefix('-') {
    Some(rest) => (true, rest),
    None => (false, text),
  };
  let (whole_raw, frac_raw) = match unsigned.split_once('.') {
    Some((w, f)) => (w, f),
    None => (unsigned, ""),
  };
  let dscale = u16::try_from(frac_raw.len()).unwrap();
  let whole_trimmed = whole_raw.trim_start_matches('0');

  // Pad whole part on the left to a multiple of 4 digits, and fractional part on the right to a
  // multiple of 4 digits, keeping alignment fixed at the decimal point.
  let whole_pad = (4 - (whole_trimmed.len() % 4)) % 4;
  let frac_pad = (4 - (frac_raw.len() % 4)) % 4;
  let mut whole_padded = "0".repeat(whole_pad);
  whole_padded.push_str(whole_trimmed);
  let mut frac_padded = frac_raw.to_string();
  frac_padded.push_str(&"0".repeat(frac_pad));

  let whole_group_count = whole_padded.len() / 4;
  let mut groups: Vec<u16> = Vec::new();
  for chunk in whole_padded.as_bytes().as_chunks::<4>().0 {
    let val = u16::from(chunk[0] - b'0') * 1000
      + u16::from(chunk[1] - b'0') * 100
      + u16::from(chunk[2] - b'0') * 10
      + u16::from(chunk[3] - b'0');
    groups.push(val);
  }
  for chunk in frac_padded.as_bytes().as_chunks::<4>().0 {
    let val = u16::from(chunk[0] - b'0') * 1000
      + u16::from(chunk[1] - b'0') * 100
      + u16::from(chunk[2] - b'0') * 10
      + u16::from(chunk[3] - b'0');
    groups.push(val);
  }

  let Some(first_nz) = groups.iter().position(|&g| g != 0) else {
    let mut out = Vec::with_capacity(8);
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0i16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&dscale.to_be_bytes());
    return out;
  };
  let last_nz = groups.iter().rposition(|&g| g != 0).unwrap();
  let used = &groups[first_nz..=last_nz];
  let weight = i16::try_from(whole_group_count as i32 - 1 - first_nz as i32).unwrap();
  let ndigits = u16::try_from(used.len()).unwrap();
  let sign = if negative { SIGN_NEG } else { SIGN_POS };

  let mut out = Vec::with_capacity(8 + used.len() * 2);
  out.extend_from_slice(&ndigits.to_be_bytes());
  out.extend_from_slice(&weight.to_be_bytes());
  out.extend_from_slice(&sign.to_be_bytes());
  out.extend_from_slice(&dscale.to_be_bytes());
  for &g in used {
    out.extend_from_slice(&g.to_be_bytes());
  }
  out
}

#[test]
fn numeric_vectors_match_postgres() {
  let mut count = 0usize;
  for (kind, label, hex) in parse_vectors() {
    if kind != "numeric" {
      continue;
    }
    let bytes = decode_hex(hex);
    if matches!(label, "NaN" | "Infinity" | "-Infinity") {
      let mut scratch = Scratch::new_in(Global);
      assert_eq!(
        read_numeric(&bytes, 1_000, &mut scratch),
        Err(ReadError::NotFinite),
        "{label}"
      );
    } else {
      let parsed = NumberBuf::parse(label, u32::MAX).unwrap();
      let mut out = Vec::new();
      write_numeric(parsed.as_number(), &mut out).unwrap();
      assert_eq!(encode_hex(&out), hex, "{label}");
      assert_eq!(out, oracle_encode_text(label), "{label}");

      let mut scratch = Scratch::new_in(Global);
      let read = read_numeric(&bytes, 1_000, &mut scratch).unwrap();
      assert_eq!(read, parsed.as_number(), "{label}");
      assert_eq!(read.scale(), parsed.as_number().scale(), "{label}");
    }
    count += 1;
  }
  assert_eq!(count, 15);
}

#[test]
fn zero_has_no_sign_or_digits() {
  for scale in [0u16, 1, 2, 4, 40, MAX_SCALE] {
    let mut out = Vec::new();
    write_numeric(Number::int(0).over(scale), &mut out).unwrap();
    let mut expected = vec![0, 0, 0, 0, 0, 0];
    expected.extend_from_slice(&scale.to_be_bytes());
    assert_eq!(out, expected, "scale {scale}");

    let mut scratch = Scratch::new_in(Global);
    let read = read_numeric(&out, u32::from(scale), &mut scratch).unwrap();
    assert_eq!(read, Number::int(0));
    assert_eq!(read.scale(), scale);
  }
}

#[test]
fn random_numbers_round_trip_and_scale_law() {
  let mut rng = Rng(0x517c_c1b7_2722_0a95);
  let check_text = |text: &str, extra_zeros: usize| {
    let parsed = NumberBuf::parse(text, u32::MAX).unwrap();
    let n = parsed.as_number();
    let mut out = Vec::new();
    write_numeric(n, &mut out).unwrap();
    let oracle = oracle_encode_text(text);
    assert_eq!(out, oracle, "write mismatch for {text}");

    let max_digits = (text.len() as u32) + 8;
    let mut scratch = Scratch::new_in(Global);
    let read = read_numeric(&out, max_digits, &mut scratch).unwrap();
    assert_eq!(read, n, "value mismatch for {text}");
    assert_eq!(read.scale(), n.scale(), "scale mismatch for {text}");

    // Equal values of two scales differ in the shown scale (bytes 6..8) alone.
    let mut alt = String::from(text);
    if !alt.contains('.') {
      alt.push('.');
    }
    for _ in 0..extra_zeros {
      alt.push('0');
    }
    let parsed_alt = NumberBuf::parse(&alt, u32::MAX).unwrap();
    let mut out_alt = Vec::new();
    write_numeric(parsed_alt.as_number(), &mut out_alt).unwrap();
    assert_eq!(
      out.len(),
      out_alt.len(),
      "length differed for {text} vs {alt}"
    );
    assert_eq!(
      &out[..6],
      &out_alt[..6],
      "header differed for {text} vs {alt}"
    );
    assert_ne!(
      &out[6..8],
      &out_alt[6..8],
      "dscale equal for {text} vs {alt}"
    );
    assert_eq!(
      &out[8..],
      &out_alt[8..],
      "digits differed for {text} vs {alt}"
    );
  };

  // Every scale from 0 to 40, with digit lengths from 0 to 300.
  for scale in 0..=40usize {
    for case in 0..16 {
      let digits_len = match case {
        0 => 0,
        1 => 1,
        2 => 4,
        3 => 19,
        4 => 38,
        5 => 39,
        6 => 40,
        _ => rng.next_usize(301),
      };
      let mut text = String::new();
      if rng.next_usize(2) == 0 && digits_len > 0 {
        text.push('-');
      }
      if digits_len == 0 {
        text.push('0');
        if scale > 0 {
          text.push('.');
          for _ in 0..scale {
            text.push('0');
          }
        }
      } else {
        let mut digits = String::with_capacity(digits_len);
        for i in 0..digits_len {
          let d = if i == 0 || i + 1 == digits_len {
            b"00159"[rng.next_usize(5)]
          } else {
            b"0000123456789"[rng.next_usize(13)]
          };
          digits.push(char::from(d));
        }
        if scale == 0 {
          text.push_str(&digits);
        } else if digits.len() <= scale {
          text.push_str("0.");
          for _ in 0..(scale - digits.len()) {
            text.push('0');
          }
          text.push_str(&digits);
        } else {
          let split = digits.len() - scale;
          text.push_str(&digits[..split]);
          text.push('.');
          text.push_str(&digits[split..]);
        }
      }
      check_text(&text, 1 + rng.next_usize(7));
    }
  }

  // Exact i128 boundaries and one step past them.
  for text in [
    "-170141183460469231731687303715884105729",
    "-170141183460469231731687303715884105728",
    "-170141183460469231731687303715884105727",
    "170141183460469231731687303715884105727",
    "170141183460469231731687303715884105728",
    "-17014118346046923173168730371588410572.8",
    "17014118346046923173168730371588410572.7",
    "0.170141183460469231731687303715884105728",
    "-0.170141183460469231731687303715884105729",
  ] {
    check_text(text, 1 + rng.next_usize(7));
  }

  // 5,000-digit numbers (whole, mixed, and deep fractional).
  for (negative, whole_len, frac_len) in [
    (false, 5_000, 0),
    (true, 4_960, 40),
    (false, 2_500, 2_500),
    (true, 0, 5_000),
  ] {
    let mut text = String::with_capacity(whole_len + frac_len + 3);
    if negative {
      text.push('-');
    }
    if whole_len == 0 {
      text.push('0');
    } else {
      text.push(char::from(b'1' + (rng.next_usize(9) as u8)));
      for _ in 1..whole_len {
        text.push(char::from(b'0' + (rng.next_usize(10) as u8)));
      }
    }
    if frac_len > 0 {
      text.push('.');
      for i in 0..frac_len {
        let d = if i + 1 == frac_len {
          b'1' + (rng.next_usize(9) as u8)
        } else {
          b'0' + (rng.next_usize(10) as u8)
        };
        text.push(char::from(d));
      }
    }
    check_text(&text, 1 + rng.next_usize(7));
  }
}

#[test]
fn i128_path_does_not_allocate() {
  let none = Metered::granting(0);
  let mut scratch = Scratch::new_in(&none);
  let cases = [
    Number::int(0),
    Number::int(0).over(8),
    Number::int(1),
    Number::int(-1),
    Number::int(15).over(1),
    Number::int(150).over(2),
    Number::int(642_505).over(1),
    Number::int(-1).over(8),
    Number::int(123_456_789).over(1),
    Number::int(i128::MIN),
    Number::int(i128::MIN).over(1),
    Number::int(i128::MAX),
    Number::int(i128::MAX).over(3),
    Number::int(5).over(MAX_SCALE),
  ];

  // Pre-size output once so write_numeric itself makes zero allocations.
  let out_alloc = Metered::granting(1);
  let mut out = Vec::new_in(&out_alloc);
  out.try_reserve_exact(64).unwrap();
  assert_eq!(out_alloc.asked(), 1);

  for n in cases {
    out.clear();
    write_numeric(n, &mut out).unwrap();
    assert_eq!(out_alloc.asked(), 1, "write allocated for i128");
    let read = read_numeric(&out, 20_000, &mut scratch).unwrap();
    assert_eq!(read, n);
    assert_eq!(read.scale(), n.scale());
    assert_eq!(none.asked(), 0, "read allocated for i128");
  }
}

#[test]
fn leading_and_trailing_zero_groups_are_accepted() {
  // 1.5 with two leading zero groups and two trailing zero groups:
  // ndigits=6, weight=2, sign=0, dscale=1, digits=[0, 0, 1, 5000, 0, 0]
  let mut padded = Vec::new();
  padded.extend_from_slice(&6u16.to_be_bytes());
  padded.extend_from_slice(&2i16.to_be_bytes());
  padded.extend_from_slice(&SIGN_POS.to_be_bytes());
  padded.extend_from_slice(&1u16.to_be_bytes());
  for d in [0u16, 0, 1, 5000, 0, 0] {
    padded.extend_from_slice(&d.to_be_bytes());
  }
  let mut scratch = Scratch::new_in(Global);
  let read = read_numeric(&padded, 20, &mut scratch).unwrap();
  assert_eq!(read, Number::int(15).over(1));
  assert_eq!(read.scale(), 1);

  // All-zero groups with negative sign normalize to zero with dscale preserved.
  let mut neg_zero = Vec::new();
  neg_zero.extend_from_slice(&3u16.to_be_bytes());
  neg_zero.extend_from_slice(&1i16.to_be_bytes());
  neg_zero.extend_from_slice(&SIGN_NEG.to_be_bytes());
  neg_zero.extend_from_slice(&3u16.to_be_bytes());
  for d in [0u16, 0, 0] {
    neg_zero.extend_from_slice(&d.to_be_bytes());
  }
  let read = read_numeric(&neg_zero, 20, &mut scratch).unwrap();
  assert_eq!(read, Number::int(0).over(3));
  assert_eq!(read.scale(), 3);
}

#[test]
fn digit_limit_counts_weight_and_scale_before_allocating() {
  // 10^131068 encoded in 10 bytes: ndigits=1, weight=32767 (0x7fff), sign=0, dscale=0, digit=1.
  let huge = decode_hex("00017fff000000000001");
  let none = Metered::granting(0);
  let mut scratch = Scratch::new_in(&none);
  assert_eq!(
    read_numeric(&huge, 100, &mut scratch),
    Err(ReadError::Digits)
  );
  assert_eq!(
    read_numeric(&huge, 131_071, &mut scratch),
    Err(ReadError::Digits)
  );
  assert_eq!(none.asked(), 0);

  // Weight 16 => 17 whole groups => 68 whole digits; dscale 5 => 73 bound digits.
  let medium = decode_hex("00010010000000050001");
  assert_eq!(
    read_numeric(&medium, 72, &mut scratch),
    Err(ReadError::Digits)
  );
  assert_eq!(none.asked(), 0);

  let mut global_scratch = Scratch::new_in(Global);
  let read = read_numeric(&medium, 73, &mut global_scratch).unwrap();
  assert_eq!(read.scale(), 5);
}

#[test]
fn numeric_strict_validation_and_limits() {
  // Write scale limit: 16,383 allowed, 16,384 refused without touching output.
  let mut out = vec![0xaa, 0xbb];
  assert_eq!(
    write_numeric(Number::int(0).over(16_384), &mut out),
    Err(WriteError::Scale)
  );
  assert_eq!(out, [0xaa, 0xbb]);
  assert_eq!(
    write_numeric(Number::int(1).over(16_384), &mut out),
    Err(WriteError::Scale)
  );
  assert_eq!(out, [0xaa, 0xbb]);

  // Write whole-digit limit: > 131,072 whole digits refused before allocating.
  struct HugeLimbs(usize);

  impl Limbs for HugeLimbs {
    fn negative(&self) -> bool {
      false
    }

    fn limbs(&self) -> usize {
      self.0
    }

    fn limb(&self, i: usize) -> u64 {
      u64::from(i + 1 == self.0)
    }
  }

  let none = Metered::granting(0);
  let mut empty = Vec::new_in(&none);
  let huge = HugeLimbs(7_000); // > 133,000 decimal digits
  assert_eq!(
    write_numeric(Number::wide(&huge), &mut empty),
    Err(WriteError::Digits)
  );
  assert_eq!(none.asked(), 0);
  assert!(empty.is_empty());

  // Read strict validation errors.
  let mut scratch = Scratch::new_in(Global);

  // Truncated header and mismatched ndigits length
  assert_eq!(
    read_numeric(&[0; 7], 100, &mut scratch),
    Err(ReadError::Length)
  );
  assert_eq!(
    read_numeric(&decode_hex("0001000000000000"), 100, &mut scratch),
    Err(ReadError::Length)
  );
  assert_eq!(
    read_numeric(&decode_hex("000000000000000000"), 100, &mut scratch),
    Err(ReadError::Length)
  );

  // Unknown sign words
  for bad_sign in ["0001", "2000", "8000", "e000", "ffff"] {
    let bytes = decode_hex(&format!("00000000{bad_sign}0000"));
    assert_eq!(
      read_numeric(&bytes, 100, &mut scratch),
      Err(ReadError::Sign),
      "{bad_sign}"
    );
  }

  // Special signs with matching non-zero digit counts are still non-finite (e.g. a legacy NaN).
  for hex in [
    "00010000c00000000000",
    "00010000d00000000000",
    "00010000f00000000000",
  ] {
    assert_eq!(
      read_numeric(&decode_hex(hex), 100, &mut scratch),
      Err(ReadError::NotFinite),
      "{hex}"
    );
  }
  // A special sign whose declared digit count does not match the body length is still malformed.
  assert_eq!(
    read_numeric(&decode_hex("00010000c0000000"), 100, &mut scratch),
    Err(ReadError::Length)
  );

  // dscale > 0x3fff
  assert_eq!(
    read_numeric(&decode_hex("0000000000004000"), 100_000, &mut scratch),
    Err(ReadError::Scale)
  );

  // Digit >= 10000
  assert_eq!(
    read_numeric(&decode_hex("00010000000000002710"), 100, &mut scratch),
    Err(ReadError::Digit)
  );
  assert_eq!(
    read_numeric(&decode_hex("0001000000000000ffff"), 100, &mut scratch),
    Err(ReadError::Digit)
  );

  // Shown scale smaller than the last non-zero digit inside its group
  for (digit, bad_dscale, ok_dscale) in [
    (5000u16, 0u16, 1u16),
    (5100, 1, 2),
    (5120, 2, 3),
    (5123, 3, 4),
  ] {
    let make = |dscale: u16| {
      let mut b = Vec::new();
      b.extend_from_slice(&1u16.to_be_bytes());
      b.extend_from_slice(&(-1i16).to_be_bytes());
      b.extend_from_slice(&SIGN_POS.to_be_bytes());
      b.extend_from_slice(&dscale.to_be_bytes());
      b.extend_from_slice(&digit.to_be_bytes());
      b
    };
    assert_eq!(
      read_numeric(&make(bad_dscale), 100, &mut scratch),
      Err(ReadError::Scale),
      "digit {digit} dscale {bad_dscale}"
    );
    assert!(read_numeric(&make(ok_dscale), 100, &mut scratch).is_ok());
  }
}

#[test]
fn numeric_mutated_and_random_bytes() {
  let mut rng = Rng(0xd1b5_4a32_d192_ed03);
  let metered = Metered::granting_all();

  for (kind, _, hex) in parse_vectors() {
    if kind != "numeric" {
      continue;
    }
    let bytes = decode_hex(hex);
    for len in 0..bytes.len() {
      let mut scratch = Scratch::new_in(&metered);
      let _ = read_numeric(&bytes[..len], 200, &mut scratch);
    }
    for extra in [1usize, 2, 4] {
      let mut longer = bytes.clone();
      longer.resize(bytes.len() + extra, 0);
      let mut scratch = Scratch::new_in(&metered);
      let _ = read_numeric(&longer, 200, &mut scratch);
    }
    for i in 0..bytes.len() {
      for mask in [0x01u8, 0x40, 0x80, 0xff] {
        let mut mutated = bytes.clone();
        mutated[i] ^= mask;
        let mut scratch = Scratch::new_in(&metered);
        let _ = read_numeric(&mutated, 200, &mut scratch);
      }
    }
  }

  for _ in 0..2_000 {
    let len = rng.next_usize(65);
    let buf: Vec<u8> = (0..len).map(|_| rng.next_u8()).collect();
    let mut scratch = Scratch::new_in(&metered);
    if let Ok(n) = read_numeric(&buf, 200, &mut scratch) {
      let mut re = Vec::new_in(&metered);
      write_numeric(n, &mut re).unwrap();
      let mut scratch2 = Scratch::new_in(&metered);
      let reread = read_numeric(&re, 200, &mut scratch2).unwrap();
      assert_eq!(reread, n);
      assert_eq!(reread.scale(), n.scale());
    }
  }

  assert_eq!(metered.held(), 0);
}

#[test]
fn numeric_failing_allocator_leaves_output_unchanged() {
  let wide_text = format!("-{}.{}", "1234567890".repeat(8), "9876543210".repeat(2));
  let wide = NumberBuf::parse(&wide_text, u32::MAX).unwrap();
  let mut wire = Vec::new();
  write_numeric(wide.as_number(), &mut wire).unwrap();

  // Wide write: every single allocation request failing returns OutOfMemory and leaves out unchanged.
  let all = Metered::granting_all();
  let mut baseline = Vec::new_in(&all);
  baseline.try_reserve_exact(4).unwrap();
  baseline.extend_from_slice(b"KEEP");
  let prefix_asks = all.asked();
  write_numeric(wide.as_number(), &mut baseline).unwrap();
  let total_asks = all.asked();
  assert!(total_asks > prefix_asks);
  drop(baseline);
  assert_eq!(all.held(), 0);

  for fail_at in prefix_asks..total_asks {
    for memory in [Metered::without(fail_at), Metered::granting(fail_at)] {
      let mut out = Vec::new_in(&memory);
      out.try_reserve_exact(4).unwrap();
      out.extend_from_slice(b"KEEP");
      assert_eq!(
        write_numeric(wide.as_number(), &mut out),
        Err(WriteError::OutOfMemory),
        "fail_at={fail_at}"
      );
      assert_eq!(out.as_slice(), b"KEEP", "fail_at={fail_at}");
      drop(out);
      assert_eq!(memory.held(), 0, "leak at fail_at={fail_at}");
    }
  }

  // Wide read: whole_or_out_of_memory exercises every single failure point and size cap.
  let read_asks = whole_or_out_of_memory(|memory| {
    let mut scratch = Scratch::new_in(memory);
    match read_numeric(&wire, 200, &mut scratch) {
      Ok(n) => format!("ok:{}", n.scale()),
      Err(err) => format!("{err:?}"),
    }
  });
  assert!(read_asks > 0);

  // Small (i128) write with failing output growth leaves sentinel prefix intact.
  let fixed = Metered::granting(1);
  let mut out = Vec::new_in(&fixed);
  out.try_reserve_exact(4).unwrap();
  out.extend_from_slice(b"KEEP");
  assert_eq!(
    write_numeric(Number::int(642_505).over(1), &mut out),
    Err(WriteError::OutOfMemory)
  );
  assert_eq!(out.as_slice(), b"KEEP");
  drop(out);
  assert_eq!(fixed.held(), 0);
}
