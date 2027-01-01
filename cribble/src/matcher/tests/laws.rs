use super::*;
use crate::Take;

fn issue(project_id: i64, no: i64, tenant: i64, state: State, parent_no: Option<i64>) -> Issue {
  Issue {
    project_id,
    no,
    tenant,
    state,
    parent_no,
    ..Issue::default()
  }
}

/// A named-key request still enforces its entity guard, client filter, server scope and seek token.
#[test]
fn named_keys_hold_guards_filters_scopes_and_tokens() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let viewer = Viewer { tenant: 1 };

  let anchor = issue(1, 1, 1, State::Todo, Some(10));
  let order = [Issue::NO.asc()];
  let cursor_query = gate
    .check(Request::<Issue>::list().order(order))
    .unwrap()
    .guard(&viewer)
    .unwrap();
  let cursor = cursor_query
    .matcher()
    .unwrap()
    .token(&gate, &anchor)
    .unwrap();

  let pass = issue(1, 2, 1, State::Todo, Some(10));
  let wrong_tenant = issue(1, 2, 2, State::Todo, Some(10));
  let wrong_filter = issue(1, 2, 1, State::Done, Some(10));
  let wrong_scope = issue(1, 2, 1, State::Todo, Some(99));
  let at_cursor = issue(1, 1, 1, State::Todo, Some(10));
  let unnamed = issue(1, 9, 1, State::Todo, Some(10));

  let check = |request: Request<Issue>, rows: &[(&str, &Issue, bool)]| {
    let query = gate
      .check(
        request
          .filter(Issue::STATE.eq(State::Todo))
          .order(order)
          .take(Take::first(10).after(cursor.as_str())),
      )
      .unwrap()
      .guard(&viewer)
      .unwrap()
      .narrow(Issue::PARENT_NO.eq(10))
      .unwrap();
    let of = query.matcher().unwrap();
    for (label, row, want) in rows {
      assert_eq!(of.matches(*row), *want, "{label}");
    }
  };

  let keys = [(1, 1), (1, 2)];
  let cases = [
    ("pass", &pass, true),
    ("wrong_tenant", &wrong_tenant, false),
    ("wrong_filter", &wrong_filter, false),
    ("wrong_scope", &wrong_scope, false),
    ("at_cursor", &at_cursor, false),
    ("unnamed", &unnamed, false),
  ];
  check(Request::by_ids(&keys), &cases);
  check(Request::by_rows([&anchor, &pass]), &cases);
  check(
    Request::by_id(&(1, 2)),
    &[
      ("pass", &pass, true),
      ("wrong_tenant", &wrong_tenant, false),
      ("wrong_filter", &wrong_filter, false),
      ("wrong_scope", &wrong_scope, false),
      ("unnamed", &unnamed, false),
    ],
  );
  check(Request::by_id(&(1, 1)), &[("at_cursor", &at_cursor, false)]);

  // Target lookups through a collection of references hold the same five conditions.
  let source = issue(7, 42, 1, State::Todo, None);
  let tied_to = |mut row: Issue| {
    row.ties.push(Tie {
      key: IssueKey {
        project_id: source.project_id,
        no: source.no,
      },
      note: None,
    });
    row
  };
  let t_pass = tied_to(pass.clone());
  let t_wrong_tenant = tied_to(wrong_tenant.clone());
  let t_wrong_filter = tied_to(wrong_filter.clone());
  let t_wrong_scope = tied_to(wrong_scope.clone());
  let t_at_cursor = tied_to(at_cursor.clone());
  let t_untied = pass.clone();
  check(
    Request::targets(Issue::TIED_FROM, [&source]),
    &[
      ("targets pass", &t_pass, true),
      ("targets wrong_tenant", &t_wrong_tenant, false),
      ("targets wrong_filter", &t_wrong_filter, false),
      ("targets wrong_scope", &t_wrong_scope, false),
      ("targets at_cursor", &t_at_cursor, false),
      ("targets untied", &t_untied, false),
    ],
  );
}

/// A row by hand that gives a number where its type says text.
struct WrongNumber<E>(PhantomData<E>);

impl<E> Row for WrongNumber<E> {
  type Of = E;

  fn cell(&self, _: u16) -> Cell<'_> {
    Cell::Value(Number::int(1).into())
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

/// Non-text cells meet neither `contains` nor `ends_with`, nor their negations.
#[test]
fn non_text_cells_meet_neither_infix_nor_suffix_nor_their_not() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let all = [
    Issue::TITLE.contains("1"),
    Issue::TITLE.ends_with("1"),
    Issue::TITLE.ascii_ci().contains("1"),
    Issue::TITLE.ascii_ci().ends_with("1"),
  ];
  for filter in all {
    for one in [filter.clone(), !filter] {
      let query = gate.check(one).unwrap().without_guard("a test").unwrap();
      let of = query.matcher().unwrap();
      assert!(!of.matches(&WrongNumber::<Issue>(PhantomData)));
    }
  }
}

/// An empty needle is found in every haystack without calling the prefix table.
#[test]
fn empty_needle_is_found_directly_by_has() {
  for folded in [false, true] {
    assert!(has(b"abc", b"", &[], folded));
    assert!(has(b"", b"", &[], folded));
  }
}
