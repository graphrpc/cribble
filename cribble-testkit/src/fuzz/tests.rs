use super::*;

/// Deterministic byte stream generator (splitmix64) for fixed-seed test runs.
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
fn number_fuzz_laws_hold_over_fixed_seeds() {
  for raw in [
    b"" as &[u8],
    b"0\n-0.000",
    b"1.0\n1.00000",
    b"-99999999999999999999999999999999999999.0001\n-99999999999999999999999999999999999999.00009",
    b"0000123.4500\n123.45",
    b"+1\n1.",
    b".5\n--1",
    b"1e5\n1 2",
  ] {
    number(raw);
  }
  for seed in 0..256u64 {
    let bytes = seed_bytes(seed ^ 0x4e55_4d42_4552, 64);
    number(&bytes);
  }
}

#[test]
fn filter_fuzz_laws_hold_over_fixed_seeds_and_edge_shapes() {
  // Explicit targeted edge cases: null beside absent, empty and/or/not/any/all/none, mid-list
  // limits, case-folding beside non-folding, instant & reversed spans, undeclared bits.
  for raw in [
    r#"{}"#,
    r#"{"and":[],"or":[],"not":{}}"#,
    r#"{"or":[{}]}"#,
    r#"{"and":[null,{}]}"#,
    r#"{"or":[null]}"#,
    r#"{"not":null}"#,
    r#"{"no":{"eq":null,"gt":1}}"#,
    r#"{"title":{"isNull":false,"eq":null}}"#,
    r#"{"name":{"eq":"alpha","asciiCi":true},"title":{"eq":"ALPHA"}}"#,
    r#"{"name":{"startsWith":"@","asciiCi":true},"title":{"startsWith":"@","asciiCi":false}}"#,
    r#"{"name":{"lt":"b","asciiCi":true}}"#,
    r#"{"code":{"matches":"a+","asciiCi":true}}"#,
    r#"{"code":{"matches":"a+"}}"#,
    r#"{"perms":{"hasAll":16}}"#,
    r#"{"window":{"overlaps":{"start":2,"end":2},"encloses":{"start":2,"end":2},"enclosedBy":{"start":1,"end":5}}}"#,
    r#"{"window":{"overlaps":{"start":5,"end":1}}}"#,
    r#"{"window":{"overlaps":{"start":1}}}"#,
    r#"{"window":{"overlaps":{}}}"#,
    r#"{"title":{"asciiCi":true}}"#,
    r#"{"tags":{"any":{},"all":{},"none":{},"hasAll":[],"hasAny":[],"withinSet":[],"count":{}}}"#,
    r#"{"optTags":{"any":{},"all":{},"none":{},"hasAll":[],"hasAny":[],"withinSet":[],"count":{},"isEmpty":true}}"#,
    r#"{"optTags":{"count":{}}}"#,
    r#"{"not":{"optTags":{"count":{}}}}"#,
    r#"{"optTags":{"any":{}}}"#,
    r#"{"optTags":{"all":{}}}"#,
    r#"{"optTags":{"none":{}}}"#,
    r#"{"not":{"optTags":{"hasAny":[]}}}"#,
    r#"{"not":{"optTags":{"withinSet":[]}}}"#,
    r#"{"not":{"optTags":{"hasAll":[]}}}"#,
    r#"{"parts":{"any":{},"all":{},"none":{},"count":{},"isEmpty":false}}"#,
    r#"{"optParts":{"any":{"tag":{"eq":"a"}},"all":{},"none":{},"count":{}}}"#,
    r#"{"optParts":{"count":{}}}"#,
    r#"{"not":{"optParts":{"count":{}}}}"#,
    r#"{"owner":{"is":{"name":{"eq":"a"}},"isFound":true}}"#,
    r#"{"owner":{}}"#,
    r#"{"not":{},"owner":{"is":{"name":{"eq":"a"}}}}"#,
    r#"{"or":[{},{"owner":{"isFound":true}}]}"#,
    r#"{"not":{"score":{"eq":1},"no":{"eq":5}}}"#,
    r#"{"not":{"or":[{"score":{"eq":1}},{"no":{"eq":1}}]}}"#,
  ] {
    filter(raw.as_bytes());
  }
  for seed in 0..200u64 {
    let bytes = seed_bytes(seed ^ 0x4649_4c54_4552, 96);
    filter(&bytes);
  }
}

#[test]
fn token_fuzz_laws_hold_over_fixed_seeds() {
  for raw in [
    b"" as &[u8],
    b"A",
    b"====",
    b"\x00\xff\xff\xff\xff\x0f",
    b"\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00",
    b"\x02\x80\x00\x00\x00\x00\x00\x00\x00",
    b"\x03\x01\x02\x00\x0a",
    b"\x04\x05\xff\xff\xff\xff\x0f",
    &[
      241, 2, 2, 9, 0, 0, 0, 0, 2, 9, 0, 3, 10, 9, 0, 254, 255, 26, 26, 229, 63, 1, 255,
    ],
  ] {
    token(raw);
  }
  for seed in 0..200u64 {
    let bytes = seed_bytes(seed ^ 0x544f_4b45_4e53, 48);
    token(&bytes);
  }
}

#[test]
fn page_fuzz_laws_hold_over_fixed_seeds() {
  for raw in [
    r#"{}"#,
    r#"{"first":1}"#,
    r#"{"first":0}"#,
    r#"{"first":-5}"#,
    r#"{"first":1,"last":1}"#,
    r#"{"first":1,"before":"abc"}"#,
    r#"{"last":1,"after":"abc"}"#,
    r#"{"after":"a","before":"b"}"#,
    r#"{"first":null,"after":null,"last":null,"before":null}"#,
    r#"{"first":100}"#,
  ] {
    page(raw.as_bytes());
  }
  for seed in 0..160u64 {
    let bytes = seed_bytes(seed ^ 0x5041_4749_4e47, 48);
    page(&bytes);
  }
}
