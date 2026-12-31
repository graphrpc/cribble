//! Fuzz harness for orders, `Paging` JSON deserialization, and forward/backward pagination.
use super::Cursor;
use crate::memory::{Heap, Metered};
use cribble::{
  Gate, Limit, Limits, More, NullOrder, PageToken, Paging, Rejection, Request, Settings, SortKey,
  Take,
  input::{Direction, Nulls, Presence},
};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq, Eq, cribble::Composite)]
struct Stay {
  start: i64,
  end: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, cribble::Entity)]
#[cribble(unguarded)]
struct PageRow {
  #[cribble(key)]
  id: i64,
  rank: i64,
  #[cribble(client_nulls)]
  opt_rank: Option<i64>,
  flag: bool,
  #[cribble(client_nulls)]
  opt_flag: Option<bool>,
  #[cribble(max = 32)]
  label: String,
  #[cribble(client_nulls, max = 32)]
  opt_label: Option<String>,
  stay: Stay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyCol {
  Id,
  Rank,
  OptRank,
  Flag,
  OptFlag,
  Label,
  OptLabel,
  StayStart,
  StayEnd,
}

impl KeyCol {
  const ALL: [Self; 9] = [
    Self::Id,
    Self::Rank,
    Self::OptRank,
    Self::Flag,
    Self::OptFlag,
    Self::Label,
    Self::OptLabel,
    Self::StayStart,
    Self::StayEnd,
  ];

  const fn nullable(self) -> bool {
    matches!(
      self,
      Self::OptRank | Self::OptFlag | Self::OptLabel | Self::StayEnd
    )
  }

  /// Whether a client may pick `Nulls` for this column.
  const fn client_nulls(self) -> bool {
    matches!(self, Self::OptRank | Self::OptFlag | Self::OptLabel)
  }

  fn sort_key(self, dir: Direction, nulls: Option<Nulls>) -> SortKey<PageRow> {
    let base = match self {
      Self::Id => PageRow::ID.asc(),
      Self::Rank => PageRow::RANK.asc(),
      Self::OptRank => PageRow::OPT_RANK.asc(),
      Self::Flag => PageRow::FLAG.asc(),
      Self::OptFlag => PageRow::OPT_FLAG.asc(),
      Self::Label => PageRow::LABEL.asc(),
      Self::OptLabel => PageRow::OPT_LABEL.asc(),
      Self::StayStart => PageRow::STAY.then(Stay::START).asc(),
      Self::StayEnd => PageRow::STAY.then(Stay::END).asc(),
    };
    base.sorted(
      Presence::Value(dir),
      nulls.map_or(Presence::Absent, Presence::Value),
    )
  }

