//! A server with a thread for each core. What its guards are made from holds an `Rc`, and stays with
//! its queries on their thread. A query with an ordinary context goes wherever it is sent.
//!
//! case_a_shared_context_to_another_thread: E0277, "`Rc<[i64]>` cannot be sent between threads safely"
//! case_a_shared_context_in_a_static: E0277, "`Rc<[i64]>` cannot be shared between threads safely"
//! case_a_memory_to_another_thread: E0277, "`Rc<std::alloc::Global>` cannot be sent between threads safely"
//! case_any_query_to_another_thread: E0277, "cannot be sent between threads safely"
#![allow(unexpected_cfgs)]

use cribble::{guard::*, path::*, *};
use std::{alloc::Global, rc::Rc, sync::LazyLock, thread};

/// Which teams its user is in. Every query of a request shares the list.
#[derive(Clone)]
struct Local {
  teams: Rc<[i64]>,
}

/// The same for a service whose requests go from thread to thread.
#[derive(Clone)]
struct Viewer {
  team: i64,
}

macro_rules! entity {
  ($E:ident, $guarding:ty, [$($relation:expr)?]) => {
    #[derive(Debug, Default)]
    struct $E {
      id: i64,
      team: i64,
    }

    impl $E {
      const ID: Path<$E, i64> = Path::new(0);
      const TEAM: Path<$E, i64> = Path::new(1);
    }

    impl Row for $E {
      type Of = Self;

      fn cell(&self, member: u16) -> Cell<'_> {
        match member {
          0 => Cell::Value(i64::lower(&self.id).into()),
          1 => Cell::Value(i64::lower(&self.team).into()),
          _ => Cell::Null,
        }
      }

      fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        None
      }
    }

    impl Members for $E {
      type Guarding = $guarding;
      const PARTS: Parts = Parts::new(
        stringify!($E),
        &[$E::ID.named("id"), $E::TEAM.named("team")],
        &[$($relation.raw())?],
      );
    }

    impl Entity for $E {
      type Key = i64;
      type KeyPaths = (Path<$E, i64>,);
      const KEY: Self::KeyPaths = ($E::ID,);
    }
  };
}

entity!(Task, NeedsGuard<Local>, [Task::OWNER]);
entity!(Team, NeedsGuard<Local>, []);
entity!(Note, NeedsGuard<Viewer>, []);
entity!(Label, Ready, []);

impl Task {
  const OWNER: Link<Task, Team, One> = Link::reference(0, "owner", &[pair(Task::TEAM, Team::ID)]);
}

impl Guarded for Task {
  type By = Local;

  fn guard(by: &Local) -> Filter<Self> {
    Task::TEAM.is_in(by.teams.iter().copied())
  }
}

impl Guarded for Team {
  type By = Local;

  fn guard(by: &Local) -> Filter<Self> {
    Team::ID.is_in(by.teams.iter().copied())
  }
}

impl Guarded for Note {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Note::TEAM.eq(by.team)
  }
}

/// It does not compile for a type that has the trait: there are two ways to say `A` then.
macro_rules! is_not {
  ($Trait:ident: $($T:ty),+) => {{
    trait Unless<A> {
      const DONE: bool = true;
    }
    impl<T: ?Sized> Unless<()> for T {}
    impl<T: ?Sized + $Trait> Unless<u8> for T {}
    $(let _ = <$T as Unless<_>>::DONE;)+
  }};
}

#[test]
fn a_query_goes_where_its_context_and_its_memory_can() {
  fn is<T: Clone + Send + Sync + 'static>() {}
  is::<Checked<Note>>();
  is::<Checked<Note, NeedsGuard<Viewer>>>();
  is::<Checked<Label>>();
  type Waiting = Checked<Task, NeedsGuard<Local>>;
  type There = Checked<Note, Ready, Rc<Global>>;
  is_not!(Send: Checked<Task>, Waiting, There, Checked<Label, Ready, Rc<Global>>);
  is_not!(Sync: Checked<Task>, Waiting, There, Checked<Label, Ready, Rc<Global>>);
  // whoever reads rows by it holds no context
  fn read<T: Send + Sync>() {}
  read::<Matcher<'static, 'static, Task>>()
}

#[test]
fn a_context_of_one_thread_stays_with_its_query() -> Result<(), Rejection> {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let by = Local {
    teams: [3, 5].into(),
  };
  let query = gate.check(Task::ID.gt(1))?.guard(&by)?;
  let row = |id, team| Task { id, team };
  let rows = [row(1, 3), row(2, 3), row(2, 4), row(9, 5)];
  let seen = |query: &Checked<Task>| {
    let is = query.matcher().unwrap();
    rows.each_ref().map(|row| is.matches(row))
  };
  assert_eq!(seen(&query), [false, true, false, true]);
  // each copy shares the list, in another memory too
  let copies = (query.clone(), query.copy_in(Rc::new(Global))?);
  assert_eq!(Rc::strong_count(&by.teams), 4);
  drop(copies);
  // what comes later gets its guard from what the query keeps
  let query = query.narrow(Task::ID.lt(9))?;
  assert_eq!(seen(&query), [false, true, false, false]);
  let query = query.narrow(Task::OWNER.is(Team::TEAM.eq(1)))?;
  assert!(query.entities().map(Meta::name).eq(["Task", "Team"]));
  assert_eq!(Rc::strong_count(&by.teams), 2);
  Ok(())
}

static NOTES: LazyLock<Checked<Note>> = LazyLock::new(|| {
  let settings = Settings::new();
  let query = Gate::trusted(&settings).check(Note::ID.gt(1)).unwrap();
  query.guard(&Viewer { team: 3 }).unwrap()
});

#[test]
fn an_ordinary_query_is_kept_in_a_static_and_sent() {
  let row = |team| Note { id: 2, team };
  let sent = NOTES.clone();
  let there = thread::spawn(move || sent.matcher().unwrap().matches(&row(3)));
  assert!(there.join().unwrap());
  assert!(!NOTES.matcher().unwrap().matches(&row(4)))
}

/// A function over any entity says that it sends the query.
fn elsewhere<E: Entity>(query: Checked<E>) -> usize
where
  <E::Guarding as GuardWord>::Context: Send,
{
  thread::spawn(move || query.entities().count())
    .join()
    .unwrap()
}

#[test]
fn a_query_of_any_entity_is_sent() {
  assert_eq!(elsewhere(NOTES.clone()), 1);
}

#[cfg(case_a_shared_context_to_another_thread)]
fn wrong(query: Checked<Task>) {
  thread::spawn(move || query.is_never());
}

#[cfg(case_a_shared_context_in_a_static)]
static WRONG: LazyLock<Option<Checked<Task>>> = LazyLock::new(|| None);

#[cfg(case_a_memory_to_another_thread)]
fn wrong(query: Checked<Label, Ready, Rc<Global>>) {
  thread::spawn(move || query.is_never());
}

#[cfg(case_any_query_to_another_thread)]
fn wrong<E: Entity>(query: Checked<E>) {
  thread::spawn(move || query.is_never());
}
