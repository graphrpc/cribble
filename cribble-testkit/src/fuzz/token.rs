//! Fuzz harness for page token decoding and canonical uniqueness.
use super::Cursor;
use crate::memory::Metered;
use cribble::{
  Gate, Holds, Limbs, Limit, Limits, Nanos, Number, NumberBuf, Rejection, Request, Scalar, Seal,
  SealError, Settings, SortKey, Take, kind, ops,
};

/// A scalar carrying an instant in nanoseconds (`KindName::Time`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Instant(Nanos);

impl Scalar for Instant {
  type Value = Self;
  type Kind = kind::Time;
  type Ops = ops::Ordered;

  fn lower(v: &Self) -> Nanos {
    v.0
  }
}

/// A bounded decimal scalar with scale up to 4 (`KindName::Number`, non-zero scale).
#[derive(Clone)]
struct Dec(NumberBuf);

impl Scalar for Dec {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;
  const HOLDS: Holds = Holds::decimal(18, 4);

  fn lower(v: &Self) -> Number<'_> {
    v.0.as_number()
  }
}

/// An entity whose sortable members span all six token value kinds, nullable and non-null.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct TokenRow {
  #[cribble(key)]
  id: i64,
  flag: bool,
  opt_flag: Option<bool>,
  ratio: f64,
  opt_ratio: Option<f64>,
  dec: Dec,
  opt_dec: Option<Dec>,
  when: Instant,
  opt_when: Option<Instant>,
  #[cribble(max = 64)]
  label: String,
  #[cribble(max = 64)]
  opt_label: Option<String>,
  #[cribble(bytes, max = 64)]
  raw: Vec<u8>,
  #[cribble(nullable(bytes), max = 64)]
  opt_raw: Option<Vec<u8>>,
}

impl TokenRow {
  fn sample() -> Self {
    Self {
      id: 1,
      flag: true,
      opt_flag: Some(false),
      ratio: 1.5,
      opt_ratio: None,
      dec: Dec(NumberBuf::parse("12.34", 32).expect("valid")),
      opt_dec: None,
      when: Instant(Nanos::new(1_000_000)),
      opt_when: None,
      label: String::from("a"),
      opt_label: None,
      raw: vec![1, 2],
      opt_raw: None,
    }
  }
}

/// Simple authenticated seal (8-byte tag over `bind` + plaintext) for exercising sealed tokens.
struct TestSeal([u8; 8]);

impl TestSeal {
  fn tag(&self, bind: &[u8], body: &[u8]) -> [u8; 8] {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for chunk in [&self.0[..], bind, body] {
      for &b in chunk {
        h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
      }
    }
    h.to_be_bytes()
  }
}

impl Seal for TestSeal {
  fn hides(&self) -> bool {
    false
  }

  fn overhead(&self) -> usize {
    8
  }

  fn seal(&self, bind: &[u8], buf: &mut [u8], len: usize) -> Result<usize, SealError> {
    let tag = self.tag(bind, &buf[..len]);
    let end = len.checked_add(8).ok_or(SealError)?;
    if end > buf.len() {
      return Err(SealError);
    }
    buf[len..end].copy_from_slice(&tag);
    Ok(end)
  }

