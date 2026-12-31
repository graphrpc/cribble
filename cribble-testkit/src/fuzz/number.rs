//! Fuzz harness for decimal number parsing and comparison against an independent digit oracle.
use super::Cursor;
use crate::memory::Metered;
use cribble::{BadNumber, Number, NumberBuf};
use std::cmp::Ordering;

/// Independent representation of a decimal number by its stripped sign, integer digits, and
/// fractional digits. Uses pure string slices with no numeric types from `cribble`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OracleDec<'a> {
  neg: bool,
  whole: &'a str,
  frac: &'a str,
}

/// Parses plain decimal text under the exact documented grammar of `NumberBuf::parse`: optional
/// leading `-`, non-empty ASCII digits, optional `.` followed by non-empty ASCII digits, at most
/// `u16::MAX` fractional digits, and total digit count at most `max_digits`.
fn oracle_parse(text: &str, max_digits: u32) -> Result<OracleDec<'_>, BadNumber> {
  let (neg, rest) = match text.strip_prefix('-') {
    Some(r) => (true, r),
    None => (false, text),
  };
  let (whole, frac) = match rest.split_once('.') {
    Some((_, "")) => return Err(BadNumber::Form),
    Some(parts) => parts,
    None => (rest, ""),
  };
  if whole.is_empty() {
    return Err(BadNumber::Form);
  }
  if frac.len() > usize::from(u16::MAX) {
    return Err(BadNumber::Digits);
  }
  if whole.len() + frac.len() > max_digits as usize {
    return Err(BadNumber::Digits);
  }
  if !whole
    .bytes()
    .chain(frac.bytes())
    .all(|b| b.is_ascii_digit())
  {
    return Err(BadNumber::Form);
  }
  let whole = whole.trim_start_matches('0');
  let frac = frac.trim_end_matches('0');
  let zero = whole.is_empty() && frac.is_empty();
  Ok(OracleDec {
    neg: neg && !zero,
    whole,
    frac,
  })
}

impl Ord for OracleDec<'_> {
  fn cmp(&self, other: &Self) -> Ordering {
    match (self.neg, other.neg) {
      (true, false) => Ordering::Less,
      (false, true) => Ordering::Greater,
      (neg, _) => {
        let mag = self
          .whole
          .len()
          .cmp(&other.whole.len())
          .then_with(|| self.whole.cmp(other.whole))
          .then_with(|| self.frac.cmp(other.frac));
        if neg { mag.reverse() } else { mag }
      }
    }
  }
}

impl PartialOrd for OracleDec<'_> {
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

/// Reinterprets the digits of a parsed decimal as a coefficient over `10^new_scale` into a fresh
/// owned decimal text so `Number::over(new_scale)` can be checked independently.
fn over_text(text: &str, new_scale: u16) -> String {
  let (neg, rest) = match text.strip_prefix('-') {
    Some(r) => (true, r),
    None => (false, text),
  };
  let (whole, frac) = match rest.split_once('.') {
    Some(parts) => parts,
    None => (rest, ""),
  };
  let mut digits = String::with_capacity(whole.len() + frac.len());
  digits.push_str(whole);
  digits.push_str(frac);
  let scale = usize::from(new_scale);
  let mut out = String::with_capacity(digits.len() + scale + 4);
  if neg {
    out.push('-');
  }
  if scale == 0 {
    out.push_str(&digits);
  } else if scale < digits.len() {
    let split = digits.len() - scale;
    out.push_str(&digits[..split]);
    out.push('.');
    out.push_str(&digits[split..]);
  } else {
    out.push_str("0.");
    for _ in 0..(scale - digits.len()) {
      out.push('0');
    }
    out.push_str(&digits);
  }
  out
}

fn check_pair(a_text: &str, b_text: &str, max_digits: u32, scale_a: u16, scale_b: u16) {
  let meter = Metered::granting_all();
  let oa = oracle_parse(a_text, max_digits);
  let ob = oracle_parse(b_text, max_digits);
  let la = NumberBuf::parse_in(a_text, max_digits, &meter);
  let lb = NumberBuf::parse_in(b_text, max_digits, &meter);

  assert_eq!(
    la.as_ref().err(),
    oa.as_ref().err(),
    "parse mismatch for {a_text:?} (max {max_digits})"
  );
  assert_eq!(
    lb.as_ref().err(),
    ob.as_ref().err(),
    "parse mismatch for {b_text:?} (max {max_digits})"
  );

  if let (Ok(la), Ok(lb), Ok(oa), Ok(ob)) = (la, lb, oa, ob) {
    let na = la.as_number();
    let nb = lb.as_number();
    let want = oa.cmp(&ob);

    assert_eq!(
      na.cmp(&nb),
      want,
      "ordering mismatch: {a_text:?} vs {b_text:?}"
    );
    assert_eq!(
      nb.cmp(&na),
      want.reverse(),
      "antisymmetry mismatch: {b_text:?} vs {a_text:?}"
    );
    assert_eq!(
      na == nb,
      want == Ordering::Equal,
      "equality mismatch: {a_text:?} vs {b_text:?}"
    );
    assert_eq!(na.cmp(&na), Ordering::Equal);
    assert_eq!(nb.cmp(&nb), Ordering::Equal);

    // Rescaling law: `Number::over(k)` keeps the same coefficient over `10^k`.
    let a_over_text = over_text(a_text, scale_a);
    let b_over_text = over_text(b_text, scale_b);
    let big_limit = u32::try_from(a_over_text.len().max(b_over_text.len())).unwrap_or(1024);
    let osa = oracle_parse(&a_over_text, big_limit).expect("valid rescaled decimal");
    let osb = oracle_parse(&b_over_text, big_limit).expect("valid rescaled decimal");
    let nsa: Number<'_> = na.over(scale_a);
    let nsb: Number<'_> = nb.over(scale_b);
    assert_eq!(nsa.scale(), scale_a);
    assert_eq!(nsb.scale(), scale_b);
    assert_eq!(
      nsa.cmp(&nsb),
      osa.cmp(&osb),
      "over mismatch: ({a_text:?} over {scale_a}) vs ({b_text:?} over {scale_b})"
    );

    drop(la);
    drop(lb);
  }
  assert_eq!(meter.held(), 0, "number parse leaked bytes");
}

