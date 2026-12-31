use super::*;
use crate::{Elements, Param, Sqlite, Storage, Table, samples::*};
use cribble_testkit::memory::whole_or_out_of_memory;
use std::{
  alloc::Global,
  string::{String, ToString},
};

const PROJECTS: Name<Project> = Name::new("project");
const ISSUES: Name<Issue> = Name::new("issue");
const BOARDS: Name<Board> = Name::new("board");
const LOG: Name<HTTPLogLine> = Name::new("line");
const LAMPS: Name<Lamp> = Name::new("lamp");

#[derive(Clone, Copy, PartialEq, cribble::Scalar)]
#[cribble(store = name)]
enum Light {
  On,
  #[cribble(unknown)]
  Other(u32),
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Lamp {
  #[cribble(key)]
  id: i64,
  light: Light,
}

/// Five entities, in the forms that their types have by themselves but for three words.
fn tables<A: Allocator + Clone>(alloc: A) -> Tables<Sqlite, A> {
  let project = Table::new_in(PROJECTS, alloc.clone())
    .lacks(Project::ISSUES)
    .lacks(Project::PLAN);
  let phones = Elements::new_in(alloc.clone()).column(Phone::NUMBER, "no");
  let issue = Table::new_in(ISSUES, alloc.clone())
    .stored(Issue::BUDGET, Storage::coefficient(2))
    .elements(Issue::PHONES, phones)
    .null_when_empty(Issue::PHONES)
    .null_when_empty(Issue::HOME)
    .lacks(Issue::HASH)
    .lacks(Issue::PLAN);
  let set = Tables::builder_in(Sqlite, alloc.clone())
    .with_instants(Storage::UnixMs)
    .with(project)
    .with(issue)
    .with(Table::new_in(BOARDS, alloc.clone()))
    .with(Table::new_in(LAMPS, alloc.clone()))
    .with(Table::new_in(LOG, alloc));
  set.build().unwrap_or_else(|faults| panic!("{faults}"))
}

/// Each sort of member, by the cell that lies in a database.
#[test]
fn is_the_form() {
  let set = tables(Global);
  let is = |made: Result<Encoded<'_>, EncodeError>, cell: Param<'_>| {
    assert_eq!(made.unwrap().param(), cell);
  };
  let null = || Param::Null;

  is(
    set.encode(PROJECTS, Project::ID, &ProjectId(7)),
    Param::I64(7),
  );
  is(
    set.encode(PROJECTS, Project::NAME, "Zoo"),
    Param::Text("Zoo"),
  );
  is(
    set.encode(PROJECTS, Project::OPENED, &At(-5)),
    Param::I64(-5),
  );
  is(
    set.encode(PROJECTS, Project::COLOUR, &Colour::DarkBlue),
    Param::Text("dark_blue"),
  );

  is(
    set.encode(ISSUES, Issue::STATE, &State::Done),
    Param::I64(2),
  );
  is(
    set.encode(ISSUES, Issue::BUDGET, &Cents(-150)),
    Param::I64(-150),
  );
  is(set.encode(ISSUES, Issue::PARENT_NO, None::<&i64>), null());
  is(
    set.encode(ISSUES, Issue::PARENT_NO, Some(&3)),
    Param::I64(3),
  );
  let title = Some(String::from("a title"));
  is(
    set.encode(ISSUES, Issue::TITLE, title.as_deref()),
    Param::Text("a title"),
  );
  is(
    set.encode(ISSUES, Issue::HOME.then(Home::CITY), "Bonn"),
    Param::Text("Bonn"),
  );
  let spot = Issue::HOME.then(Home::SPOT.then(Spot::X));
  is(set.encode(ISSUES, spot, &0.5), Param::F64(0.5));
  is(set.encode(ISSUES, spot, None::<&f64>), null());

  let digest = [0xab; 16];
  is(
    set.encode(LOG, HTTPLogLine::DIGEST, &digest),
    Param::Bytes(&digest),
  );
  is(set.encode(LOG, HTTPLogLine::OK, &true), Param::I64(1));
  is(set.encode(LOG, HTTPLogLine::TOOK, &1.5), Param::F64(1.5));
  is(set.encode(LOG, HTTPLogLine::LETTER, &'é'), Param::I64(0xe9));
  is(
    set.encode(LOG, HTTPLogLine::RIGHTS, &Rights(0x41)),
    Param::I64(0x41),
  );
  let mut size = [0xff; 16];
  size[0] = 0x7f;
  is(set.encode(LOG, HTTPLogLine::SIZE, &-1), Param::Bytes(&size));
  is(set.encode(LOG, HTTPLogLine::BODY, None::<&[u8]>), null());
  is(
    set.encode(LOG, HTTPLogLine::SHIFT.then(Shift::HOURS), &8),
    Param::I64(8),
  );

  // an element that is a value, one of a set, and members of two that are composites
  is(
    set.encode_element(ISSUES, Issue::TAGS, Issue::TAGS.item(), "ui"),
    Param::Text("ui"),
  );
  let watched = Issue::WATCHES.item();
  is(
    set.encode_element(ISSUES, Issue::WATCHES, watched, &ProjectId(9)),
    Param::I64(9),
  );
  is(
    set.encode_element(ISSUES, Issue::PHONES, Phone::KIND, None::<&str>),
    null(),
  );
  is(
    set.encode_element(ISSUES, Issue::PHONES, Phone::NUMBER, "110"),
    Param::Text("110"),
  );
  is(
    set.encode_element(BOARDS, Board::TIES, Tie::AT, &At(1)),
    Param::I64(1),
  );
  // the null of an element that has none of its own columns null while it is there
  let start = set.encode_element(LOG, HTTPLogLine::SHIFTS, Shift::START, None::<&i64>);
  is(start, null());
}

/// Each refusal names the table and the member, and shows no value.
#[test]
fn by_name() {
  let set = tables(Global);
  let why = |made: Result<Encoded<'_>, EncodeError>| made.unwrap_err().to_string();
  let archive = Name::<Issue>::new("archive");
  let title = Issue::TITLE;
  let told = [
    (
      why(set.encode(archive, title, "a secret")),
      "no mapping of the set has Issue.title in archive",
    ),
    (
      why(set.encode(Name::<Issue>::new("project"), title, "a secret")),
      "no mapping of the set has Issue.title in project",
    ),
    (
      why(set.encode(ISSUES, Issue::HASH, &5)),
      "issue: Issue.hash is lacked by this table",
    ),
    (
      why(set.encode(ISSUES, title, "a \0 secret")),
      "issue: Issue.title: a text with a NUL, where a dump of the database would cut it",
    ),
    (
      why(set.encode(PROJECTS, Project::NAME, None::<&str>)),
      "project: Project.name: a null, where a value has to be",
    ),
    (
      why(set.encode(PROJECTS, Project::NAME, "x".repeat(81).as_str())),
      "project: Project.name: longer than 80 bytes",
    ),
    (
      why(set.encode(PROJECTS, Project::ID, &ProjectId(u64::MAX))),
      "project: Project.id: outside what the column can hold",
    ),
    (
      why(set.encode_element(ISSUES, Issue::PHONES, Phone::NUMBER, None::<&str>)),
      "issue: Issue.phones.number: a null, where a value has to be",
    ),
    (
      why(set.encode(LAMPS, Lamp::LIGHT, &Light::Other(7))),
      "lamp: Lamp.light: `Light` is stored by name, and its unknown value 7 has none",
    ),
  ];
  for (said, expected) in told {
    assert_eq!(said, expected)
  }
  // SQLite finds a table by its letters, whatever their size
  let same = Name::<Issue>::qualified("Main", "ISSUE");
  assert_eq!(
    set.encode(same, title, "a").unwrap().param(),
    Param::Text("a")
  );
}

/// A member of an element that lies deeper than a way from the entity goes is told as the collection.
#[test]
fn by_the_name_of_the_collection() {
  let knots = knots().lacks(inner(7).then(Knot::A));
  let set = Tables::builder(Sqlite).with(Table::new(NETS).elements(KNOTS, knots));
  let set = set.build().unwrap();
  let why = |steps| {
    let member = inner(steps).then(Knot::A);
    let made = set.encode_element(NETS, KNOTS, member, &i64::MIN);
    made.map(|_| ()).map_err(|why| why.to_string())
  };
  assert_eq!(why(6), Ok(()));
  assert_eq!(
    why(7).unwrap_err(),
    "net: Net.core.knots is lacked by this table"
  );
}

/// A long number takes memory of the set's own, and says so if there is none.
#[test]
fn memory() {
  const WIDE: Name<Wide> = Name::new("wide");
  let asked = whole_or_out_of_memory(|alloc| {
    let set = Tables::builder_in(Sqlite, alloc)
      .with(Table::new_in(WIDE, alloc).stored(Wide::SIZE, Storage::TextNumber))
      .build();
    let set = match set {
      Ok(set) => set,
      Err(faults) => return faults.to_string(),
    };
    match set.encode(WIDE, Wide::SIZE, &i128::MIN) {
      Ok(cell) => std::format!("{:?}", cell.param()),
      Err(why) => why.to_string(),
    }
  });
  assert!(asked > 5, "{asked}");
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Wide {
  #[cribble(key)]
  id: i64,
  size: i128,
}
