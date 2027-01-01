use super::*;
use crate::{
  Limbs, Limit, Limits, Members, Parts, Path, Scalar, Seal, SealError, guard::Ready, kind, ops,
  rejection::LimitRejection,
};
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// `Matcher::token` refuses a gate whose sealing differs from the query's.
#[test]
fn a_token_is_sealed_as_its_query_was_checked() {
  let settings = Settings::new();
  let hiding = Stamp {
    hides: true,
    overhead: 8,
  };
  let signing = Stamp {
    hides: false,
    overhead: 8,
  };
  let plain = Gate::untrusted(&settings);
  let gates = [
    plain,
    plain.with_seal(&signing, b"1"),
    plain.with_seal(&hiding, b"1"),
  ];
  let row = Issue::default();
  for (i, one) in gates.iter().enumerate() {
    let mut plan = Plan::check(Request::<Issue>::list().into_asked().unwrap(), one)
      .unwrap()
      .0;
    plan.waive("a test").unwrap();
    let of = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
    for (j, other) in gates.iter().enumerate() {
      let token = of.token(other, &row).map(drop);
      if i == j {
        assert_eq!(token, Ok(()));
      } else {
        assert_eq!(token, Err(Rejection::OtherSeal));
      }
    }
  }
}

/// A mismatched seal on `Matcher::page` is refused before any row is read.
#[test]
fn a_page_with_another_seal_reads_no_row() {
  let settings = Settings::new();
  let hiding = Stamp {
    hides: true,
    overhead: 8,
  };
  let signing = Stamp {
    hides: false,
    overhead: 8,
  };
  let plain = Gate::untrusted(&settings);
  let gates = [
    plain,
    plain.with_seal(&signing, b"1"),
    plain.with_seal(&hiding, b"1"),
  ];
  for (i, one) in gates.iter().enumerate() {
    let request = Request::<Issue>::list().filter(Issue::NO.ge(0));
    let mut plan = Plan::check(request.into_asked().unwrap(), one).unwrap().0;
    plan.waive("a test").unwrap();
    let of = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
    for (j, other) in gates.iter().enumerate() {
      let reads = AtomicUsize::new(0);
      let rows = [
        Counted(Issue::default(), &reads),
        Counted(
          Issue {
            no: 1,
            ..Issue::default()
          },
          &reads,
        ),
      ];
      let page = of.page(other, &rows).map(drop);
      if i == j {
        assert_eq!(page, Ok(()));
        assert!(reads.load(Relaxed) > 0);
      } else {
        assert_eq!(page, Err(Rejection::OtherSeal));
        assert_eq!(reads.load(Relaxed), 0);
      }
    }
  }
}

#[derive(Clone, Copy)]
struct BigNum(usize);

impl Limbs for BigNum {
  fn negative(&self) -> bool {
    false
  }

  fn limbs(&self) -> usize {
    self.0
  }

  fn limb(&self, _: usize) -> u64 {
    7
  }
}

impl Scalar for BigNum {
  type Value = Self;
  type Kind = kind::Number;
  type Ops = ops::Ordered;

  fn lower(v: &Self) -> Number<'_> {
    Number::wide(v)
  }
}

struct Weighted {
  id: i64,
  weight: BigNum,
}

impl Weighted {
  const ID: Path<Self, i64> = Path::new(0);
  const WEIGHT: Path<Self, BigNum> = Path::new(1);
}

impl Row for Weighted {
  type Of = Self;