fn draw_decimal(c: &mut Cursor<'_>) -> String {
  let neg = c.flag();
  let lead_zeros = c.below(4);
  let whole_len = 1 + c.below(48);
  let has_frac = c.flag();
  let frac_lead_zeros = if has_frac { c.below(16) } else { 0 };
  let frac_len = if has_frac { 1 + c.below(32) } else { 0 };
  let trail_zeros = if has_frac { c.below(5) } else { 0 };

  let mut out = String::with_capacity(
    usize::from(neg) + lead_zeros + whole_len + 1 + frac_lead_zeros + frac_len + trail_zeros,
  );
  if neg {
    out.push('-');
  }
  for _ in 0..lead_zeros {
    out.push('0');
  }
  let special = c.below(6);
  for _ in 0..whole_len {
    let d = match special {
      0 => b'0',
      1 => b'9',
      _ => b'0' + (c.byte() % 10),
    };
    out.push(char::from(d));
  }
  if has_frac {
    out.push('.');
    for _ in 0..frac_lead_zeros {
      out.push('0');
    }
    for _ in 0..frac_len {
      let d = match special {
        0 => b'0',
        1 => b'9',
        _ => b'0' + (c.byte() % 10),
      };
      out.push(char::from(d));
    }
    for _ in 0..trail_zeros {
      out.push('0');
    }
  }
  out
}

/// Fuzzes decimal number parsing and comparison: two decimal texts must compare identically to
/// their digits, including sign, leading/trailing zeros, multi-limb magnitudes, and scale shifts.
pub fn number(data: &[u8]) {
  // 1. Raw byte split: tests arbitrary strings (including malformed decimal forms and boundary
  //    limits) directly against the independent grammar and digit oracle.
  if let Ok(text) = std::str::from_utf8(data) {
    let (a, b) = match text.split_once('\n').or_else(|| text.split_once(',')) {
      Some(pair) => pair,
      None => {
        let mut mid = text.len() / 2;
        while mid > 0 && !text.is_char_boundary(mid) {
          mid -= 1;
        }
        text.split_at(mid)
      }
    };
    let cap = u32::try_from(a.len().max(b.len()).min(1024)).unwrap_or(1024);
    check_pair(a, b, cap, 0, 0);
    if cap > 0 {
      check_pair(a, b, cap / 2, 0, 0);
    }
  }

  // 2. Structured decimal pair generator: concentrates on multi-limb values, wide scales, zero
  //    spellings, and near-equal magnitudes.
  let mut c = Cursor::new(data);
  let mode = c.below(4);
  let a = draw_decimal(&mut c);
  let b = match mode {
    0 => {
      // Same digits with extra leading/trailing zeros or toggled sign (exercises `-0.0 == 0`).
      let mut tweaked = a.clone();
      if c.flag() {
        if let Some(stripped) = tweaked.strip_prefix('-') {
          tweaked = String::from(stripped);
        } else {
          tweaked.insert(0, '-');
        }
      }
      if tweaked.contains('.') {
        for _ in 0..c.below(6) {
          tweaked.push('0');
        }
      } else if c.flag() {
        tweaked.push_str(".000");
      }
      tweaked
    }
    1 => {
      // Nearby magnitude: perturb one digit of `a`.
      let mut bytes = a.clone().into_bytes();
      let digit_positions: Vec<usize> = bytes
        .iter()
        .enumerate()
        .filter_map(|(i, b)| b.is_ascii_digit().then_some(i))
        .collect();
      if !digit_positions.is_empty() {
        let pos = digit_positions[c.below(digit_positions.len())];
        bytes[pos] = b'0' + (c.byte() % 10);
      }
      String::from_utf8(bytes).expect("still ASCII")
    }
    _ => draw_decimal(&mut c),
  };

  let max_digits = 256;
  let shift_a = c.u16() % 64;
  let shift_b = c.u16() % 64;
  check_pair(&a, &b, max_digits, shift_a, shift_b);
}