  fn open(&self, bind: &[u8], buf: &mut [u8]) -> Result<usize, SealError> {
    if buf.len() < 8 {
      return Err(SealError);
    }
    let len = buf.len() - 8;
    let expected = self.tag(bind, &buf[..len]);
    if buf[len..] == expected {
      Ok(len)
    } else {
      Err(SealError)
    }
  }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64_encode(bytes: &[u8]) -> String {
  let mut out = Vec::with_capacity(bytes.len() + bytes.len().div_ceil(3));
  for chunk in bytes.chunks(3) {
    let mut g = [0u8; 4];
    g[..chunk.len()].copy_from_slice(chunk);
    let bits = u32::from_be_bytes(g);
    for k in 0..=chunk.len() {
      out.push(B64[((bits >> (26 - 6 * k)) & 0x3f) as usize]);
    }
  }
  String::from_utf8(out).expect("ASCII")
}

fn b64_decode(text: &str) -> Option<Vec<u8>> {
  fn val(b: u8) -> Option<u8> {
    match b {
      b'A'..=b'Z' => Some(b - b'A'),
      b'a'..=b'z' => Some(b - b'a' + 26),
      b'0'..=b'9' => Some(b - b'0' + 52),
      b'-' => Some(62),
      b'_' => Some(63),
      _ => None,
    }
  }
  let bytes = text.as_bytes();
  let mut last = 0u8;
  for &b in bytes {
    last = val(b)?;
  }
  let (idle, rem_bytes) = match bytes.len() % 4 {
    0 => (0, 0),
    1 => return None,
    2 => (0b1111, 1),
    _ => (0b11, 2),
  };
  if last & idle != 0 {
    return None;
  }
  let mut out = Vec::with_capacity(bytes.len() / 4 * 3 + rem_bytes);
  for chunk in bytes.chunks(4) {
    let mut bits = 0u32;
    for (i, &b) in chunk.iter().enumerate() {
      bits |= u32::from(val(b)?) << (26 - 6 * i);
    }
    let arr = bits.to_be_bytes();
    out.extend_from_slice(&arr[..chunk.len() - 1]);
  }
  Some(out)
}

#[derive(Clone, Copy)]
enum KeySpec {
  Bool { nullable: bool },
  Float { nullable: bool },
  Number { nullable: bool, max_bytes: usize },
  Time { nullable: bool },
  Text { nullable: bool },
  Bytes { nullable: bool },
}

enum ParsedVal {
  Null,
  Bool(bool),
  Float(f64),
  Number(NumberBuf),
  Time(Nanos),
  Text(String),
  Bytes(Vec<u8>),
}

/// Converts shortest big-endian two's complement bytes into `(negative, unsigned_be_magnitude)`.
fn be_magnitude(be: &[u8]) -> (bool, Vec<u8>) {
  if be.is_empty() {
    return (false, Vec::new());
  }
  let neg = be[0] & 0x80 != 0;
  if !neg {
    return (false, be.to_vec());
  }
  let mut mag: Vec<u8> = be.iter().map(|&b| !b).collect();
  let mut carry = 1u16;
  for byte in mag.iter_mut().rev() {
    let sum = u16::from(*byte) + carry;
    *byte = sum as u8;
    carry = sum >> 8;
  }
  if carry != 0 {
    mag.insert(0, carry as u8);
  }
  (true, mag)
}

fn be_is_divisible_by_10(be: &[u8]) -> bool {
  if be.is_empty() {
    return true;
  }
  let (_, mag) = be_magnitude(be);
  let rem = mag.iter().fold(0u32, |r, &b| (r * 256 + u32::from(b)) % 10);
  rem == 0
}

fn be_to_i128(be: &[u8]) -> Option<i128> {
  if be.len() > 16 {
    return None;
  }
  if be.is_empty() {
    return Some(0);
  }
  let fill = if be[0] & 0x80 != 0 { 0xff } else { 0x00 };
  let mut buf = [fill; 16];
  buf[16 - be.len()..].copy_from_slice(be);
  Some(i128::from_be_bytes(buf))
}

/// Wraps canonical big-endian two's complement bytes as `Limbs` so decoded token numbers are
/// constructed in `O(be.len())` time even for `scale = u16::MAX`.
struct BeLimbs<'a>(&'a [u8]);

impl Limbs for BeLimbs<'_> {
  fn negative(&self) -> bool {
    self.0.first().is_some_and(|b| b & 0x80 != 0)
  }

  fn limbs(&self) -> usize {
    self.0.len().div_ceil(8)
  }

  fn limb(&self, i: usize) -> u64 {
    let sign = if self.negative() { u64::MAX } else { 0 };
    if i >= self.limbs() {
      return sign;
    }
    let mut out = sign.to_le_bytes();
    for (o, &b) in out.iter_mut().zip(self.0.iter().rev().skip(8 * i)) {
      *o = b;
    }
    u64::from_le_bytes(out)
  }
}