  fn cmp_values(self, a: &PageRow, b: &PageRow, desc: bool, nulls_first: bool) -> Ordering {
    let ord_opt = |o: Option<Ordering>| match o {
      Some(ord) => {
        if desc {
          ord.reverse()
        } else {
          ord
        }
      }
      None => Ordering::Equal,
    };
    let cmp_maybe =
      |oa: Option<Ordering>, a_is_none: bool, b_is_none: bool| match (a_is_none, b_is_none) {
        (true, true) => Ordering::Equal,
        (true, false) => {
          if nulls_first {
            Ordering::Less
          } else {
            Ordering::Greater
          }
        }
        (false, true) => {
          if nulls_first {
            Ordering::Greater
          } else {
            Ordering::Less
          }
        }
        (false, false) => ord_opt(oa),
      };
    match self {
      Self::Id => ord_opt(Some(a.id.cmp(&b.id))),
      Self::Rank => ord_opt(Some(a.rank.cmp(&b.rank))),
      Self::OptRank => cmp_maybe(
        a.opt_rank.zip(b.opt_rank).map(|(x, y)| x.cmp(&y)),
        a.opt_rank.is_none(),
        b.opt_rank.is_none(),
      ),
      Self::Flag => ord_opt(Some(a.flag.cmp(&b.flag))),
      Self::OptFlag => cmp_maybe(
        a.opt_flag.zip(b.opt_flag).map(|(x, y)| x.cmp(&y)),
        a.opt_flag.is_none(),
        b.opt_flag.is_none(),
      ),
      Self::Label => ord_opt(Some(a.label.as_bytes().cmp(b.label.as_bytes()))),
      Self::OptLabel => cmp_maybe(
        a.opt_label
          .as_deref()
          .zip(b.opt_label.as_deref())
          .map(|(x, y)| x.as_bytes().cmp(y.as_bytes())),
        a.opt_label.is_none(),
        b.opt_label.is_none(),
      ),
      Self::StayStart => ord_opt(Some(a.stay.start.cmp(&b.stay.start))),
      Self::StayEnd => cmp_maybe(
        a.stay.end.zip(b.stay.end).map(|(x, y)| x.cmp(&y)),
        a.stay.end.is_none(),
        b.stay.end.is_none(),
      ),
    }
  }
}

/// Independent check of `Gate::read_page` rules on a deserialized `Paging<String>`.
fn oracle_read_page_ok(page: &Paging<String>, limits: &Limits) -> bool {
  let (first, after, last, before) = (page.first(), page.after(), page.last(), page.before());
  if first.is_some() && last.is_some() {
    return false;
  }
  if after.is_some() && before.is_some() {
    return false;
  }
  if first.is_some() && before.is_some() {
    return false;
  }
  if last.is_some() && after.is_some() {
    return false;
  }
  if let Some(tok) = after.or(before)
    && tok.len() > limits.get(Limit::Token) as usize
  {
    return false;
  }
  if let Some(n) = first.or(last)
    && (n <= 0 || n as usize > limits.get(Limit::PageSize) as usize)
  {
    return false;
  }
  true
}

/// Independent resolution of an order's keys and null placements. Returns `None` when a nullable
/// key is refused (client sent `Nulls` on a non-client-nulls/non-nullable column, or `Explicit`
/// leaves nulls unsaid).
fn oracle_resolve_order(
  asked: &[(KeyCol, Direction, Option<Nulls>)],
  null_order: NullOrder,
) -> Option<Vec<(KeyCol, bool, bool)>> {
  let mut resolved = Vec::new();
  let mut seen = Vec::new();
  let mut last_desc = false;

  for &(col, dir, nulls) in asked {
    if nulls.is_some() && (!col.nullable() || !col.client_nulls()) {
      return None;
    }
    let desc = dir == Direction::Desc;
    let nulls_first = if !col.nullable() {
      false
    } else if let Some(n) = nulls {
      n == Nulls::First
    } else {
      match null_order {
        NullOrder::Smallest => !desc,
        NullOrder::Largest => desc,
        NullOrder::First => true,
        NullOrder::Last => false,
        NullOrder::Explicit => return None,
        _ => return None,
      }
    };
    if !seen.contains(&col) {
      seen.push(col);
      resolved.push((col, desc, nulls_first));
      last_desc = desc;
    }
  }

  if !seen.contains(&KeyCol::Id) {
    resolved.push((KeyCol::Id, last_desc, false));
  }
  Some(resolved)
}

fn oracle_cmp(a: &PageRow, b: &PageRow, keys: &[(KeyCol, bool, bool)]) -> Ordering {
  for &(col, desc, nulls_first) in keys {
    let o = col.cmp_values(a, b, desc, nulls_first);
    if o.is_ne() {
      return o;
    }
  }
  Ordering::Equal
}

fn sample_rows() -> Vec<PageRow> {
  vec![
    PageRow {
      id: 1,
      rank: 10,
      opt_rank: None,
      flag: false,
      opt_flag: None,
      label: String::from("alpha"),
      opt_label: None,
      stay: Stay {
        start: 1,
        end: None,
      },
    },
    PageRow {
      id: 2,
      rank: 10,
      opt_rank: Some(1),
      flag: false,
      opt_flag: Some(false),
      label: String::from("Alpha"),
      opt_label: Some(String::from("")),
      stay: Stay {
        start: 1,
        end: Some(5),
      },
    },
    PageRow {
      id: 3,
      rank: -5,
      opt_rank: Some(1),
      flag: true,
      opt_flag: Some(true),
      label: String::from("beta"),
      opt_label: Some(String::from("b")),
      stay: Stay {
        start: 2,
        end: Some(2),
      },
    },
    PageRow {
      id: 4,
      rank: 0,
      opt_rank: None,
      flag: true,
      opt_flag: Some(false),
      label: String::from(""),
      opt_label: Some(String::from("a")),
      stay: Stay {
        start: -3,
        end: None,
      },
    },
    PageRow {
      id: 5,
      rank: 10,
      opt_rank: Some(-1),
      flag: false,
      opt_flag: None,
      label: String::from("alpha"),
      opt_label: Some(String::from("a")),
      stay: Stay {
        start: 1,
        end: Some(5),
      },
    },
    PageRow {
      id: 6,
      rank: 20,
      opt_rank: Some(2),
      flag: true,
      opt_flag: None,
      label: String::from("gamma"),
      opt_label: None,
      stay: Stay {
        start: 9,
        end: Some(12),
      },
    },
    PageRow {
      id: 7,
      rank: -5,
      opt_rank: Some(0),
      flag: false,
      opt_flag: Some(true),
      label: String::from("beta"),
      opt_label: Some(String::from("B")),
      stay: Stay {
        start: 2,
        end: Some(9),
      },
    },
    PageRow {
      id: 8,
      rank: 0,
      opt_rank: Some(1),
      flag: true,
      opt_flag: Some(true),
      label: String::from("delta"),
      opt_label: Some(String::from("z")),
      stay: Stay {
        start: 0,
        end: Some(0),
      },
    },
    PageRow {
      id: 9,
      rank: 10,
      opt_rank: Some(1),
      flag: false,
      opt_flag: Some(false),
      label: String::from("alpha"),
      opt_label: None,
      stay: Stay {
        start: 1,
        end: Some(4),
      },
    },
  ]
}

/// Walks every page forward or backward via `serde_json` `Paging` round-trip, `Gate::read_page`,
/// `Gate::check`, and `Matcher::page`, checking every page against the independent sorted list.
fn verify_walk(
  rows: &[PageRow],
  want: &[&PageRow],
  sort_keys: &[SortKey<PageRow>],
  gate: &Gate<'_>,
  size: i32,
  last: bool,
) {
  let mut collected: Vec<i64> = Vec::new();
  let mut cursor: Option<String> = None;
  let mut step = 0usize;

  loop {
    let paging = match (last, &cursor) {
      (false, None) => Paging::<String>::new().with_first(Some(size)),
      (false, Some(tok)) => Paging::<String>::new()
        .with_first(Some(size))
        .with_after(Some(tok.clone())),
      (true, None) => Paging::<String>::new().with_last(Some(size)),
      (true, Some(tok)) => Paging::<String>::new()
        .with_last(Some(size))
        .with_before(Some(tok.clone())),
    };
    let wire = serde_json::to_string(&paging).expect("paging serializes");
    let decoded: Paging<String> = serde_json::from_str(&wire).expect("paging deserializes");
    let take: Take<'_> = gate.read_page(&decoded).expect("valid page accepted");

    let meter = Metered::granting_all();
    let none = Metered::granting(0);
    let (ids, start_str, end_str, before, after, matched_count) = Heap::metered(&none, || {
      let req = Request::<PageRow, _>::list_in(&meter)
        .order(sort_keys.iter().cloned())
        .take(take);
      let checked = gate.check(req).expect("walk step passes gate");
      let matcher = checked.matcher().expect("matcher builds");
      let page = matcher.page(gate, rows).expect("page builds");

      // `start` and `end` tokens must equal `matcher.token` of the first and last rows.
      let want_start = page
        .items()
        .first()
        .map(|r| matcher.token(gate, *r).expect("first token"));
      let want_end = page
        .items()
        .last()
        .map(|r| matcher.token(gate, *r).expect("last token"));
      assert_eq!(
        page.start().map(PageToken::as_str),
        want_start.as_ref().map(PageToken::as_str)
      );
      assert_eq!(
        page.end().map(PageToken::as_str),
        want_end.as_ref().map(PageToken::as_str)
      );

      let matched_count = rows.iter().filter(|r| matcher.matches(*r)).count();
      let mut ids = [0i64; 16];
      let n = page.items().len();
      assert!(n <= ids.len());
      for (slot, row) in ids.iter_mut().zip(page.items()) {
        *slot = row.id;
      }
      let start_bytes = page.start().map(|t| {
        let mut buf = [0u8; 512];
        let b = t.as_str().as_bytes();
        assert!(b.len() <= buf.len());
        buf[..b.len()].copy_from_slice(b);
        (buf, b.len())
      });
      let end_bytes = page.end().map(|t| {
        let mut buf = [0u8; 512];
        let b = t.as_str().as_bytes();
        assert!(b.len() <= buf.len());
        buf[..b.len()].copy_from_slice(b);
        (buf, b.len())
      });
      let before = page.before();
      let after = page.after();
      drop(want_start);
      drop(want_end);
      drop(page);
      drop(matcher);
      drop(checked);
      (
        (ids, n),
        start_bytes,
        end_bytes,
        before,
        after,
        matched_count,
      )
    });
    assert_eq!(
      none.asked(),
      0,
      "custom-allocator page leaked to global heap"
    );
    assert_eq!(
      meter.held(),
      0,
      "page step leaked bytes in metered allocator"
    );

    let (id_arr, n) = ids;
    let start_str = start_str.map(|(b, l)| String::from_utf8(b[..l].to_vec()).expect("utf8"));
    let end_str = end_str.map(|(b, l)| String::from_utf8(b[..l].to_vec()).expect("utf8"));

    let remaining = want.len().saturating_sub(collected.len());
    assert_eq!(matched_count, remaining);
    assert_eq!(n, remaining.min(size as usize));

    let (ahead, behind) = if last {
      (before, after)
    } else {
      (after, before)
    };
    assert_eq!(
      ahead,
      if remaining > size as usize {
        More::Yes
      } else {
        More::No
      }
    );
    assert_eq!(
      behind,
      if cursor.is_some() {
        More::Perhaps
      } else {
        More::No
      }
    );

    if last {
      let mut page_ids: Vec<i64> = id_arr[..n].to_vec();
      page_ids.reverse();
      collected.extend(page_ids);
      cursor = start_str;
    } else {
      collected.extend_from_slice(&id_arr[..n]);
      cursor = end_str;
    }

    step += 1;
    assert!(step <= want.len() + 1, "pagination walk did not terminate");
    if ahead != More::Yes {
      break;
    }
  }

  if last {
    collected.reverse();
  }
  let want_ids: Vec<i64> = want.iter().map(|r| r.id).collect();
  assert_eq!(
    collected, want_ids,
    "walk mismatch (last={last}, size={size})"
  );
}

/// Fuzzes `Paging` JSON decoding, `Gate::read_page`, order resolution, and forward/backward
/// pagination against an independent second sort-and-slice oracle.
pub fn page(data: &[u8]) {
  // 1. Raw JSON directly into `Paging<String>` and `Gate::read_page`, cross-checked against the
  //    independent page-argument oracle.
  if let Ok(text) = std::str::from_utf8(data)
    && let Ok(paging) = serde_json::from_str::<Paging<String>>(text)
  {
    let limits = Limits::untrusted().with(Limit::PageSize, 16);
    let settings = Settings::new().with_limits(limits);
    let gate = Gate::untrusted(&settings);
    let got = gate.read_page(&paging);
    let want_ok = oracle_read_page_ok(&paging, &limits);
    assert_eq!(
      got.is_ok(),
      want_ok,
      "read_page disagreement on {paging:?}: got {got:?}"
    );
  }

  // 2. Structured order + paging walk cross-checked against an independent Rust sort oracle.
  let mut c = Cursor::new(data);
  let null_order = match c.below(5) {
    0 => NullOrder::Smallest,
    1 => NullOrder::Largest,
    2 => NullOrder::First,
    3 => NullOrder::Last,
    _ => NullOrder::Explicit,
  };
  let key_limit = 1 + c.below(6) as u32;
  let page_limit = 1 + c.below(10) as u32;
  let default_size = 1 + c.below(page_limit as usize) as u32;
  let limits = Limits::untrusted()
    .with(Limit::SortKeys, key_limit)
    .with(Limit::PageSize, page_limit);
  let settings = Settings::new()
    .with_limits(limits)
    .with_null_order(null_order)
    .with_page_size(default_size);
  let gate = Gate::untrusted(&settings);

  // Also test structured `Paging` JSON with edge sizes/crossed combinations.
  let maybe_size = |c: &mut Cursor<'_>| match c.below(5) {
    0 => None,
    1 => Some(0),
    2 => Some(-1),
    3 => Some((page_limit + 1) as i32),
    _ => Some(1 + c.below(page_limit as usize) as i32),
  };
  let maybe_tok = |c: &mut Cursor<'_>| match c.below(3) {
    0 => None,
    1 => Some(String::new()),
    _ => Some(String::from("tok")),
  };
  let probe_paging = Paging::new()
    .with_first(maybe_size(&mut c))
    .with_after(maybe_tok(&mut c))
    .with_last(maybe_size(&mut c))
    .with_before(maybe_tok(&mut c));
  let probe_json = serde_json::to_string(&probe_paging).expect("paging serializes");
  let probe_back: Paging<String> = serde_json::from_str(&probe_json).expect("paging round-trips");
  assert_eq!(
    gate.read_page(&probe_back).is_ok(),
    oracle_read_page_ok(&probe_back, &limits)
  );

  // Build sort keys round-tripping `Direction` and `Nulls` through serde_json.
  let key_count = c.below(6);
  let mut asked = Vec::with_capacity(key_count);
  let mut sort_keys = Vec::with_capacity(key_count);
  for _ in 0..key_count {
    let col = KeyCol::ALL[c.below(KeyCol::ALL.len())];
    let dir_word = if c.flag() { r#""ASC""# } else { r#""DESC""# };
    let dir: Direction = serde_json::from_str(dir_word).expect("valid direction");
    let nulls: Option<Nulls> = match c.below(3) {
      0 => None,
      1 => Some(serde_json::from_str(r#""FIRST""#).expect("valid nulls")),
      _ => Some(serde_json::from_str(r#""LAST""#).expect("valid nulls")),
    };
    asked.push((col, dir, nulls));
    sort_keys.push(col.sort_key(dir, nulls));
  }

  let meter = Metered::granting_all();
  let req = Request::<PageRow, _>::list_in(&meter).order(sort_keys.clone());
  let checked = gate.check(req);
  let over_limit = key_count > key_limit as usize;
  let oracle_keys = oracle_resolve_order(&asked, null_order);

  match (checked, over_limit, oracle_keys) {
    (Ok(checked), false, Some(resolved)) => {
      let rows = sample_rows();
      let mut want: Vec<&PageRow> = rows.iter().collect();
      want.sort_by(|a, b| oracle_cmp(a, b, &resolved));

      let matcher = checked.matcher().expect("matcher builds");
      for pair in want.windows(2) {
        assert_eq!(
          matcher.compare(pair[0], pair[1]),
          Ordering::Less,
          "matcher.compare disagreed with independent sort oracle"
        );
      }

      // Check default page size (nothing said in `Paging`).
      let default_page = matcher.page(&gate, &rows).expect("default page builds");
      let want_default_n = want.len().min(default_size as usize);
      let got_default_ids: Vec<i64> = default_page.items().iter().map(|r| r.id).collect();
      let want_default_ids: Vec<i64> = want[..want_default_n].iter().map(|r| r.id).collect();
      assert_eq!(got_default_ids, want_default_ids);

      // Check starting from a phantom row (not in `rows`) both forward and backward.
      let phantom = PageRow {
        id: 100,
        rank: 5,
        opt_rank: Some(1),
        flag: true,
        opt_flag: None,
        label: String::from("beta"),
        opt_label: Some(String::from("a")),
        stay: Stay {
          start: 1,
          end: Some(5),
        },
      };
      let phantom_tok = matcher.token(&gate, &phantom).expect("phantom token");
      let phantom_text = String::from(phantom_tok.as_str());
      drop(phantom_tok);
      drop(default_page);
      drop(matcher);
      drop(checked);
      assert_eq!(meter.held(), 0, "order check leaked bytes");

      for (is_last, want_slice) in [
        (
          false,
          want
            .iter()
            .copied()
            .filter(|r| oracle_cmp(r, &phantom, &resolved).is_gt())
            .collect::<Vec<_>>(),
        ),
        (
          true,
          want
            .iter()
            .copied()
            .filter(|r| oracle_cmp(r, &phantom, &resolved).is_lt())
            .collect::<Vec<_>>(),
        ),
      ] {
        let take: Take<'_> = if is_last {
          Take::last(page_limit).before(&phantom_text).into()
        } else {
          Take::first(page_limit).after(&phantom_text).into()
        };
        let q = gate
          .check(
            Request::<PageRow>::list()
              .order(sort_keys.clone())
              .take(take),
          )
          .expect("phantom seek passes");
        let m = q.matcher().expect("phantom matcher");
        let p = m.page(&gate, &rows).expect("phantom page");
        let got_ids: Vec<i64> = p.items().iter().map(|r| r.id).collect();
        let expected_ids: Vec<i64> = if is_last {
          let skip = want_slice.len().saturating_sub(page_limit as usize);
          want_slice[skip..].iter().map(|r| r.id).collect()
        } else {
          want_slice
            .iter()
            .take(page_limit as usize)
            .map(|r| r.id)
            .collect()
        };
        assert_eq!(
          got_ids, expected_ids,
          "phantom seek mismatch (last={is_last})"
        );
      }

      // Full forward and backward pagination walks at the fuzzer-chosen page size.
      let walk_size = 1 + c.below(page_limit as usize) as i32;
      verify_walk(&rows, &want, &sort_keys, &gate, walk_size, false);
      verify_walk(&rows, &want, &sort_keys, &gate, walk_size, true);
    }
    (Ok(_), true, _) => panic!("order above Limit::SortKeys passed the gate"),
    (Ok(_), _, None) => panic!("invalid null placement passed the gate"),
    (Err(Rejection::OutOfMemory), _, _) => panic!("unlimited meter returned OutOfMemory"),
    (Err(why), false, Some(_)) => {
      panic!(
        "valid order refused unexpectedly: {why:?} (asked={asked:?}, null_order={null_order:?})"
      )
    }
    (Err(_), _, _) => {
      assert_eq!(meter.held(), 0, "refused order leaked bytes");
    }
  }
}
