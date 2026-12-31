//! Items that a generator wrote, for types that stand elsewhere in its crate: `generator.rs` makes them.

use cribble::{
  Borrows, Cell, Filter, GuardIn, Holds, Length, LiftIn, Memory, Meta, Number, Row, Scalar,
  ValueRef, check_row,
};
use cribble_testkit::memory::Metered;

mod rows {
  use packvec::Utf8Bytes;
  use std::alloc::{Allocator, Global};

  #[derive(Debug, PartialEq)]
  pub enum State {
    Todo,
    Done,
  }

  #[derive(Debug, PartialEq)]
  pub enum Level {
    Low,
    Other(u32),
  }

  pub enum Sort<A: Allocator = Global> {
    Bug,
    Other(Utf8Bytes<A>),
  }

  #[derive(Debug, PartialEq)]
  pub struct UserId(pub i64);

  #[derive(Debug, PartialEq)]
  pub struct Digest {
    pub bytes: [u8; 4],
    pub seen: bool,
  }

  pub struct Nick<A: Allocator = Global>(pub Utf8Bytes<A>);

  #[derive(Debug, PartialEq)]
  pub struct Rights(pub u32);

  pub struct Project {
    pub id: i64,
    pub name: String,
  }

  pub struct Issue {
    pub project_id: i64,
    pub no: i64,
    pub parent_no: Option<i64>,
    pub hash: Option<Vec<u8>>,
    pub also_in: Vec<i64>,
    pub stay: Stay,
  }

  /// Its fields are out of reach, and its methods lend them.
  pub struct Stay {
    from: i64,
    to: i64,
  }

  impl Stay {
    pub fn new(from: i64, to: i64) -> Self {
      Self { from, to }
    }

    pub fn start(&self) -> &i64 {
      &self.from
    }

    pub fn end(&self) -> &i64 {
      &self.to
    }
  }

  pub struct Note<A: Allocator = Global> {
    pub text: Utf8Bytes<A>,
  }
}

/// A row is seen by whoever asks for its project.
impl GuardIn for rows::Issue {
  type By = i64;

  fn guard_in<'m>(project: &i64, memory: Memory<'m>) -> Filter<Self, Memory<'m>> {
    generated::IssueFields::PROJECT_ID
      .within(memory)
      .eq(*project)
  }
}

mod generated {
  include!("generated/scalars.rs");
  include!("generated/rows.rs");
}

mod setters {
  use cribble::input::*;
  use std::fmt::Debug;

  include!("generated/setters.rs");
}

/// Whoever decodes a wire begins with nothing, and knows an input by the names of its fields alone.
#[test]
fn an_input_is_filled_by_the_names_of_its_fields() {
  let mut filled = vec![];
  setters::fill(|input| filled.push(format!("{input:?}")));
  let inputs = cribble_model::inputs().iter().map(|input| {
    let fields = input.fields().map(|f| format!("{}: null", f.rust()));
    let fields: Vec<_> = fields.collect();
    format!("{} {{ {} }}", input.name(), fields.join(", "))
  });
  assert_eq!(filled, inputs.collect::<Vec<_>>())
}

#[test]
fn the_items_are_whole() {
  use rows::*;
  assert_eq!(State::ENUM.unwrap().name(), "state");
  assert_eq!(State::lower(&State::Done), "done");
  assert_eq!(Level::lower(&Level::Other(9)), Number::int(9));
  let text = ValueRef::Text;
  assert_eq!(
    <State as LiftIn<()>>::lift_in(text("todo"), &()),
    Ok(State::Todo)
  );
  let memory = Metered::granting_all();
  let long = "a name that does not lie in the handle";
  let made = <Sort<&Metered>>::lift_in(text(long), &&memory).unwrap();
  assert!(memory.held() > 0 && <Sort<&Metered>>::lower(&made) == long);
  assert!(matches!(
    <Sort<&Metered>>::read_in(text("bug"), &&memory),
    Ok(Sort::Bug)
  ));
  let nick = <Nick<&Metered>>::lift_in(text(long), &&memory).unwrap();
  assert_eq!(
    <Nick as Borrows<Nick<&Metered>>>::lower_borrowed(&nick),
    long
  );
  assert_eq!(<Nick as Borrows<str>>::lower_borrowed("ada"), "ada");
  assert_eq!(UserId::lower(&UserId(7)), Number::int(7));
  let digest = <Digest as LiftIn<()>>::lift_in(ValueRef::Bytes(&[1, 2, 3, 4]), &());
  let whole = Digest {
    bytes: [1, 2, 3, 4],
    seen: false,
  };
  assert_eq!((digest, Digest::LENGTH), (Ok(whole), Length::exactly(4)));
  assert_eq!(
    (Rights::ADMIN, Rights::HOLDS),
    (Rights(0x40), Holds::flags(0x41))
  );
}

#[test]
fn the_rows_are_whole() {
  use generated::{IssueFields, ProjectFields, StayFields};
  use rows::*;
  let issue = Issue {
    project_id: 1,
    no: 2,
    parent_no: None,
    hash: Some(vec![7, 8]),
    also_in: vec![3, 4],
    stay: Stay::new(5, 9),
  };
  assert_eq!(check_row(&issue), Ok(()));
  assert!(matches!(
    issue.cell(3),
    Cell::Value(ValueRef::Bytes([7, 8]))
  ));
  let Cell::Row(stay) = issue.cell(5) else {
    panic!("a composite is lent as a row")
  };
  assert!(matches!(stay.cell(1), Cell::Value(ValueRef::Number(v)) if v == Number::int(9)));
  let mut also = 0;
  issue.each(4, &mut |_| {
    also += 1;
    false
  });
  assert_eq!(also, 2);
  let project = Project {
    id: 1,
    name: "web".into(),
  };
  assert_eq!(check_row(&project), Ok(()));
  let memory = Metered::granting_all();
  let note = <packvec::Utf8Bytes<&Metered>>::lift_in(
    ValueRef::Text("a longer note than fits in a handle"),
    &&memory,
  );
  assert_eq!(
    check_row(&Note {
      text: note.unwrap()
    }),
    Ok(())
  );

  let of = Meta::of::<Issue>();
  assert_eq!(
    (of.name(), of.was(), of.revision(), of.is_guarded()),
    ("Issue", &["Ticket"][..], 2, true)
  );
  let of_the_web = IssueFields::PROJECT.is(ProjectFields::NAME.borrowed().eq("web"));
  let _: Filter<Issue> = IssueFields::PARENT.is(of_the_web);
  let _: Filter<Issue> = IssueFields::PARTS.any(IssueFields::STAY.then(StayFields::END).gt(3));
}