/// Independent canonical body decoder matching the documented wire format in `plan/token.rs`.
fn oracle_decode_body(
  body: &[u8],
  head: &[u8; 9],
  keys: &[KeySpec],
  limits: &Limits,
) -> Option<Vec<ParsedVal>> {
  if body.len() < 9 || &body[..9] != head {
    return None;
  }
  let mut rest = &body[9..];
  fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if rest.len() < n {
      return None;
    }
    let (h, t) = rest.split_at(n);
    *rest = t;
    Some(h)
  }
  let leb = |rest: &mut &[u8]| -> Option<u32> {
    let mut n = 0u64;
    for at in 0..5 {
      let b = take(rest, 1)?[0];
      n |= u64::from(b & 0x7f) << (7 * at);
      if b < 0x80 {
        if at > 0 && b == 0 {
          return None;
        }
        return u32::try_from(n).ok();
      }
    }
    None
  };
  let canonical_twos = |be: &[u8]| -> bool {
    match be {
      [] => true,
      [a, rest @ ..] => {
        let next = rest.first().map_or(0, |b| b >> 7);
        !((*a == 0 && next == 0) || (*a == 0xff && next == 1))
      }
    }
  };
  let mut values = Vec::with_capacity(keys.len());
  for &spec in keys {
    let tag = take(&mut rest, 1)?[0];
    let (expected_tag, nullable) = match spec {
      KeySpec::Bool { nullable } => (1, nullable),
      KeySpec::Float { nullable } => (2, nullable),
      KeySpec::Number { nullable, .. } => (3, nullable),
      KeySpec::Time { nullable } => (4, nullable),
      KeySpec::Text { nullable } => (5, nullable),
      KeySpec::Bytes { nullable } => (6, nullable),
    };
    if tag == 0 {
      if !nullable {
        return None;
      }
      values.push(ParsedVal::Null);
      continue;
    }
    if tag != expected_tag {
      return None;
    }
    let val = match spec {
      KeySpec::Bool { .. } => {
        let b = take(&mut rest, 1)?[0];
        if b > 1 {
          return None;
        }
        if 1 > limits.get(Limit::OperandBytes) as usize {
          return None;
        }
        ParsedVal::Bool(b == 1)
      }
      KeySpec::Float { .. } => {
        let arr: [u8; 8] = take(&mut rest, 8)?.try_into().ok()?;
        let bits = u64::from_be_bytes(arr);
        let f = f64::from_bits(bits);
        let canonical_bits = if f.is_nan() {
          0x7ff8_0000_0000_0000
        } else {
          (f + 0.0).to_bits()
        };
        if bits != canonical_bits || 8 > limits.get(Limit::OperandBytes) as usize {
          return None;
        }
        ParsedVal::Float(f)
      }
      KeySpec::Number { max_bytes, .. } => {
        let scale = u16::try_from(leb(&mut rest)?).ok()?;
        let len = leb(&mut rest)? as usize;
        let be = take(&mut rest, len)?;
        if !canonical_twos(be) || (scale > 0 && be_is_divisible_by_10(be)) {
          return None;
        }
        if len > max_bytes
          || len > limits.get(Limit::NumberBytes) as usize
          || len > limits.get(Limit::OperandBytes) as usize
        {
          return None;
        }
        let limbs = BeLimbs(be);
        let buf = NumberBuf::try_from(Number::wide(&limbs).over(scale)).ok()?;
        ParsedVal::Number(buf)
      }
      KeySpec::Time { .. } => {
        let len = leb(&mut rest)? as usize;
        let be = take(&mut rest, len)?;
        if !canonical_twos(be) || len > 16 || 16 > limits.get(Limit::OperandBytes) as usize {
          return None;
        }
        let n = be_to_i128(be)?;
        ParsedVal::Time(Nanos::new(n))
      }
      KeySpec::Text { .. } => {
        let len = leb(&mut rest)? as usize;
        let slice = take(&mut rest, len)?;
        let s = std::str::from_utf8(slice).ok()?;
        if len > limits.get(Limit::OperandBytes) as usize {
          return None;
        }
        ParsedVal::Text(String::from(s))
      }
      KeySpec::Bytes { .. } => {
        let len = leb(&mut rest)? as usize;
        let slice = take(&mut rest, len)?;
        if len > limits.get(Limit::OperandBytes) as usize {
          return None;
        }
        ParsedVal::Bytes(slice.to_vec())
      }
    };
    values.push(val);
  }
  if !rest.is_empty() {
    return None;
  }
  Some(values)
}

