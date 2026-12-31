use super::*;
use crate::{
  Filter,
  fixture::entities::*,
  guard::{NeedsGuard, Ready},
};
use std::thread;

/// A filter is a request, and what comes out can be read only once its guard is given.
#[test]
fn a_query_says_by_its_type_whether_its_guard_is_there() {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let query: Checked<Issue, NeedsGuard<Viewer>> = gate.check(Issue::NO.eq(1)).unwrap();
  let query: Checked<Issue, Ready> = query.guard(&Viewer { tenant: 1 }).unwrap();
  assert!(query.matcher().is_ok());
  // one without a guard is there at once
  let query: Checked<Label, Ready> = gate.check(Request::list()).unwrap();
  assert_eq!(query.entities().count(), 1);
}

/// It can be sent to another thread, and kept there, whatever its entity is made of.
#[test]
fn a_query_asks_nothing_of_its_entity() {
  fn of<T: Clone + Send + Sync + 'static>() {}
  type Raw = *const u8;
  of::<Checked<Raw, Raw>>()
}

/// What goes over a tree calls itself for each group and each scope. Here they are as deep as the
/// caps let.
#[test]
fn a_query_at_its_caps_needs_little_stack() {
  let deep =
    |f: Filter<Issue>, n: i64| (0..n).fold(f, |f, n| f.and(Issue::NO.eq(n)).or(Issue::NO.eq(n)));
  let body = move || {
    let settings = Settings::new();
    let gate = Gate::trusted(&settings);
    let asked = |f| {
      gate
        .check(f)
        .and_then(|query| query.guard(&Viewer { tenant: 1 }))
    };
    // eight relations and 32 groups, and one more of each
    let parts = |n| (0..n).fold(Issue::NO.eq(1), |f, _| Issue::PARENT.is(deep(f, 2)));
    let query = asked(parts(8)).unwrap();
    assert_eq!((query.cost().scopes(), query.cost().depth()), (8, 32));
    assert!(asked(deep(parts(8), 1)).is_err() && asked(parts(9)).is_err());
    let twice = query
      .clone()
      .narrow(parts(7))
      .unwrap()
      .copy_in(&std::alloc::Global);
    assert!(twice.is_ok());
    // what is told of a row
    let label = Issue::BATCHES.any(Batch::LABEL_IDS.has(3));
    let query = asked(deep(label, 16)).unwrap();
    let row = Issue {
      tenant: 1,
      no: 15,
      ..Issue::default()
    };
    assert!(query.matcher().unwrap().matches(&row))
  };
  let small = thread::Builder::new().stack_size(256 << 10);
  small.spawn(body).unwrap().join().unwrap()
}
