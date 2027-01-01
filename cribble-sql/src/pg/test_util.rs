use std::{string::String, vec::Vec};

pub(crate) const VECTORS: &str = include_str!("vectors.txt");

pub(crate) fn parse_vectors() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
  VECTORS.lines().filter_map(|line| {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
      return None;
    }
    let mut parts = line.split(" | ");
    let kind = parts.next().unwrap();
    let label = parts.next().unwrap();
    let hex = parts.next().unwrap();
    assert!(parts.next().is_none(), "{line}");
    Some((kind, label, hex))
  })
}

pub(crate) fn decode_hex(hex: &str) -> Vec<u8> {
  let bytes = hex.as_bytes();
  assert_eq!(bytes.len() % 2, 0, "odd hex length: {hex}");
  (0..bytes.len() / 2)
    .map(|i| {
      let hi = char::from(bytes[2 * i]).to_digit(16).unwrap();
      let lo = char::from(bytes[2 * i + 1]).to_digit(16).unwrap();
      (hi * 16 + lo) as u8
    })
    .collect()
}

pub(crate) fn encode_hex(bytes: &[u8]) -> String {
  let mut out = String::with_capacity(bytes.len() * 2);
  for &b in bytes {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    out.push(char::from(DIGITS[usize::from(b >> 4)]));
    out.push(char::from(DIGITS[usize::from(b & 0x0f)]));
  }
  out
}