/// Checks one order configuration with arbitrary token strings and arbitrary bodies behind its
/// valid head, asserting that every accepted token is canonical and round-trips identically.
fn check_order<F>(
  order_keys: Vec<SortKey<TokenRow>>,
  specs: &[KeySpec],
  build_row: F,
  raw_text: Option<&str>,
  body_bytes: &[u8],
  c: &mut Cursor<'_>,
) where
  F: Fn(&[ParsedVal]) -> Option<TokenRow>,
{
  let limits = Limits::untrusted();
  let settings = Settings::new().with_limits(limits);
  let gate = Gate::untrusted(&settings);

  // Extract the exact 9-byte header (`VERSION || fingerprint`) via public `Matcher::token`.
  let base_req = Request::<TokenRow>::list().order(order_keys.clone());
  let base_checked = gate.check(base_req).expect("bounded order passes gate");
  let base_matcher = base_checked.matcher().expect("matcher builds");
  let sample_tok = base_matcher
    .token(&gate, &TokenRow::sample())
    .expect("sample token writes");
  let sample_bytes = b64_decode(sample_tok.as_str()).expect("valid base64url");
  assert!(sample_bytes.len() >= 9);
  let head: [u8; 9] = sample_bytes[..9].try_into().expect("9-byte head");

  // Build candidate tokens: raw UTF-8 from fuzzer, raw bytes base64url-encoded, and valid head
  // followed by fuzzer body bytes.
  let mut headed = Vec::with_capacity(9 + body_bytes.len());
  headed.extend_from_slice(&head);
  headed.extend_from_slice(body_bytes);
  let headed_tok = b64_encode(&headed);
  let raw_b64 = b64_encode(body_bytes);

  let mut candidates: Vec<&str> = vec![headed_tok.as_str(), raw_b64.as_str()];
  if let Some(s) = raw_text {
    candidates.push(s);
  }

  for tok in candidates {
    let meter = Metered::granting_all();
    let req = Request::<TokenRow, _>::list_in(&meter)
      .order(order_keys.clone())
      .take(Take::first(4).after(tok));
    let res = gate.check(req);

    // Every accepted token MUST decode canonically and round-trip octet-for-octet.
    match res {
      Ok(checked) => {
        assert!(
          tok.len() <= limits.get(Limit::Token) as usize,
          "accepted token longer than Limit::Token"
        );
        let raw = b64_decode(tok).expect("accepted token must be canonical base64url");
        let parsed = oracle_decode_body(&raw, &head, specs, &limits)
          .expect("accepted token failed independent canonical body oracle");
        if let Some(row) = build_row(&parsed) {
          let re = base_matcher
            .token(&gate, &row)
            .expect("accepted token values must re-encode");
          assert_eq!(
            re.as_str(),
            tok,
            "accepted token did not round-trip to the single canonical spelling"
          );
        }
        drop(checked);
      }
      Err(Rejection::OutOfMemory) => panic!("unlimited meter returned OutOfMemory"),
      Err(_) => {
        // If our independent canonical oracle thought the token was completely valid, cribble must
        // not reject it either.
        if tok.len() <= limits.get(Limit::Token) as usize
          && let Some(raw) = b64_decode(tok)
          && oracle_decode_body(&raw, &head, specs, &limits).is_some()
        {
          panic!("cribble rejected a canonical token accepted by the oracle: {tok:?}");
        }
      }
    }
    assert_eq!(meter.held(), 0, "token check leaked bytes");

    // Memory bound check: even when a crafted body claims huge LEB128 lengths, reading it must
    // never request a huge single allocation (bounded well within Limit::Token + fixed overhead).
    let tight = Metered::up_to(8192);
    let req = Request::<TokenRow, _>::list_in(&tight)
      .order(order_keys.clone())
      .take(Take::first(4).after(tok));
    let checked = gate.check(req);
    assert!(
      !matches!(checked, Err(Rejection::OutOfMemory)),
      "single token allocation exceeded 8 KiB cap for token len {}",
      tok.len()
    );
    drop(checked);
    assert_eq!(tight.held(), 0);
  }

  // Sealed-token check: sealing a valid token and flipping any byte or changing the bind must
  // always be refused.
  let seal = TestSeal([0x13, 0x37, 0x55, 0xaa, 0x01, 0x23, 0x45, 0x67]);
  let sealed_gate = Gate::untrusted(&settings).with_seal(&seal, b"tenant-a");
  let s_checked = sealed_gate
    .check(Request::<TokenRow>::list().order(order_keys.clone()))
    .expect("sealed order passes");
  let s_matcher = s_checked.matcher().expect("sealed matcher");
  let good = s_matcher
    .token(&sealed_gate, &TokenRow::sample())
    .expect("sealed token writes");
  let mut raw_sealed = b64_decode(good.as_str()).expect("valid b64");
  if !raw_sealed.is_empty() {
    let flip_at = c.below(raw_sealed.len());
    let mask = 1u8 << c.below(8);
    raw_sealed[flip_at] ^= mask;
    let damaged = b64_encode(&raw_sealed);
    let damaged_res = sealed_gate.check(
      Request::<TokenRow>::list()
        .order(order_keys.clone())
        .take(Take::first(4).after(damaged.as_str())),
    );
    assert!(
      damaged_res.is_err(),
      "tampered sealed token was accepted at byte {flip_at}"
    );
  }
  let wrong_bind = Gate::untrusted(&settings).with_seal(&seal, b"tenant-b");
  let wrong_res = wrong_bind.check(
    Request::<TokenRow>::list()
      .order(order_keys)
      .take(Take::first(4).after(good.as_str())),
  );
  assert!(wrong_res.is_err(), "wrong-bind sealed token was accepted");
}