  fn cell(&self, member: u16) -> Cell<'_> {
    match member {
      0 => Cell::Value(Number::int(self.id.into()).into()),
      1 => Cell::Value(Number::wide(&self.weight).into()),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl Members for Weighted {
  type Guarding = Ready;
  const PARTS: Parts = Parts::new(
    "Weighted",
    &[Self::ID.named("id"), Self::WEIGHT.named("weight")],
    &[],
  );
}

impl Entity for Weighted {
  type Key = i64;
  type KeyPaths = (Path<Self, i64>,);
  const KEY: Self::KeyPaths = (Self::ID,);
}

struct FailingSeal;

impl Seal for FailingSeal {
  fn hides(&self) -> bool {
    false
  }

  fn overhead(&self) -> usize {
    8
  }

  fn seal(&self, _: &[u8], _: &mut [u8], _: usize) -> Result<usize, SealError> {
    Err(SealError)
  }

  fn open(&self, _: &[u8], _: &mut [u8]) -> Result<usize, SealError> {
    Err(SealError)
  }
}

/// `Matcher::page` enforces operand, number and token limits and seal failures on emitted tokens.
#[test]
fn a_page_refuses_end_tokens_that_exceed_limits_or_fail_to_seal() {
  let settings = Settings::new();
  let server = Gate::trusted(&settings);

  // Limit::OperandBytes on both the first and the last row of a page.
  let list = Request::<Issue>::list()
    .order([Issue::TITLE.asc()])
    .take(Take::first(2));
  let mut plan = Plan::check(list.into_asked().unwrap(), &server).unwrap().0;
  plan.waive("a test").unwrap();
  let of = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();

  let short_first = Issue {
    project_id: 1,
    no: 1,
    title: Some("a".repeat(10)),
    ..Issue::default()
  };
  let long_last = Issue {
    project_id: 1,
    no: 2,
    title: Some("b".repeat(100)),
    ..Issue::default()
  };
  let long_first = Issue {
    project_id: 1,
    no: 3,
    title: Some("a".repeat(100)),
    ..Issue::default()
  };
  let short_last = Issue {
    project_id: 1,
    no: 4,
    title: Some("b".repeat(10)),
    ..Issue::default()
  };

  let tight_bytes = settings.with_limits(Limits::untrusted().with(Limit::OperandBytes, 50));
  let tight_gate = Gate::untrusted(&tight_bytes).with_untrusted(false);
  let over_operand = Err(Rejection::Limit(LimitRejection::new(
    Limit::OperandBytes,
    50,
  )));
  assert_eq!(
    of.page(&tight_gate, &[short_first.clone(), long_last.clone()])
      .map(drop),
    over_operand
  );
  assert_eq!(
    of.page(&tight_gate, &[long_first, short_last]).map(drop),
    over_operand
  );

  let exact_bytes = settings.with_limits(Limits::untrusted().with(Limit::OperandBytes, 100));
  let exact_gate = Gate::untrusted(&exact_bytes).with_untrusted(false);
  assert!(
    of.page(&exact_gate, &[short_first.clone(), long_last.clone()])
      .is_ok()
  );

  // Limit::Token exceeded even when Limit::OperandBytes permits the operand.
  let tight_token = settings.with_limits(
    Limits::untrusted()
      .with(Limit::OperandBytes, 200)
      .with(Limit::Token, 64),
  );
  let token_gate = Gate::untrusted(&tight_token).with_untrusted(false);
  let too_long = of.page(&token_gate, &[short_first, long_last]).map(drop);
  assert!(
    matches!(too_long, Err(Rejection::TooLong(r)) if r.limit() == 64 && r.largest() > 64),
    "{too_long:?}"
  );

  // Limit::NumberBytes on a wide numeric sort key.
  let num_list = Request::<Weighted>::list()
    .order([Weighted::WEIGHT.asc()])
    .take(Take::first(2));
  let num_plan = Plan::check(num_list.into_asked().unwrap(), &server)
    .unwrap()
    .0;
  let num_of = Matcher::<Weighted>::new(&num_plan, &Loaded::new()).unwrap();
  let small_row = Weighted {
    id: 1,
    weight: BigNum(1),
  };
  let wide_row = Weighted {
    id: 2,
    weight: BigNum(10),
  };
  let tight_num = settings.with_limits(
    Limits::untrusted()
      .with(Limit::OperandBytes, 1_024)
      .with(Limit::NumberBytes, 32),
  );
  let num_gate = Gate::untrusted(&tight_num).with_untrusted(false);
  assert_eq!(
    num_of.page(&num_gate, &[small_row, wide_row]).map(drop),
    Err(Rejection::Limit(LimitRejection::new(
      Limit::NumberBytes,
      32
    )))
  );
  let ok_num = settings.with_limits(Limits::untrusted().with(Limit::NumberBytes, 256));
  let ok_num_gate = Gate::untrusted(&ok_num).with_untrusted(false);
  assert!(
    num_of
      .page(
        &ok_num_gate,
        &[
          Weighted {
            id: 1,
            weight: BigNum(1)
          },
          Weighted {
            id: 2,
            weight: BigNum(10)
          },
        ]
      )
      .is_ok()
  );

  // Seal failure on page and token emission.
  let broken = Gate::trusted(&settings).with_seal(&FailingSeal, b"bind");
  let mut sealed_plan = Plan::check(Request::<Issue>::list().into_asked().unwrap(), &broken)
    .unwrap()
    .0;
  sealed_plan.waive("a test").unwrap();
  let sealed_of = Matcher::<Issue>::new(&sealed_plan, &Loaded::new()).unwrap();
  let seal_fault = Err(Rejection::Token(TokenFault::Seal));
  assert_eq!(
    sealed_of.page(&broken, &[Issue::default()]).map(drop),
    seal_fault
  );
  assert_eq!(
    sealed_of.token(&broken, &Issue::default()).map(drop),
    seal_fault
  );
}

/// `Matcher::page` handles named-key requests (`by_id`, `by_ids`, `by_rows`, `targets`) and caps
/// unique-key queries at the number of requested keys even with duplicate input rows.
#[test]
fn pages_of_named_key_requests_hold_their_key_cap_and_order() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let viewer = Viewer { tenant: 1 };

  let row = |no| Issue {
    project_id: 1,
    no,
    tenant: 1,
    ..Issue::default()
  };
  let (r1, r2, r3) = (row(1), row(2), row(3));

  // `by_ids` with 2 keys and duplicate matching input rows caps at 2 and reports More::Yes.
  let ids_query = gate
    .check(Request::<Issue>::by_ids(&[(1, 1), (1, 2)]))
    .unwrap()
    .guard(&viewer)
    .unwrap();
  let ids_of = ids_query.matcher().unwrap();
  let page = ids_of.page(&gate, [&r2, &r1, &r3, &r1]).unwrap();
  assert_eq!(page.items().len(), 2);
  assert_eq!(
    page.items().iter().map(|r| r.no).collect::<Vec<_>>(),
    vec![1, 1]
  );
  assert_eq!((page.before(), page.after()), (More::No, More::Yes));

  // `by_id` caps at 1 row with duplicates and reports More::No with a single match.
  let id_query = gate
    .check(Request::<Issue>::by_id(&(1, 1)))
    .unwrap()
    .guard(&viewer)
    .unwrap();
  let id_of = id_query.matcher().unwrap();
  let dup = id_of.page(&gate, [&r1, &r1]).unwrap();
  assert_eq!(dup.items().len(), 1);
  assert_eq!((dup.before(), dup.after()), (More::No, More::Yes));
  let single = id_of.page(&gate, [&r1, &r2]).unwrap();
  assert_eq!(single.items().len(), 1);
  assert_eq!((single.before(), single.after()), (More::No, More::No));

  // `by_rows` enforces the same unique-key cap.
  let rows_query = gate
    .check(Request::<Issue>::by_rows([&r1, &r2]))
    .unwrap()
    .guard(&viewer)
    .unwrap();
  let rows_of = rows_query.matcher().unwrap();
  let by_rows_page = rows_of.page(&gate, [&r1, &r1, &r2]).unwrap();
  assert_eq!(by_rows_page.items().len(), 2);
  assert_eq!(
    (by_rows_page.before(), by_rows_page.after()),
    (More::No, More::Yes)
  );

  // Empty `by_ids` yields an empty page with no tokens and no more rows.
  let empty_query = gate
    .check(Request::<Issue>::by_ids(&[]))
    .unwrap()
    .guard(&viewer)
    .unwrap();
  let empty_page = empty_query
    .matcher()
    .unwrap()
    .page(&gate, [&r1, &r2])
    .unwrap();
  assert!(empty_page.items().is_empty());
  assert!(empty_page.start().is_none() && empty_page.end().is_none());
  assert_eq!(
    (empty_page.before(), empty_page.after()),
    (More::No, More::No)
  );

  // `targets` paginates forward and backward across multiple pages into the same sorted sequence.
  let source = Issue {
    project_id: 9,
    no: 99,
    tenant: 1,
    ..Issue::default()
  };
  let tied = |no| Issue {
    project_id: 1,
    no,
    tenant: 1,
    ties: vec![Tie {
      key: IssueKey {
        project_id: source.project_id,
        no: source.no,
      },
      note: None,
    }],
    ..Issue::default()
  };
  let all = [tied(5), row(4), tied(2), tied(1), row(6), tied(4), tied(3)];
  let request = Request::targets(Issue::TIED_FROM, [&source]);
  for last in [false, true] {
    let mut walked = pages(&request, &gate, &viewer, (last, 2), &all);
    if last {
      walked.reverse();
    }
    let nos: Vec<i64> = walked
      .iter()
      .flat_map(Page::items)
      .map(|row| row.no)
      .collect();
    assert_eq!(nos, vec![1, 2, 3, 4, 5], "last={last}");
  }
}