fn as_i64(v: &ParsedVal) -> Option<i64> {
  let ParsedVal::Number(n) = v else {
    return None;
  };
  if n.as_number().scale() != 0 {
    return None;
  }
  i64::try_from(n.as_number().coefficient()?).ok()
}

/// Fuzzes page token parsing over arbitrary bytes and over arbitrary bodies behind a valid head,
/// verifying that every token is either refused or is the single canonical spelling of its place.
pub fn token(data: &[u8]) {
  let raw_text = std::str::from_utf8(data).ok();
  let mut c = Cursor::new(data);
  let variant = c.below(6);
  let body_bytes = c.rest();

  // Order configurations covering all 6 kinds (both non-null and nullable) plus the appended `id`
  // tie-breaker key.
  match variant {
    0 => check_order(
      vec![TokenRow::FLAG.asc(), TokenRow::OPT_FLAG.desc()],
      &[
        KeySpec::Bool { nullable: false },
        KeySpec::Bool { nullable: true },
        KeySpec::Number {
          nullable: false,
          max_bytes: 8,
        },
      ],
      |vals| {
        let mut r = TokenRow::sample();
        let ParsedVal::Bool(f) = vals[0] else {
          return None;
        };
        r.flag = f;
        r.opt_flag = match vals[1] {
          ParsedVal::Null => None,
          ParsedVal::Bool(b) => Some(b),
          _ => return None,
        };
        r.id = as_i64(&vals[2])?;
        Some(r)
      },
      raw_text,
      body_bytes,
      &mut c,
    ),
    1 => check_order(
      vec![TokenRow::RATIO.asc(), TokenRow::OPT_RATIO.desc()],
      &[
        KeySpec::Float { nullable: false },
        KeySpec::Float { nullable: true },
        KeySpec::Number {
          nullable: false,
          max_bytes: 8,
        },
      ],
      |vals| {
        let mut r = TokenRow::sample();
        let ParsedVal::Float(f) = vals[0] else {
          return None;
        };
        r.ratio = f;
        r.opt_ratio = match vals[1] {
          ParsedVal::Null => None,
          ParsedVal::Float(f) => Some(f),
          _ => return None,
        };
        r.id = as_i64(&vals[2])?;
        Some(r)
      },
      raw_text,
      body_bytes,
      &mut c,
    ),
    2 => check_order(
      vec![TokenRow::DEC.asc(), TokenRow::OPT_DEC.desc()],
      &[
        KeySpec::Number {
          nullable: false,
          max_bytes: 8,
        },
        KeySpec::Number {
          nullable: true,
          max_bytes: 8,
        },
        KeySpec::Number {
          nullable: false,
          max_bytes: 8,
        },
      ],
      |vals| {
        let mut r = TokenRow::sample();
        let ParsedVal::Number(ref d) = vals[0] else {
          return None;
        };
        r.dec = Dec(d.clone());
        r.opt_dec = match &vals[1] {
          ParsedVal::Null => None,
          ParsedVal::Number(d) => Some(Dec(d.clone())),
          _ => return None,
        };
        r.id = as_i64(&vals[2])?;
        Some(r)
      },
      raw_text,
      body_bytes,
      &mut c,
    ),
    3 => check_order(
      vec![TokenRow::WHEN.asc(), TokenRow::OPT_WHEN.desc()],
      &[
        KeySpec::Time { nullable: false },
        KeySpec::Time { nullable: true },
        KeySpec::Number {
          nullable: false,
          max_bytes: 8,
        },
      ],
      |vals| {
        let mut r = TokenRow::sample();
        let ParsedVal::Time(t) = vals[0] else {
          return None;
        };
        r.when = Instant(t);
        r.opt_when = match vals[1] {
          ParsedVal::Null => None,
          ParsedVal::Time(t) => Some(Instant(t)),
          _ => return None,
        };
        r.id = as_i64(&vals[2])?;
        Some(r)
      },
      raw_text,
      body_bytes,
      &mut c,
    ),
    4 => check_order(
      vec![TokenRow::LABEL.asc(), TokenRow::OPT_LABEL.desc()],
      &[
        KeySpec::Text { nullable: false },
        KeySpec::Text { nullable: true },
        KeySpec::Number {
          nullable: false,
          max_bytes: 8,
        },
      ],
      |vals| {
        let mut r = TokenRow::sample();
        let ParsedVal::Text(ref s) = vals[0] else {
          return None;
        };
        r.label = s.clone();
        r.opt_label = match &vals[1] {
          ParsedVal::Null => None,
          ParsedVal::Text(s) => Some(s.clone()),
          _ => return None,
        };
        r.id = as_i64(&vals[2])?;
        Some(r)
      },
      raw_text,
      body_bytes,
      &mut c,
    ),
    _ => check_order(
      vec![TokenRow::RAW.asc(), TokenRow::OPT_RAW.desc()],
      &[
        KeySpec::Bytes { nullable: false },
        KeySpec::Bytes { nullable: true },
        KeySpec::Number {
          nullable: false,
          max_bytes: 8,
        },
      ],
      |vals| {
        let mut r = TokenRow::sample();
        let ParsedVal::Bytes(ref b) = vals[0] else {
          return None;
        };
        r.raw = b.clone();
        r.opt_raw = match &vals[1] {
          ParsedVal::Null => None,
          ParsedVal::Bytes(b) => Some(b.clone()),
          _ => return None,
        };
        r.id = as_i64(&vals[2])?;
        Some(r)
      },
      raw_text,
      body_bytes,
      &mut c,
    ),
  }
}
