use super::*;
use crate::{Elements, Fault, Index, Name, Sqlite, samples::*};
use cribble::{
  FieldPath, Filter, Guarded, Item, Path,
  input::{Nulls, Presence},
  path::Stored,
};
use cribble_testkit::memory::whole_or_out_of_memory;
use std::{
  collections::BTreeSet,
  fmt::Write as _,
  format,
  string::{String, ToString},
};

const OLD_PROJECTS: Name<Project> = Name::new("old_project");
const OPEN: Name<Issue> = Name::new("open_issue");
const OLD_PLANS: Name<Plan> = Name::new("old_plan");
const OLD_BOARDS: Name<Board> = Name::new("old_board");
const NESTS: Name<Nest> = Name::new("nest");
const METERS: Name<Meter> = Name::new("meter");
const ALBUMS: Name<Album> = Name::new("album");
const GUESTS: Name<Guest> = Name::new("guest");

fn bare() -> Builder<Sqlite> {
  Tables::builder(Sqlite)
}

fn builder() -> Builder<Sqlite> {
  bare().with_instants(Storage::UnixMs)
}

/// A project, an issue, a plan and a board from which nothing leads.
fn project(table: Table<Project>) -> Table<Project> {
  table.lacks(Project::ISSUES).lacks(Project::PLAN)
}

fn issue(table: Table<Issue>) -> Table<Issue> {
  planned(table).lacks(Issue::PLAN)
}

/// An issue that leads to its plan alone.
fn planned(table: Table<Issue>) -> Table<Issue> {
  table
    .lacks(Issue::PROJECT)
    .lacks(Issue::WATCHED)
    .lacks(Issue::PARENT)
    .lacks(Issue::PARTS)
    .lacks(Issue::TIED)
    .lacks(Issue::HOME.to(Home::OWNER))
}

fn plan(table: Table<Plan>) -> Table<Plan> {
  table.lacks(Plan::PROJECT)
}

fn board(table: Table<Board>) -> Table<Board> {
  table.lacks(Board::TIES.each(Tie::ISSUE))
}

/// A composite in its elements has a relation.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Guest {
  #[cribble(key)]
  id: i64,
  stays: Vec<Stay>,
}

#[derive(Clone, cribble::Composite)]
struct Stay {
  // not in the same place as the collection
  home: Home,
  night: i64,
}

/// A set as lines.
fn shown<A: Allocator>(tables: &Tables<Sqlite, A>) -> String {
  let set = tables.set();
  let mut out = String::new();
  for (n, table) in set.tables().iter().enumerate() {
    let kind = if table.is_view() { "view" } else { "table" };
    let large = if table.is_large() { " large" } else { "" };
    writeln!(out, "{kind} {}{large}", table.name()).unwrap();
    let path = |at| FieldPath::new(table.of(), at);
    let columns = |out: &mut String, of, blank| {
      for c in set.columns(of) {
        let mark = |has, mark| if has { mark } else { "" };
        writeln!(
          out,
          "{blank}{} {}{}{}{}",
          set.name(c.name()),
          c.form().storage(),
          mark(c.is_nullable(), " null"),
          mark(c.is_checked(), " checked"),
          mark(c.has_checked_values(), " values"),
        )
        .unwrap()
      }
    };
    columns(&mut out, table.columns(), "  ");
    for list in set.lists(table.lists()) {
      assert_eq!(list.of(), n as u32);
      let part = list.part().map(|part| format!("{part}."));
      let part = part.unwrap_or_default();
      writeln!(
        out,
        "  {}: {part}{}",
        path(list.at()),
        set.name(list.name())
      )
      .unwrap();
      columns(&mut out, list.columns(), "    ")
    }
    for end in set.ends(table.ends()) {
      let to = set.tables()[end.to() as usize].name();
      let enforced = if end.is_enforced() { " enforced" } else { "" };
      let unindexed = if end.is_unindexed() { " unindexed" } else { "" };
      writeln!(out, "  {} -> {to}{enforced}{unindexed}", path(end.at())).unwrap()
    }
  }
  out
}

/// The set as lines, or everything that is wrong with it.
fn lines<A: Allocator + Clone>(builder: Builder<Sqlite, A>) -> String {
  match builder.build() {
    Ok(tables) => shown(&tables),
    Err(faults) => faults.to_string(),
  }
}

/// How a member of one of the mappings lies.
fn form<E, K, N: Stored>(tables: &Tables<Sqlite>, n: usize, member: Path<E, K, N>) -> Storage {
  let set = tables.set();
  let column = set.column(set.tables()[n].columns(), member.steps());
  column.unwrap().form().storage()
}

/// What nobody states. A change here is a break for every database that is there.
#[test]
fn names_are_frozen() {
  let expected = "\
table project
  id i64
  name text
  opened unix-ms checked
  colour text
  Project.issues -> issue
  Project.plan -> plan
table issue
  no i64
  project_id i64
  parent_no i64 null
  title text null
  state i64
  budget decimal(9,2) null checked
  hash u128 checked
  seen unix-ms null checked
  has_phones bool checked
  home_city text null
  home_owner_id i64 null
  home_spot_x f64 null
  home_spot_y f64 null
  Issue.tags: issue_tags
    issue_project_id i64
    issue_no i64
    position i64
    value text
  Issue.watches: issue_watches
    issue_project_id i64
    issue_no i64
    value i64
  Issue.phones: issue_phones
    issue_project_id i64
    issue_no i64
    position i64
    kind text null
    number text
  Issue.home.owner -> project
  Issue.project -> project
  Issue.watched -> project
  Issue.parent -> issue
  Issue.parts -> issue
  Issue.tied -> board
  Issue.plan -> plan
table comment
  id i64
  project_id i64
  issue_no i64
  body text
  Comment.issue -> issue
table plan
  id i64
  project_id i64
  amount decimal(9,2) checked
  Plan.project -> project
table board
  name text
  Board.ties: board_ties
    board_name text
    position i64
    project_id i64
    no i64 null
    at unix-ms null checked
  Board.ties.issue -> issue
table http_log_line
  digest blob(16) checked
  ok bool checked
  took f64
  letter i64
  rights i64
  size i128 checked
  body blob null
  shift_start i64
  shift_end i64
  shift_hours i64
  HTTPLogLine.shifts: http_log_line_shifts
    http_log_line_digest blob(16) checked
    position i64
    start i64 null
    end i64 null
    hours i64 null
";
  assert_eq!(lines(all(Global)), expected);
}

/// Each fault in a set that has it alone, and beside it the set that is one word away and builds.
#[test]
fn one_set_for_each_fault() {
  fn one(wrong: Builder<Sqlite>, right: Builder<Sqlite>, text: &str) {
    let faults = wrong.build().expect_err(text);
    assert_eq!(faults.to_string(), text);
    assert_eq!(faults.len(), text.lines().count());
    if let Err(faults) = right.build() {
      panic!("beside {text}\n{faults}")
    }
  }

  let projects = || project(Table::new(PROJECTS));
  let plans = || plan(Table::new(PLANS));
  let boards = || board(Table::new(BOARDS));
  let logs = || Table::new(LOG);
  let meters = || Table::new(METERS);

  // ForAll
  one(
    bare().with_instants(Storage::Bool),
    bare().with_instants(Storage::UnixNs),
    "`with_instants`: no instant is stored as `bool`",
  );
  one(
    bare().with_u64s(Storage::UnixMs),
    bare().with_u64s(Storage::unsigned(64)),
    "`with_u64s`: no `u64` is stored as `unix-ms`",
  );

  // Unfit
  one(
    bare().with(projects()),
    bare().with(projects().stored(Project::OPENED, Storage::UnixS)),
    "project: Project.opened is an instant, and its unit is said nowhere: \
     `with_instants(Storage::UnixMs)` says it for all of them, and `stored` for this one",
  );
  one(
    bare().with(meters()),
    bare().with(meters().stored(Meter::VALUE, Storage::I64)),
    "meter: Meter.value does not say which numbers it holds: `stored` says how they lie",
  );
  one(
    bare().with(plans().stored(Plan::AMOUNT, Storage::coefficient(3))),
    bare().with(plans().stored(Plan::AMOUNT, Storage::coefficient(2))),
    "plan: Plan.amount cannot be stored as `coefficient(3)`: its scale is another",
  );
  one(
    bare().with(logs().stored(HTTPLogLine::SIZE, Storage::signed(127))),
    bare().with(logs().stored(HTTPLogLine::SIZE, Storage::signed(129))),
    "http_log_line: HTTPLogLine.size cannot be stored as `i127`: one of its values would have no \
     room there",
  );
  one(
    builder().with(projects().stored(Project::COLOUR, Storage::I64)),
    builder().with(projects().stored(Project::COLOUR, Storage::Text)),
    "project: Project.colour cannot be stored as `i64`: an enum says itself how it is stored",
  );
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Coin {
    #[cribble(key)]
    id: i64,
    side: Torn,
  }
  let coins = || Table::new(Name::<Coin>::new("coin"));
  one(
    bare().with(coins()),
    bare().with(coins().lacks(Coin::SIDE)),
    "coin: Coin.side has no form: its codec says of its values what does not go together",
  );
  one(
    bare().with(coins().stored(Coin::SIDE, Storage::I64)),
    bare().with(coins().lacks(Coin::SIDE)),
    "coin: Coin.side cannot be stored as `i64`: its codec says of its values what does not go \
     together",
  );

  // NoPresence
  let issues = || issue(Table::new(ISSUES)).null_when_empty(Issue::HOME);
  one(
    builder().with(issues()),
    builder().with(issues().null_when_empty(Issue::PHONES)),
    "issue: Issue.phones can be null, and no column shows it: `presence` gives it one that does, \
     and by `null_when_empty` it is null where nothing is in it, if this table has more of it than \
     what is derived",
  );
  let issues = || told(issue(Table::new(ISSUES)));
  let albums = || Table::new(ALBUMS);
  let notes = |notes: Elements<Note>| {
    let album = albums().lacks(Album::MARKS).lacks(Album::TRACKS);
    bare().with(album.elements(Album::NOTES, notes))
  };
  one(
    notes(Elements::new()),
    notes(Elements::new().presence(Album::NOTES.item(), "is_there")),
    "album: Album.notes can be null, and no column shows it: `presence` gives it one that does, \
     and by `null_when_empty` it is null where nothing is in it, if this table has more of it than \
     what is derived",
  );
  // the hours of a shift are derived from what this table lacks
  let hours = |shifts: Elements<Shift>| {
    let shifts = shifts.lacks(Shift::START).lacks(Shift::END);
    bare().with(logs().elements(HTTPLogLine::SHIFTS, shifts))
  };
  for silent in [
    Elements::new(),
    Elements::new().null_when_empty(HTTPLogLine::SHIFTS.item()),
  ] {
    one(
      hours(silent),
      hours(Elements::new().presence(HTTPLogLine::SHIFTS.item(), "is_there")),
      "http_log_line: HTTPLogLine.shifts can be null, and no column shows it: `presence` gives it \
       one that does, and by `null_when_empty` it is null where nothing is in it, if this table has \
       more of it than what is derived",
    )
  }

  // Idle
  one(
    bare().with(plans().presence(Plan::AMOUNT, "has_amount")),
    bare().with(plans().column(Plan::AMOUNT, "has_amount")),
    "plan: Plan.amount: `presence` says nothing here: it is never null, or a column shows it \
     already",
  );
  one(
    bare().with(logs().null_when_empty(HTTPLogLine::SHIFT)),
    bare().with(logs()),
    "http_log_line: HTTPLogLine.shift: `null_when_empty` says nothing here: it is never null, or \
     a column shows it already",
  );
  let shifts = |shifts: Elements<Shift>| bare().with(logs().elements(HTTPLogLine::SHIFTS, shifts));
  one(
    shifts(Elements::new().presence(HTTPLogLine::SHIFTS.item(), "is_there")),
    shifts(Elements::new()),
    "http_log_line: HTTPLogLine.shifts: `presence` says nothing here: it is never null, or a \
     column shows it already",
  );
  let checked = || plans().values_checked(Plan::AMOUNT);
  one(
    bare().with(checked()),
    bare().with(checked().stored(Plan::AMOUNT, Storage::decimal(12, 2))),
    "plan: Plan.amount: `values_checked` says nothing here: no check can say more of its values \
     than the one of its form",
  );
  one(
    builder().with(issues().elements(Issue::WATCHES, Elements::new().position("place"))),
    builder().with(issues().elements(Issue::TAGS, Elements::new().position("place"))),
    "issue: Issue.watches: `position` says nothing here: a set has no order",
  );

  // NullInSet, Nested, KeyLacked
  let marks = || albums().lacks(Album::NOTES).lacks(Album::TRACKS);
  one(
    bare().with(marks()),
    bare().with(marks().lacks(Album::MARKS)),
    "album: Album.marks.colour can be null, and is a part of the key of a set's table: a list can \
     have nulls",
  );
  let tracks = |tracks: Elements<Track>| {
    let album = albums().lacks(Album::MARKS).lacks(Album::NOTES);
    bare().with(album.elements(Album::TRACKS, tracks))
  };
  one(
    tracks(Elements::new()),
    tracks(Elements::new().lacks(Track::SINGERS)),
    "album: Album.tracks.singers is a collection in the element of another, and has no table: \
     `Elements::lacks` leaves it out",
  );
  one(
    bare().with(plans().lacks(Plan::ID)),
    bare().with(plans().lacks(Plan::PROJECT_ID)),
    "plan: Plan.id: no table lacks its key, nor that of a collection its element",
  );
  let tags = |tags| builder().with(issues().elements(Issue::TAGS, tags));
  one(
    tags(Elements::new().lacks(Issue::TAGS.item())),
    builder().with(issues().lacks(Issue::TAGS)),
    "issue: Issue.tags: no table lacks its key, nor that of a collection its element",
  );

  // Lacked
  let poor = || plans().lacks(Plan::AMOUNT);
  one(
    bare().with(poor().column(Plan::AMOUNT, "cents")),
    bare().with(plans().column(Plan::AMOUNT, "cents")),
    "plan: Plan.amount is lacked by this table, and `column` names it",
  );
  one(
    bare().with(poor().index(Index::on(Plan::AMOUNT))),
    bare().with(plans().index(Index::on(Plan::AMOUNT))),
    "plan: Plan.amount is lacked by this table, and `index` names it",
  );
  one(
    builder().with(
      issues()
        .lacks(Issue::TAGS)
        .elements(Issue::TAGS, Elements::new()),
    ),
    builder().with(issues().elements(Issue::TAGS, Elements::new())),
    "issue: Issue.tags is lacked by this table, and `elements` names it",
  );
  let there = || builder().with(projects());
  one(
    there().with(Table::new(PLANS).lacks(Plan::PROJECT_ID)),
    there().with(plans().lacks(Plan::PROJECT_ID)),
    "plan: Plan.project_id is lacked by this table, and Plan.project compares it: `lacks` takes \
     the relation out as well, and `reads` names another table for it",
  );

  let homeless = || Elements::new().lacks(Stay::HOME);
  let guests = |stays| Table::new(GUESTS).elements(Guest::STAYS, stays);
  let owner = || Guest::STAYS.each(Stay::HOME.to(Home::OWNER));
  one(
    there().with(guests(homeless()).enforced(owner())),
    there().with(guests(Elements::new()).enforced(owner())),
    "guest: Guest.stays.home.owner is lacked by this table, and `enforced` names it",
  );

  // NoTable, WhichTable, Unknown
  one(
    bare().with(Table::new(PLANS)),
    bare().with(plans()),
    "plan: Plan.project leads to Project, which no table of the set holds: add one, or say `lacks`",
  );
  let several = |plans: Table<Plan>| there().with(project(Table::view(OLD_PROJECTS))).with(plans);
  one(
    several(Table::new(PLANS)),
    several(Table::new(PLANS).reads(Plan::PROJECT, OLD_PROJECTS)),
    "plan: Plan.project leads to Project, which several tables of the set hold: `reads` says \
     which one",
  );
  one(
    there().with(Table::new(PLANS).reads(Plan::PROJECT, OLD_PROJECTS)),
    there().with(Table::new(PLANS).reads(Plan::PROJECT, PROJECTS)),
    "plan: Plan.project: `reads` names old_project, which is not in the set",
  );
  one(
    bare().with(plans().like(OLD_PLANS)),
    bare()
      .with(plans().like(OLD_PLANS))
      .with(plan(Table::view(OLD_PLANS))),
    "plan: `like` names old_plan, which is no other table of this entity in the set, or is itself \
     like another",
  );

  // Unsaid
  let named = || bare().with(plans().column(Plan::AMOUNT, "cents"));
  one(
    named().with(plan(Table::view(OLD_PLANS))),
    named().with(plan(Table::view(OLD_PLANS)).like(PLANS)),
    "old_plan: Plan.amount: plan holds the same entity, and says `column` of it: say it here too, \
     the same or another, or `like` that one",
  );
  let own = |ties| builder().with(boards().elements(Board::TIES, ties));
  let view = || board(Table::view(OLD_BOARDS));
  let cents = || Elements::new().stored(Tie::NO, Storage::TextNumber);
  let unsaid = "old_board: Board.ties.no: board holds the same entity, and says `stored` of it: \
                say it here too, the same or another, or `like` that one";
  let both = || view().elements(Board::TIES, cents());
  one(own(cents()).with(view()), own(cents()).with(both()), unsaid);
  let first = |view| builder().with(view);
  let then = || boards().elements(Board::TIES, cents());
  one(
    first(view()).with(then()),
    first(both()).with(then()),
    unsaid,
  );
  one(
    own(Elements::new().table("ties").parent(["board"])).with(view()),
    own(Elements::new().table("ties").parent(["board"])).with(view().like(BOARDS)),
    "old_board: Board.ties: board holds the same entity, and says `table` of it: say it here too, \
     the same or another, or `like` that one\n\
     old_board: Board.ties: board holds the same entity, and says `parent` of it: say it here \
     too, the same or another, or `like` that one",
  );

  // Shared
  one(
    builder().with(boards()).with(board(Table::new(OLD_BOARDS))),
    builder()
      .with(boards())
      .with(board(Table::new(OLD_BOARDS)).like(BOARDS)),
    "board: Board.ties: old_board holds the same entity, and one table would have the elements of \
     both: `Elements::table` gives each its own, or the same to both if they share it\n\
     old_board: Board.ties: board holds the same entity, and one table would have the elements of \
     both: `Elements::table` gives each its own, or the same to both if they share it",
  );

  // Unlike
  let bytes = Storage::unsigned(64);
  let switched = || Table::new(PLANS).stored(Plan::PROJECT_ID, bytes);
  one(
    there().with(switched()),
    builder()
      .with(projects().stored(Project::ID, bytes))
      .with(switched()),
    "plan: Plan.project compares Plan.project_id, stored as `u64`, with Project.id, stored as \
     `i64`: no two cells would be equal",
  );
  let wide = Table::new(PLANS).stored(Plan::PROJECT_ID, Storage::unsigned(72));
  let switched = |form| builder().with(projects().stored(Project::ID, form));
  one(
    switched(bytes).with(wide),
    switched(bytes).with(Table::new(PLANS).stored(Plan::PROJECT_ID, bytes)),
    "plan: Plan.project compares Plan.project_id, stored as `u72`, with Project.id, stored as \
     `u64`: no two cells would be equal",
  );

  // SameTable, SameColumn, SameCheck, Name
  let meter = |name| {
    let meter = Table::new(Name::<Meter>::new(name));
    bare()
      .with(plans())
      .with(meter.stored(Meter::VALUE, Storage::I64))
  };
  one(
    meter("PLAN"),
    meter("plans"),
    "PLAN and plan: the two tables have one name, and one of them needs another",
  );
  one(
    bare().with(plans().column(Plan::AMOUNT, "ID")),
    bare().with(plans().column(Plan::AMOUNT, "id2")),
    "plan: Plan.amount and Plan.id: the two columns have one name, and one of them needs another",
  );
  one(
    tags(Elements::new().parent(["issue", "issue"])),
    tags(Elements::new().parent(["project", "issue"])),
    "issue: Issue.tags and Issue.project_id: the two columns have one name, and one of them needs \
     another",
  );
  // two names with one hash
  let long = || {
    logs()
      .column(HTTPLogLine::OK, "the_length_of_the_name_of_column_157538")
      .column(HTTPLogLine::SIZE, "the_length_of_the_name_of_column_296006")
  };
  one(
    bare().with(long()),
    bare().with(long().unchecked(HTTPLogLine::OK)),
    "http_log_line: HTTPLogLine.size and HTTPLogLine.ok: the checks of the two columns would have \
     one name, and another name of a column gives another",
  );
  one(
    bare().with(plans().column(Plan::AMOUNT, "a\u{85}b")),
    bare().with(plans().column(Plan::AMOUNT, "a b")),
    "plan: Plan.amount: \"a\\u{85}b\" is no name, since it is empty or has a control character",
  );
  one(
    bare().with(plan(Table::new(Name::qualified("", "plan")))),
    bare().with(plan(Table::new(Name::qualified("p", "plan")))),
    ".plan: \"\" is no name, since it is empty or has a control character",
  );

  // Disagree, Parent
  let no = |name| Elements::new().column(Tie::NO, name);
  one(
    own(no("n")).with(view().elements(Board::TIES, no("m"))),
    own(no("n")).with(view().elements(Board::TIES, no("n"))),
    "old_board: Board.ties.no and board: Board.ties.no lie in one table, and the two do not say \
     the same of a column",
  );
  let both = |second| {
    let ties = Elements::new().unchecked(Tie::AT);
    own(ties).with(board(second).like(BOARDS))
  };
  one(
    both(Table::new(OLD_BOARDS)),
    both(Table::view(OLD_BOARDS)),
    "old_board: Board.ties.at and board: Board.ties.at lie in one table, and the two do not say \
     the same of a column",
  );
  one(
    tags(Elements::new().parent(["issue"])),
    tags(Elements::new().parent(["project", "issue"])),
    "issue: Issue.tags: `parent` gives 1 names, and the key has 2 columns",
  );

  // OfView, Twice, Endless
  one(
    bare().with(plan(Table::view(PLANS)).unchecked(Plan::AMOUNT)),
    bare().with(plans().unchecked(Plan::AMOUNT)),
    "plan: Plan.amount: `unchecked` is about a table, and this lies in a view: say it of the table \
     beneath",
  );
  one(
    builder().with(view().elements(Board::TIES, Elements::new().unindexed())),
    builder().with(boards().elements(Board::TIES, Elements::new().unindexed())),
    "old_board: Board.ties: `unindexed` is about a table, and this lies in a view: say it of the \
     table beneath",
  );
  one(
    named().with(plan(Table::view(OLD_PLANS)).like(OLD_PLANS).like(PLANS)),
    named().with(plan(Table::view(OLD_PLANS)).like(PLANS).like(PLANS)),
    "old_plan: `like` is said twice, and not alike",
  );
  one(
    bare().with(plans().column(Plan::AMOUNT, "a").column(Plan::AMOUNT, "b")),
    bare().with(plans().column(Plan::AMOUNT, "a").column(Plan::AMOUNT, "a")),
    "plan: Plan.amount: `column` is said twice, and not alike",
  );
  let twice = issues().elements(Issue::TAGS, Elements::new());
  one(
    builder().with(twice.elements(Issue::TAGS, Elements::new())),
    tags(Elements::new()),
    "issue: Issue.tags: `elements` is said twice",
  );
  one(
    bare().with(Table::new(NESTS)),
    bare().with(Table::new(NESTS).lacks(Nest::INNER.then(Egg::INNER))),
    "nest: Nest.inner.inner.inner.inner.inner.inner.inner.inner is in itself, or has more than \
     32,767 columns, the most that any build of SQLite takes: `lacks` ends it",
  );

  // Unenforceable
  let both = |projects, plans| builder().with::<Project>(projects).with::<Plan>(plans);
  let refused = |project: &str, relation: &str| {
    format!(
      "{project}: {relation}: a FOREIGN KEY is a reference that this table or one of its \
       collections holds, to the key or a `unique` of a table in the same part of the database, \
       with each column once, and neither end is a view: if another table holds it, say it there"
    )
  };
  let from = || Table::new(PROJECTS).lacks(Project::ISSUES);
  one(
    both(from().enforced(Project::PLAN), Table::new(PLANS)),
    both(from(), Table::new(PLANS).enforced(Plan::PROJECT)),
    &refused("project", "Project.plan"),
  );
  let enforced = || Table::new(PLANS).enforced(Plan::PROJECT);
  one(
    both(project(Table::view(PROJECTS)), enforced()),
    both(projects(), enforced()),
    &refused("plan", "Plan.project"),
  );
  one(
    both(
      project(Table::new(Name::qualified("old", "project"))),
      enforced(),
    ),
    both(
      project(Table::new(Name::qualified("MAIN", "project"))),
      enforced(),
    ),
    &refused("plan", "Plan.project"),
  );
  let tied = |issues: Table<Issue>, boards| builder().with(told(issues)).with::<Board>(boards);
  let named_by = || {
    let table = Table::new(ISSUES).lacks(Issue::PROJECT).lacks(Issue::PLAN);
    let table = table.lacks(Issue::PARENT).lacks(Issue::PARTS);
    (table.lacks(Issue::WATCHED)).lacks(Issue::HOME.to(Home::OWNER))
  };
  let ties = Board::TIES.each(Tie::ISSUE);
  one(
    tied(named_by().enforced(Issue::TIED), Table::new(BOARDS)),
    tied(named_by(), Table::new(BOARDS).enforced(ties)),
    &refused("issue", "Issue.tied"),
  );
  let joined = |issues: Table<Issue>, plans| builder().with(told(issues)).with::<Plan>(plans);
  let to_plan = || planned(Table::new(ISSUES));
  one(
    joined(to_plan().enforced(Issue::PLAN), plan(Table::view(PLANS))),
    joined(to_plan().enforced(Issue::PLAN), plans()),
    &refused("issue", "Issue.plan"),
  );

  // OfView, of a relation whose other end would have the index
  let refused = |relation: &str| {
    format!(
      "{relation}: `unindexed` is about a table, and this lies in a view: say it of the table \
       beneath"
    )
  };
  one(
    joined(to_plan().unindexed(Issue::PLAN), plan(Table::view(PLANS))),
    joined(to_plan().unindexed(Issue::PLAN), plans()),
    &refused("issue: Issue.plan"),
  );
  // to find one row by its key takes none
  one(
    both(from().unindexed(Project::PLAN), Table::view(PLANS)),
    both(
      project(Table::view(PROJECTS)),
      Table::new(PLANS).unindexed(Plan::PROJECT),
    ),
    &refused("project: Project.plan"),
  );

  // LongIndex, Unsortable
  let index = |pins| (1..pins).fold(Index::on(Plan::ID), |index, _| index.and(Plan::ID));
  let long = "plan: an index pins at most eight members, and sorts by at most eight keys, or 256 with those that the entity's key adds";
  one(
    bare().with(plans().index(index(9))),
    bare().with(plans().index(index(8))),
    long,
  );
  let index = |keys| Index::on(Plan::ID).by((0..keys).map(|_| Plan::ID.asc()));
  one(
    bare().with(plans().index(index(9))),
    bare().with(plans().index(index(8))),
    long,
  );
  let refused = |member| {
    format!(
      "{member}: an index cannot go by this key, which no query may have either, such as one with a \
       client's null: `asc` or `desc`, and `nulls_first` or `nulls_last`, say all that it needs"
    )
  };
  let sent = |way| Plan::ID.desc().sorted(way, Presence::Absent);
  let index = |way| Index::on(Plan::PROJECT_ID).by([sent(way)]);
  one(
    bare().with(plans().index(index(Presence::Null))),
    bare().with(plans().index(index(Presence::Absent))),
    &refused("plan: Plan.id"),
  );
  let nets = |key| {
    let knots = knots().index(Index::on(Knot::N).by([key]));
    bare().with(Table::new(NETS).elements(KNOTS, knots))
  };
  let last = Presence::Value(Nulls::Last);
  one(
    nets(Knot::A.asc().sorted(Presence::Absent, last)),
    nets(Knot::A.asc().nulls_last()),
    &refused("net: Net.core.knots.a"),
  );
}

/// Whoever mends a set sees all that is wrong with it, table by table, each with the way out.
#[test]
fn all_at_once() {
  let issues = Table::new(ISSUES)
    .stored(Issue::BUDGET, Storage::I64)
    .column(Issue::TITLE, "no")
    .lacks(Issue::SEEN)
    .index(Index::on(Issue::SEEN))
    .elements(Issue::WATCHES, Elements::new().parent(["issue"]))
    .elements(Issue::TAGS, Elements::new().table("ISSUE_watches"));
  let set = bare()
    .with_u64s(Storage::Bool)
    .with(Table::new(PLANS).lacks(Plan::ID))
    .with(issues)
    .with(Table::view(OPEN).like(ISSUES).lacks(Issue::HOME))
    .with(Table::new(PROJECTS).stored(Project::ID, Storage::unsigned(64)));
  let expected = "\
`with_u64s`: no `u64` is stored as `bool`
plan: Plan.id: no table lacks its key, nor that of a collection its element
plan: Plan.project compares Plan.project_id, stored as `i64`, with Project.id, stored as `u64`: no two cells would be equal
issue: Issue.budget cannot be stored as `i64`: that form is for other values
issue: Issue.phones can be null, and no column shows it: `presence` gives it one that does, and by `null_when_empty` it is null where nothing is in it, if this table has more of it than what is derived
issue: Issue.home can be null, and no column shows it: `presence` gives it one that does, and by `null_when_empty` it is null where nothing is in it, if this table has more of it than what is derived
issue: Issue.watches: `parent` gives 1 names, and the key has 2 columns
issue: Issue.home.owner compares Issue.home.owner_id, stored as `i64`, with Project.id, stored as `u64`: no two cells would be equal
issue: Issue.project compares Issue.project_id, stored as `i64`, with Project.id, stored as `u64`: no two cells would be equal
issue: Issue.watched compares Issue.watches, stored as `i64`, with Project.id, stored as `u64`: no two cells would be equal
issue: Issue.parent leads to Issue, which several tables of the set hold: `reads` says which one
issue: Issue.parts leads to Issue, which several tables of the set hold: `reads` says which one
issue: Issue.tied leads to Board, which no table of the set holds: add one, or say `lacks`
issue: Issue.seen is lacked by this table, and `index` names it
issue: Issue.watches and issue: Issue.tags: the two tables have one name, and one of them needs another
issue: Issue.title and Issue.no: the two columns have one name, and one of them needs another
open_issue: Issue.parent leads to Issue, which several tables of the set hold: `reads` says which one
open_issue: Issue.parts leads to Issue, which several tables of the set hold: `reads` says which one
project: Project.opened is an instant, and its unit is said nowhere: `with_instants(Storage::UnixMs)` says it for all of them, and `stored` for this one
project: Project.issues leads to Issue, which several tables of the set hold: `reads` says which one
project: Project.plan compares Plan.project_id, stored as `i64`, with Project.id, stored as `u64`: no two cells would be equal";
  assert_eq!(set.build().unwrap_err().to_string(), expected);
}

/// An entity whose names are all given by hand, so that each can meet each.
macro_rules! named {
  ($($Entity:ident)*) => {$(
    #[derive(cribble::Entity)]
    #[cribble(unguarded)]
    struct $Entity {
      #[cribble(key)]
      id: i64,
      title: String,
      tags: Vec<String>,
    }

    impl $Entity {
      /// Its table is named by the first two, its columns by the next two, and the table of its tags
      /// and the columns there by the others.
      fn table(part: Option<&'static str>, names: [&'static str; 7]) -> Table<Self> {
        let [name, id, title, tags, parent, position, value] = names;
        let name = match part {
          Some(part) => Name::qualified(part, name),
          None => Name::new(name),
        };
        let tags = Elements::new()
          .table(tags)
          .parent([parent])
          .position(position)
          .column(Self::TAGS.item(), value);
        Table::new(name)
          .column(Self::ID, id)
          .column(Self::TITLE, title)
          .elements(Self::TAGS, tags)
      }
    }
  )*};
}

named!(Shelf Drawer);

/// Whether the names of two mappings can stand beside one another, by looking at each two of them.
fn no_two_are_alike(all: &[(Option<&str>, [&str; 7])]) -> bool {
  let is_one = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
  let differ = |names: &[&str]| {
    let mut pairs = (0..names.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
    pairs.all(|(i, j)| !is_one(names[i], names[j]))
  };
  let are_whole = all.iter().all(|(_, n)| differ(&n[1..3]) && differ(&n[4..]));
  // each table with its columns, and whether a column has numbers
  let numbers = [true, false, true, true, false];
  let tables = all.iter().flat_map(|(part, n)| {
    let part = part.unwrap_or("main");
    let own = [(n[1], numbers[0]), (n[2], numbers[1])].to_vec();
    let tags = (4..7).map(|i| (n[i], numbers[i - 2])).collect();
    [(part, n[0], true, own), (part, n[3], false, tags)]
  });
  let tables: Vec<_> = tables.collect();
  let mut pairs = (0..tables.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
  are_whole
    && pairs.all(|(i, j)| {
      let ((a, b, own, columns), (c, d, other, others)) = (&tables[i], &tables[j]);
      let mut each = columns
        .iter()
        .flat_map(|one| others.iter().map(move |other| (one, other)));
      // elements may lie in the own table of an entity, if both say the same of it
      let agree = own != other && each.all(|(a, b)| !is_one(a.0, b.0) || a.1 == b.1);
      !(is_one(a, c) && is_one(b, d)) || agree
    })
}

#[test]
fn no_clash() {
  let words = [
    "a", "A", "b", "é", "É", "id", "tags", "Tags", "value", "a b", "place", "title",
  ];
  let (mut seed, mut built, all) = (7u64, 0, if cfg!(miri) { 200 } else { 100_000 });
  for _ in 0..all {
    let mut any = |of: u64| {
      seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
      (seed >> 33) % of
    };
    let mut names = || {
      let part = [None, None, Some("main"), Some("old")][any(4) as usize];
      (
        part,
        [(); 7].map(|()| words[any(words.len() as u64) as usize]),
      )
    };
    let two = [names(), names()];
    let set = bare().with(Shelf::table(two[0].0, two[0].1));
    let set = set.with(Drawer::table(two[1].0, two[1].1)).build();
    assert_eq!(set.is_ok(), no_two_are_alike(&two), "{two:?}: {set:?}");
    built += usize::from(set.is_ok())
  }
  assert!(built > all / 20 && built < all / 2, "{built} of {all}");
}

/// The column's own word, else that of the mapping that it is like, else the set's, else `i64`.
#[test]
fn the_nearer_word() {
  let bytes = Storage::unsigned(64);
  let forms = [
    None,
    Some(Storage::I64),
    Some(bytes),
    Some(Storage::TextNumber),
  ];
  let ways = forms
    .into_iter()
    .flat_map(|a| forms.into_iter().map(move |b| (a, b)));
  for ((own, seen), (wide, is_like)) in ways.flat_map(|both| {
    let sets = [None, Some(bytes)].into_iter();
    sets.flat_map(move |wide| [(both, (wide, false)), (both, (wide, true))])
  }) {
    let say = |table: Table<Project>, form: Option<Storage>| match form {
      Some(form) => table.stored(Project::ID, form),
      None => table,
    };
    let table = say(project(Table::new(PROJECTS)), own);
    let view = say(project(Table::view(OLD_PROJECTS)), seen);
    let view = if is_like { view.like(PROJECTS) } else { view };
    let set = match wide {
      Some(form) => builder().with_u64s(form),
      None => builder(),
    };
    let set = set.with(table).with(view).build();
    if !is_like && own.is_some() != seen.is_some() {
      let faults = set.unwrap_err();
      assert!(faults.len() == 1 && faults.iter().all(|fault| fault.is_unsaid()));
      continue;
    }
    let set = set.unwrap();
    let usual = wide.unwrap_or(Storage::I64);
    assert_eq!(form(&set, 0, Project::ID), own.unwrap_or(usual));
    let other = own.filter(|_| is_like);
    assert_eq!(form(&set, 1, Project::ID), seen.or(other).unwrap_or(usual));
  }

  // the word for the set reaches the elements of a list, and so all that is compared
  let set = all(Global).with_u64s(bytes);
  let text = lines(set);
  assert_eq!(text.matches(" u64").count(), 10, "{text}");
  // one that is switched alone is told at each relation that compares it
  let alone = builder()
    .with(Table::new(PROJECTS).stored(Project::ID, bytes))
    .with(told(Table::new(ISSUES)))
    .with(Table::new(COMMENTS))
    .with(Table::new(PLANS))
    .with(Table::new(BOARDS));
  let faults = alone.build().unwrap_err();
  assert!(faults.iter().all(|fault| fault.is_unlike()), "{faults}");
  assert_eq!(faults.len(), 6, "{faults}");
}

/// A view is like its table where it says so, but for what it says itself. It asks for no check.
#[test]
fn a_view() {
  let issues = issue(told(Table::new(ISSUES)))
    .stored(Issue::BUDGET, Storage::coefficient(2))
    .column(Issue::TITLE, "name")
    .values_checked(Issue::STATE)
    .lacks(Issue::HASH)
    .elements(
      Issue::TAGS,
      Elements::new()
        .table("tag")
        .column(Issue::TAGS.item(), "tag"),
    );
  let view = issue(Table::view(OPEN))
    .like(ISSUES)
    .column(Issue::SEEN, "seen_at")
    .presence(Issue::HOME, "has_home")
    .lacks(Issue::WATCHES);
  let expected = "\
table issue
  no i64
  project_id i64
  parent_no i64 null
  name text null
  state i64 values
  budget coefficient(2) null checked
  seen unix-ms null checked
  has_phones bool checked
  home_city text null
  home_owner_id i64 null
  home_spot_x f64 null
  home_spot_y f64 null
  Issue.tags: tag
    issue_project_id i64
    issue_no i64
    position i64
    tag text
  Issue.watches: issue_watches
    issue_project_id i64
    issue_no i64
    value i64
  Issue.phones: issue_phones
    issue_project_id i64
    issue_no i64
    position i64
    kind text null
    number text
view open_issue
  no i64
  project_id i64
  parent_no i64 null
  name text null
  state i64
  budget coefficient(2) null
  seen_at unix-ms null
  has_phones bool
  has_home bool
  home_city text null
  home_owner_id i64 null
  home_spot_x f64 null
  home_spot_y f64 null
  Issue.tags: tag
    issue_project_id i64
    issue_no i64
    position i64
    tag text
  Issue.phones: issue_phones
    issue_project_id i64
    issue_no i64
    position i64
    kind text null
    number text
";
  assert_eq!(lines(builder().with(issues).with(view)), expected);

  // its relations are read where it says, and it may lead to a view itself
  let ends = builder()
    .with(project(Table::new(PROJECTS)))
    .with(project(Table::view(OLD_PROJECTS)))
    .with(Table::new(PLANS).reads(Plan::PROJECT, PROJECTS))
    .with(Table::view(OLD_PLANS).reads(Plan::PROJECT, OLD_PROJECTS));
  let text = lines(ends);
  let ends: Vec<_> = text.lines().filter(|line| line.contains("->")).collect();
  assert_eq!(
    ends,
    ["  Plan.project -> project", "  Plan.project -> old_project"]
  );
}

/// What a table lacks its view has as soon as it names that, in whatever word.
#[test]
fn a_view_with_more() {
  let has = |table: Table<Plan>, view: Table<Plan>, what: &str| {
    let set = bare().with(project(
      Table::new(PROJECTS).stored(Project::OPENED, Storage::UnixMs),
    ));
    let text = lines(set.with(table).with(view.like(PLANS)));
    let (_, view) = text.split_once("view old_plan\n").expect(&text);
    view.lines().any(|line| line.trim_start().starts_with(what))
  };
  let view = || Table::view(OLD_PLANS);
  let poor = || plan(Table::new(PLANS)).lacks(Plan::AMOUNT);
  assert!(!has(poor(), view(), "amount"));
  let by_amount = Index::on(Plan::ID).by([Plan::AMOUNT.asc()]);
  for view in [
    view().column(Plan::AMOUNT, "amount"),
    view().stored(Plan::AMOUNT, Storage::coefficient(2)),
    view().index(Index::on(Plan::AMOUNT)),
    view().index(by_amount),
  ] {
    assert!(has(poor(), view, "amount"))
  }
  // a relation has words of its own
  let poor = || plan(Table::new(PLANS));
  assert!(!has(poor(), view(), "Plan.project"));
  assert!(!has(
    poor(),
    view().column(Plan::PROJECT_ID, "of"),
    "Plan.project"
  ));
  let reads = view().reads(Plan::PROJECT, PROJECTS);
  assert!(has(poor(), reads, "Plan.project -> project"));

  // a collection, and a member of its elements
  let has = |table: Table<Issue>, view: Table<Issue>, what: &str| {
    let text = lines(builder().with(issue(told(table))).with(view.like(ISSUES)));
    let (_, view) = text.split_once("view open_issue\n").expect(&text);
    view.lines().any(|line| line.trim_start().starts_with(what))
  };
  let (table, view) = (|| Table::new(ISSUES), || Table::view(OPEN));
  let poor = || table().lacks(Issue::TAGS);
  assert!(!has(poor(), view(), "Issue.tags"));
  assert!(has(
    poor(),
    view().elements(Issue::TAGS, Elements::new()),
    "Issue.tags"
  ));
  let phones = |phones| table().elements(Issue::PHONES, phones);
  let poor = || phones(Elements::new().lacks(Phone::KIND));
  assert!(!has(poor(), view(), "kind"));
  for phones in [
    Elements::new().column(Phone::KIND, "kind"),
    Elements::new().index(Index::on(Phone::KIND)),
  ] {
    assert!(has(poor(), view().elements(Issue::PHONES, phones), "kind"))
  }
}

/// What is wrong with a table is told there, and not again at a view that is like it.
#[test]
fn a_fault_is_told_once() {
  fn once<E: Entity>(name: Name<E>, wrong: impl Fn(Table<E>) -> Table<E>) {
    let set = || {
      let projects = project(Table::new(PROJECTS));
      builder().with(projects).with(wrong(Table::new(name)))
    };
    let alone = lines(set());
    assert!(!alone.starts_with("table"), "{alone}");
    assert_eq!(
      lines(set().with(Table::view(Name::new("a_view")).like(name))),
      alone
    )
  }

  // a member that has no form, no way to tell its null, no table or no end
  once(PLANS, |table| {
    plan(table).stored(Plan::AMOUNT, Storage::I64)
  });
  once(METERS, |table| table);
  once(ISSUES, issue);
  once(ALBUMS, |table| table);
  once(NESTS, |table| table);
  // a word that says nothing, is said twice, or names what is not there
  once(PLANS, |table| plan(table).presence(Plan::AMOUNT, "there"));
  once(PLANS, |table| {
    plan(table)
      .column(Plan::AMOUNT, "a")
      .column(Plan::AMOUNT, "b")
  });
  once(PLANS, |table| plan(table).column(Plan::AMOUNT, ""));
  once(PLANS, |table| plan(table).column(Plan::AMOUNT, "id"));
  once(PLANS, |table| plan(table).lacks(Plan::ID));
  once(PLANS, |table| {
    plan(table).lacks(Plan::AMOUNT).column(Plan::AMOUNT, "a")
  });
  let tags = |tags: fn(Elements<_>) -> Elements<_>| {
    move |table| issue(told(table)).elements(Issue::TAGS, tags(Elements::new()))
  };
  once(ISSUES, tags(|tags| tags.parent(["issue"])));
  once(ISSUES, tags(|tags| tags.table("issue_watches")));
  once(
    ISSUES,
    tags(|tags| tags.table("project").column(Issue::TAGS.item(), "id")),
  );
  // what a relation compares, or where it leads
  once(COMMENTS, |table| table);
  once(PLANS, |table| table.lacks(Plan::PROJECT_ID));
  once(PLANS, |table| {
    table.stored(Plan::PROJECT_ID, Storage::unsigned(64))
  });

  // a word of its own is wrong by itself, though it says the same
  let wrong = |table| plan(table).stored(Plan::AMOUNT, Storage::I64);
  let view = wrong(Table::view(OLD_PLANS)).like(PLANS);
  let faults = bare().with(wrong(Table::new(PLANS))).with(view).build();
  assert_eq!(faults.unwrap_err().len(), 2);
  // and one that finds nothing to go by, where the other table says none
  let (name, phone) = (Name::<Person>::new("person"), Person::PHONE);
  let persons = Table::new(name).lacks(phone.then(Phone::KIND));
  let persons = persons.lacks(phone.then(Phone::NUMBER));
  let view = Table::view(Name::new("no_phone")).like(name);
  let faults = bare()
    .with(persons)
    .with(view.null_when_empty(phone))
    .build();
  assert_eq!(faults.unwrap_err().len(), 2);

  // of one that is like nothing in the set it is told that, and what is wrong with its own words
  let view = Table::view(OPEN).like(ISSUES).column(Issue::TITLE, "");
  let expected = "\
open_issue: `like` names issue, which is no other table of this entity in the set, or is itself like another
open_issue: Issue.title: \"\" is no name, since it is empty or has a control character";
  assert_eq!(lines(builder().with(view)), expected);
}

/// A word is owed by each other mapping of the entity that is not like another, and by nobody if only
/// one says it that is.
#[test]
fn what_is_owed() {
  const SEEN: Name<Plan> = Name::new("seen_plan");
  let cents = |table: Table<Plan>| table.stored(Plan::AMOUNT, Storage::coefficient(2));
  let told = |plans, old, seen: fn(Table<Plan>) -> Table<Plan>| {
    let set = bare().with(plan(plans)).with(plan(old));
    match set.with(plan(seen(Table::view(SEEN)))).build() {
      Ok(_) => String::new(),
      Err(faults) => faults.to_string(),
    }
  };
  let plans = || Table::new(PLANS);
  let old = || Table::new(OLD_PLANS);
  let owes = |word| {
    format!(
      "old_plan: Plan.amount: plan holds the same entity, and says `{word}` of it: say it here \
       too, the same or another, or `like` that one"
    )
  };
  // the view has it from the one that owes it
  let like_old = |table: Table<Plan>| table.like(OLD_PLANS);
  assert_eq!(told(cents(plans()), old(), like_old), owes("stored"));
  // it says something of itself alone
  let guess = |table: Table<Plan>| table.like(PLANS).column(Plan::AMOUNT, "guess");
  assert_eq!(told(plans(), old(), guess), "");
  // the default, said aloud, is a word as well, and a name and a form are two
  let aloud = plans().stored(Plan::AMOUNT, Storage::decimal(9, 2));
  assert_eq!(told(aloud, old(), like_old), owes("stored"));
  let named = || old().column(Plan::AMOUNT, "cents");
  let both = cents(plans()).column(Plan::AMOUNT, "cents");
  assert_eq!(told(both, named(), like_old), owes("stored"));
}

/// A composite that shows by its number whether it is there.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Person {
  #[cribble(key)]
  id: i64,
  phone: Option<Phone>,
}

/// A null is told by the members that a mapping has, not by those of the type.
#[test]
fn what_tells_a_null() {
  const PERSONS: Name<Person> = Name::new("person");
  let number = Person::PHONE.then(Phone::NUMBER);
  let persons = || Table::new(PERSONS);
  let has = |table: Table<Person>| table.presence(Person::PHONE, "has_phone");
  let whole = "table person\n  id i64\n  phone_kind text null\n  phone_number text null\n";
  assert_eq!(lines(bare().with(persons())), whole);
  let faults = |table| bare().with(table).build().unwrap_err();
  let idle = faults(has(persons()));
  assert!(
    idle.len() == 1 && idle.iter().all(|fault| fault.is_idle()),
    "{idle}"
  );
  let silent = faults(persons().lacks(number));
  assert!(
    silent.len() == 1 && silent.iter().all(|fault| fault.is_no_presence()),
    "{silent}"
  );

  // the view has the number, and needs no word that its table needs
  let view = Table::view(Name::new("with_number")).like(PERSONS);
  let set = bare().with(has(persons().lacks(number)));
  let expected = "\
table person
  id i64
  has_phone bool checked
  phone_kind text null
view with_number
  id i64
  phone_kind text null
  no text null
";
  assert_eq!(lines(set.with(view.column(number, "no"))), expected);
}

/// What is said of a relation stands with the table's own words, and what its elements lack does not.
#[test]
fn a_relation_in_an_element() {
  type Say = fn(Table<Guest>) -> Table<Guest>;
  fn owner() -> cribble::Link<Guest, Project, cribble::Many> {
    Guest::STAYS.each(Stay::HOME.to(Home::OWNER))
  }
  let words: [(&str, Say); 4] = [
    ("reads", |table| table.reads(owner(), PROJECTS)),
    ("enforced", |table| table.enforced(owner())),
    ("unindexed", |table| table.unindexed(owner())),
    ("lacks", |table| table.lacks(owner())),
  ];
  let projects = || builder().with(project(Table::new(PROJECTS)));
  let homeless = || Elements::new().lacks(Stay::HOME);
  let guests = || Table::new(GUESTS).elements(Guest::STAYS, homeless());
  for (word, say) in words {
    // it is told that alone, though no table has what the relation leads to
    let told = "guest: Guest.stays.home.owner is lacked by this table, and";
    assert_eq!(
      lines(builder().with(say(guests()))),
      format!("{told} `{word}` names it")
    )
  }

  // one that is like it lacks the same, until it names the relation
  let view = || Table::view(Name::new("seen_guest")).like(GUESTS);
  let alone = lines(projects().with(guests()).with(view()));
  let without = "\
view seen_guest
  id i64
  Guest.stays: guest_stays
    guest_id i64
    position i64
    night i64
";
  assert!(alone.ends_with(without), "{alone}");
  let whole = "\
view seen_guest
  id i64
  Guest.stays: guest_stays
    guest_id i64
    position i64
    home_city text null
    home_owner_id i64 null
    home_spot_x f64 null
    home_spot_y f64 null
    night i64
  Guest.stays.home.owner -> project
";
  let named = view().reads(owner(), PROJECTS);
  let named = lines(projects().with(guests()).with(named));
  assert!(named.ends_with(whole), "{named}");
  // and with words of its own about the elements beside it
  let seen = Elements::new()
    .table("seen_stays")
    .column(Stay::NIGHT, "no");
  let named = view().elements(Guest::STAYS, seen);
  let named = lines(
    projects()
      .with(guests())
      .with(named.reads(owner(), PROJECTS)),
  );
  let seen = whole
    .replace("guest_stays", "seen_stays")
    .replace("night", "no");
  assert!(named.ends_with(&seen), "{named}");
  // its own elements lack it, whatever it names
  let wrong = view().elements(Guest::STAYS, homeless());
  assert_eq!(
    lines(
      projects()
        .with(guests())
        .with(wrong.reads(owner(), PROJECTS))
    ),
    "seen_guest: Guest.stays.home.owner is lacked by this table, and `reads` names it"
  );
}

/// Two tables and a view of one entity, each of which says nothing of where the elements lie (0),
/// names their table (1), or is like another (2). Exactly those build where at most one table takes
/// the name that is there without a word, no word is owed, and none is like one that is like another.
#[test]
fn two_tables_of_one_entity() {
  const VIEW: Name<Board> = Name::new("open_board");
  let say = |table: Table<Board>, how, name, other| {
    let named = Elements::new().table(name);
    match how {
      0 => board(table),
      1 => board(table).elements(Board::TIES, named),
      _ => board(table).like(other),
    }
  };
  let mut made = String::new();
  for n in 0..27 {
    let (a, b, c) = (n / 9, n / 3 % 3, n % 3);
    let set = builder()
      .with(say(Table::new(BOARDS), a, "a_ties", OLD_BOARDS))
      .with(say(Table::new(OLD_BOARDS), b, "b_ties", BOARDS))
      .with(say(Table::view(VIEW), c, "a_ties", BOARDS));
    write!(made, "{a}{b}{c}").unwrap();
    match set.build() {
      Ok(set) => {
        let set = set.set();
        let ties = |n: usize| set.name(set.lists(set.tables()[n].lists())[0].name());
        write!(made, " {} {} {}", ties(0), ties(1), ties(2)).unwrap();
        assert!(ties(0) != ties(1) || a == 2 || b == 2)
      }
      Err(faults) => {
        for fault in faults.iter() {
          let (what, place) = match fault {
            Fault::Shared(fault) => ("shared", fault.place()),
            Fault::Unsaid(fault) => ("unsaid", fault.place()),
            Fault::Unknown(fault) => ("unknown", fault.place()),
            fault => panic!("{fault}"),
          };
          write!(made, " {what}({})", place.table()).unwrap()
        }
      }
    }
    made.push('\n')
  }
  let expected = "\
000 shared(board) shared(old_board) shared(open_board)
001 unsaid(board) unsaid(old_board)
002 shared(board) shared(old_board)
010 unsaid(board) unsaid(open_board)
011 unsaid(board)
012 unsaid(board)
020 board_ties board_ties board_ties
021 unsaid(board)
022 board_ties board_ties board_ties
100 unsaid(old_board) unsaid(open_board)
101 unsaid(old_board)
102 unsaid(old_board)
110 unsaid(open_board)
111 a_ties b_ties a_ties
112 a_ties b_ties a_ties
120 unsaid(open_board)
121 a_ties a_ties a_ties
122 a_ties a_ties a_ties
200 board_ties board_ties board_ties
201 unsaid(old_board)
202 unknown(open_board)
210 unsaid(open_board)
211 b_ties b_ties a_ties
212 unknown(open_board)
220 unknown(board) unknown(old_board)
221 unknown(board) unknown(old_board)
222 unknown(board) unknown(old_board) unknown(open_board)
";
  assert_eq!(made, expected);

  // both name it, and so both know: then they have to say the same of its columns
  let by_hand = |name| {
    let ties = |no| Elements::new().table("ties").column(Tie::NO, no);
    let old = board(Table::new(OLD_BOARDS)).elements(Board::TIES, ties(name));
    let set = builder().with(board(Table::new(BOARDS)).elements(Board::TIES, ties("no")));
    set.with(old).build()
  };
  assert!(by_hand("no").is_ok());
  let faults = by_hand("n").unwrap_err();
  assert!(
    faults.len() == 1 && faults.iter().all(|fault| fault.is_disagree()),
    "{faults}"
  );
}

/// A table has the elements of its rows in its own part of the database, also where it is like one in
/// another. A view has those of the table that it is like.
#[test]
fn elements_in_another_part() {
  let ties = |words: [fn(Table<Board>) -> Table<Board>; 3]| {
    let part = |part| Name::<Board>::qualified(part, "board");
    let tables = [
      Table::new(BOARDS),
      Table::new(part("old")),
      Table::view(part("temp")),
    ];
    let tables = tables.into_iter().zip(words);
    let set = tables.fold(builder(), |set, (table, say)| set.with(board(say(table))));
    let text = lines(set);
    let ties = text
      .lines()
      .filter_map(|line| line.strip_prefix("  Board.ties: "));
    ties.map(String::from).collect::<Vec<_>>()
  };
  fn silent(table: Table<Board>) -> Table<Board> {
    table
  }

  fn like(table: Table<Board>) -> Table<Board> {
    table.like(BOARDS)
  }

  fn named(table: Table<Board>) -> Table<Board> {
    table.elements(Board::TIES, Elements::new().table("ties"))
  }

  let each = ["board_ties", "old.board_ties", "temp.board_ties"];
  assert_eq!(ties([silent, silent, silent]), each);
  assert_eq!(
    ties([silent, like, like]),
    ["board_ties", "old.board_ties", "board_ties"]
  );
  assert_eq!(ties([named, like, like]), ["ties", "old.ties", "ties"]);
  let both = |table: Table<Board>| named(like(table));
  assert_eq!(
    ties([silent, both, both]),
    ["board_ties", "old.ties", "temp.ties"]
  );
}

/// A row with two collections. Neither leads anywhere else.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Pin {
  #[cribble(key)]
  id: i64,
  tags: Vec<String>,
  visits: Vec<Visit>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
struct Visit {
  by: String,
  at: Option<At>,
}

const PINS: Name<Pin> = Name::new("pin");

/// Nobody names the table of the elements. One that is like another in its part has them with that
/// one. In another part it has its own, and there a second table would have them in the same place.
#[test]
fn two_owners() {
  type Pins = fn() -> Table<Pin>;
  let of = |tables: &[Pins]| {
    let tables = tables.iter().map(|table| table().lacks(Pin::VISITS));
    lines(tables.fold(bare(), |set, table| set.with(table)))
  };
  fn named(part: &'static str, name: &'static str) -> Name<Pin> {
    Name::qualified(part, name)
  }

  let pins: Pins = || Table::new(PINS);
  let beside: Pins = || Table::new(Name::new("pin_2025")).like(PINS);
  let y23: Pins = || Table::new(named("old", "pin_2023")).like(PINS);
  let y24: Pins = || Table::new(named("old", "pin_2024"));
  let shared = |one, other| {
    format!(
      "{one}: Pin.tags: {other} holds the same entity, and one table would have the elements of \
       both: `Elements::table` gives each its own, or the same to both if they share it"
    )
  };
  let both = |a, b| format!("{}\n{}", shared(a, b), shared(b, a));
  let of_two = both("old.pin_2023", "old.pin_2024");
  assert_eq!(of(&[pins, y23, y24]), of_two);
  // the one that it is like has none, and it has some
  let lacks: Pins = || Table::new(PINS).lacks(Pin::TAGS);
  let some: Pins = || {
    let some = Table::new(Name::new("pin_2025")).like(PINS);
    some.elements(Pin::TAGS, Elements::new())
  };
  let silent: Pins = || Table::new(Name::new("pin_2024"));
  assert_eq!(of(&[lacks, some, silent]), both("pin_2025", "pin_2024"));
  // the name of the default, written by hand, says what is meant there, and the other is silent
  let by_hand: Pins = || {
    let table = Table::new(named("old", "pin_2023")).like(PINS);
    table.elements(Pin::TAGS, Elements::new().table("pin_tags"))
  };
  let told = shared("old.pin_2024", "old.pin_2023");
  assert_eq!(of(&[pins, by_hand, y24]), told);
  let too: Pins = || {
    let table = Table::new(named("old", "pin_2024")).like(PINS);
    table.elements(Pin::TAGS, Elements::new().table("pin_tags"))
  };

  let view: Pins = || Table::view(Name::new("open"));
  let like: Pins = || Table::view(named("temp", "open")).like(PINS);
  let old: Pins = || Table::view(named("old", "open"));
  for right in [
    &[pins, beside][..],
    &[pins, beside, view],
    &[pins, beside, like],
    &[pins, y23],
    &[pins, y23, old],
    &[pins, by_hand, too],
  ] {
    let said = of(right);
    assert!(said.starts_with("table pin\n"), "{said}")
  }
}

/// What a mapping says of a collection, and where it lies.
#[derive(Clone, Copy, Debug)]
struct Say {
  view: bool,
  /// In the part `old`, and not in `main`.
  old: bool,
  like: Option<usize>,
  tags: Tags,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tags {
  Silent,
  Lacks,
  /// It speaks of the elements' table, and gives it no name.
  Speaks,
  /// It writes the name that is there by default.
  Names,
}

/// Three mappings of one entity, each a table or a view, in one of two parts of the database, by
/// itself or like another, with all that each can say of a collection. What is told as shared is
/// what a second reading finds, and in a set that builds no two tables have their elements in one
/// unless one of them says so.
#[test]
fn one_owner() {
  const ALL: [Tags; 4] = [Tags::Silent, Tags::Lacks, Tags::Speaks, Tags::Names];
  let say = |code: usize, [a, b]: [usize; 2]| Say {
    view: code % 2 == 1,
    old: code / 2 % 2 == 1,
    like: [None, Some(a), Some(b)][code / 4 % 3],
    tags: ALL[code / 12],
  };
  let names = ["a", "b", "c"];
  let (mut right, mut wrong) = (0, 0);
  // the first one speaks for itself and lies in `main`, which with any other set is one of these
  for code in 0..8 * 48 * 48 {
    if cfg!(miri) && code % 2_003 != 0 {
      continue;
    }
    let (first, second, third) = (code / 48 / 48, code / 48 % 48, code % 48);
    let first = first % 2 + first / 2 * 12;
    let said = [say(first, [1, 2]), say(second, [0, 2]), say(third, [0, 1])];
    let like = |n: usize| said[n].like;
    if (0..3).any(|n| like(n).is_some_and(|l| like(l).is_some())) {
      continue;
    }

    let has = |n: usize| match said[n].tags {
      Tags::Silent => like(n).is_none_or(|l| said[l].tags != Tags::Lacks),
      tags => tags != Tags::Lacks,
    };
    let names_it = |n: usize| said[n].tags == Tags::Names;
    let by_hand = |n: usize| names_it(n) || like(n).is_some_and(names_it);
    let at = |n: usize| match like(n) {
      Some(l) if said[n].view && !names_it(n) => said[l].old,
      _ => said[n].old,
    };
    let owner = |n: usize| match like(n) {
      Some(l) if !said[l].view && has(l) && at(l) == at(n) => l,
      _ => n,
    };
    let owes = |n: usize| {
      let owed = |m: usize| m != n && like(m).is_none() && names_it(m);
      like(n).is_none() && !names_it(n) && (0..3).any(owed)
    };
    let is_told = |n: usize| {
      let (view, is_there) = (said[n].view, |m: usize| has(m) && at(m) == at(n));
      let tables = (0..3).filter(|m| *m != n && !said[*m].view && is_there(*m));
      let tables = tables.filter(|m| !view || !by_hand(*m));
      let others: BTreeSet<_> = tables.map(owner).filter(|m| *m != n && !owes(*m)).collect();
      let answers = if view {
        like(n).is_none_or(|l| !has(l)) && others.len() > 1
      } else {
        owner(n) == n && !others.is_empty()
      };
      has(n) && !by_hand(n) && !owes(n) && answers
    };

    let name =
      |n: usize| Name::<Pin>::qualified(if said[n].old { "old" } else { "main" }, names[n]);
    let set = (0..3).fold(bare(), |set, n| {
      let table = if said[n].view {
        Table::view(name(n))
      } else {
        Table::new(name(n))
      };
      let table = match like(n) {
        Some(l) => table.like(name(l)),
        None => table,
      };
      set.with(match said[n].tags {
        Tags::Silent => table.lacks(Pin::VISITS),
        Tags::Lacks => table.lacks(Pin::VISITS).lacks(Pin::TAGS),
        tags => {
          let elements = Elements::new();
          let elements = match tags {
            Tags::Names => elements.table("pin_tags"),
            _ => elements,
          };
          table.lacks(Pin::VISITS).elements(Pin::TAGS, elements)
        }
      })
    });
    let expected: Vec<_> = (0..3).filter(|n| is_told(*n)).collect();
    match set.build() {
      Ok(set) => {
        assert_eq!(expected, [0; 0], "{said:?}");
        right += 1;
        let set = set.set();
        let tags = |n: usize| {
          let list = set.lists(set.tables()[n].lists()).first()?;
          (!said[n].view).then_some((list.part(), set.name(list.name())))
        };
        for (n, m) in [(0, 1), (0, 2), (1, 2)] {
          let is_one = tags(n).is_some() && tags(n) == tags(m);
          let is_like = owner(n) == owner(m);
          assert!(!is_one || is_like || by_hand(n) && by_hand(m), "{said:?}")
        }
      }
      Err(faults) => {
        let shared = faults.iter().filter_map(|fault| match fault {
          Fault::Shared(fault) => Some(fault.place().table()),
          _ => None,
        });
        let expected: Vec<_> = expected.into_iter().map(|n| name(n).raw()).collect();
        wrong += expected.len();
        assert_eq!(shared.collect::<Vec<_>>(), expected, "{said:?}: {faults}")
      }
    }
  }
  assert!(
    cfg!(miri) || right > 1_000 && wrong > 1_000,
    "{right} {wrong}"
  )
}

/// One table that three mappings describe, each of which lacks a member, or says by what name and in
/// what form it is there. Any two that differ are told, wherever the third one stands.
#[test]
fn three_sides_of_one_table() {
  const AT: [(&str, Storage); 3] = [
    ("at", Storage::UnixS),
    ("at", Storage::UnixMs),
    ("seen", Storage::UnixS),
  ];
  let names = [PINS, Name::new("archive"), Name::new("trash")];
  let orders = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
  ];
  // each names the table itself, or two are like the first one
  for (code, order, by_hand) in (0..64)
    .flat_map(|code| orders.map(|order| (code, order)))
    .flat_map(|(code, order)| [(code, order, true), (code, order, false)])
  {
    if cfg!(miri) && (code % 21 != 0 || order[0] != 1) {
      continue;
    }
    let said = [code % 4, code / 4 % 4, code / 16].map(|n: usize| n.checked_sub(1).map(|n| AT[n]));
    let set = order.iter().fold(bare(), |set, n| {
      let visits = match said[*n] {
        None => Elements::new().lacks(Visit::AT),
        Some((name, form)) => {
          let visits = Elements::new().column(Visit::AT, name);
          visits.stored(Visit::AT, form)
        }
      };
      let table = Table::new(names[*n]).lacks(Pin::TAGS);
      set.with(match (by_hand, n) {
        (true, _) => table.elements(Pin::VISITS, visits.table("visits")),
        (_, 0) => table.elements(Pin::VISITS, visits),
        _ => table.like(PINS).elements(Pin::VISITS, visits),
      })
    });
    let differs = |(i, n): (usize, &usize)| {
      let is_other = |m: &usize| said[*m].is_some() && said[*m] != said[*n];
      (said[*n].is_some() && order[..i].iter().any(is_other)).then_some(names[*n].raw())
    };
    let expected: Vec<_> = order.iter().enumerate().filter_map(differs).collect();
    let told = match set.build() {
      Ok(_) => Vec::new(),
      Err(faults) => {
        let told = faults.iter().map(|fault| match fault {
          Fault::Disagree(fault) => fault.place().table(),
          fault => panic!("{fault}"),
        });
        told.collect()
      }
    };
    assert_eq!(told, expected, "{said:?} {order:?} {by_hand}")
  }
}

/// The tags of the pins as rows of their own, all of which are as the elements would be.
#[derive(cribble::Entity)]
#[cribble(unguarded, key(pin_id, position))]
struct PinTag {
  pin_id: i64,
  position: i64,
  value: String,
}

#[derive(cribble::Entity)]
#[cribble(guarded, key(pin_id, position))]
struct SecretTag {
  pin_id: i64,
  position: i64,
  value: String,
}

impl Guarded for SecretTag {
  type By = i64;

  fn guard(by: &i64) -> Filter<Self> {
    SecretTag::PIN_ID.gt(*by)
  }
}

/// A name that was made never means the table of an entity, however well that would fit.
#[test]
fn a_made_name_is_not_meant() {
  fn with<E: Entity>(tags: Option<Elements<Item<String>>>) -> String {
    let pins = Table::new(PINS).lacks(Pin::VISITS);
    let pins = match tags {
      Some(tags) => pins.elements(Pin::TAGS, tags),
      None => pins,
    };
    lines(
      bare()
        .with(pins)
        .with(Table::<E>::new(Name::new("pin_tags"))),
    )
  }

  let one_name = "pin: Pin.tags and pin_tags: the two tables have one name, and one of them needs \
                  another";
  for silent in [|| None, || Some(Elements::new())] {
    assert_eq!(with::<PinTag>(silent()), one_name);
    assert_eq!(with::<SecretTag>(silent()), one_name)
  }
  let named = || Elements::new().table("pin_tags");
  assert!(with::<PinTag>(Some(named())).starts_with("table pin\n"));
  assert!(with::<SecretTag>(Some(named())).contains("which has a guard"));
  let seen = named().seen_with_parent("who reads a pin reads its tags");
  assert!(with::<SecretTag>(Some(seen)).starts_with("table pin\n"));
}

/// SQLite takes `A` for `a` in a name, and no other letter for another.
#[test]
fn folding() {
  let two = |a, b| {
    let meter = Table::new(b).stored(Meter::VALUE, Storage::I64);
    bare().with(plan(Table::new(a))).with(meter).build().is_ok()
  };
  assert!(!two(Name::new("one"), Name::new("One")));
  assert!(two(Name::new("é"), Name::new("É")));
  assert!(!two(Name::new("one"), Name::qualified("Main", "ONE")));
  assert!(two(Name::new("one"), Name::qualified("temp", "one")));

  let two = |a, b| {
    let plans = plan(Table::new(PLANS));
    let plans = plans.column(Plan::ID, a).column(Plan::PROJECT_ID, b);
    bare().with(plans).build().is_ok()
  };
  assert!(!two("one", "ONE"));
  assert!(two("é", "É"));
}

/// A row of a table that is an entity's own, and an element of a collection elsewhere.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Slip {
  #[cribble(key)]
  id: i64,
  album: Option<i64>,
  place: Option<i64>,
  text: Option<String>,
  title: String,
}

/// A member of an element can lie deeper than a way from the entity goes, and is told as the
/// collection.
#[test]
fn deep_in_an_element() {
  let nets = |knots| lines(bare().with(Table::new(NETS).elements(KNOTS, knots)));
  let deep = inner(7).then(Knot::A);
  let index = Index::on(deep);
  assert!(nets(knots().index(index)).contains("inner_inner_inner_inner_inner_inner_inner_a"));
  assert_eq!(
    nets(Elements::new()),
    "net: Net.core.knots is in itself, or has more than 32,767 columns, the most that any build of SQLite \
     takes: `lacks` ends it"
  );
  assert_eq!(
    nets(knots().lacks(deep).index(index)),
    "net: Net.core.knots is lacked by this table, and `index` names it"
  );
  let end = inner(6).then(Knot::END).steps();
  let end = inside(Meta::of::<Net>(), Some(KNOTS.steps()), end);
  assert_eq!(end.map(Meta::name), Some("End"));
  // a table that is like this one has the fault from there, unless it says the word itself
  let text = |knots: Elements<Knot>| knots.stored(deep, Storage::Text);
  let nets = || Table::new(NETS).elements(KNOTS, text(knots()));
  let copy = || Table::new(Name::new("old_net")).like(NETS);
  let told = "Net.core.knots cannot be stored as `text`: that form is for other values";
  assert_eq!(
    lines(bare().with(nets()).with(copy())),
    format!("net: {told}")
  );
  let copy = copy().elements(KNOTS, text(Elements::new()));
  assert_eq!(
    lines(bare().with(nets()).with(copy)),
    format!("net: {told}\nold_net: {told}")
  );
}

/// A composite that ends the key at a ninth step is a part of it all the same.
#[test]
fn deep_in_a_key() {
  macro_rules! each_in_the_next {
    ($($Outer:ident $Inner:ident)*) => {$(
      #[derive(Clone, cribble::Composite)]
      #[cribble(ops = ordered)]
      struct $Outer {
        k: $Inner,
      }
    )*};
  }
  each_in_the_next!(A i64 B A C B D C E D F E G F H G);
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Doll {
    #[cribble(key)]
    k: H,
  }
  let way = Doll::K.then(H::K).then(G::K).then(F::K);
  let end = way.then(E::K).then(D::K).then(C::K).then(B::K);
  let dolls = Table::new(Name::<Doll>::new("doll"));
  assert_eq!(
    lines(bare().with(dolls.lacks(end))),
    "doll: Doll.k.k.k.k.k.k.k.k: no table lacks its key, nor that of a collection its element"
  );
}

/// An order has 256 keys at most, with those that the entity's key adds.
#[test]
fn a_long_order() {
  macro_rules! four_times {
    ($($Four:ident $One:ident)*) => {$(
      #[derive(Clone, cribble::Composite)]
      #[cribble(ops = ordered)]
      struct $Four {
        a: $One,
        b: $One,
        c: $One,
        d: $One,
      }
    )*};
  }
  four_times!(Four i64 Sixteen Four SixtyFour Sixteen Many SixtyFour);
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Ruler {
    #[cribble(key)]
    marks: Many,
    no: i64,
    at: i64,
  }
  let rulers = |index| lines(bare().with(Table::new(Name::<Ruler>::new("ruler")).index(index)));
  let by_no = Index::on(Ruler::NO);
  assert!(!rulers(by_no).contains("ruler: "));
  assert_eq!(
    rulers(by_no.by([Ruler::AT.asc()])),
    "ruler: an index pins at most eight members, and sorts by at most eight keys, or 256 with those \
     that the entity's key adds"
  );
}

/// The elements of a collection may be the rows of an entity's own table, if both say the same of it.
#[test]
fn an_entity_as_an_element() {
  // the tags of an issue are the texts of its comments
  let bodies = || {
    Elements::new()
      .table("comment")
      .parent(["project_id", "issue_no"])
      .position("id")
      .column(Issue::TAGS.item(), "body")
  };
  let with = |bodies| {
    let issues = issue(told(Table::new(ISSUES)));
    let issues = issues.elements(Issue::TAGS, bodies);
    let set = builder().with(issues);
    lines(set.with(Table::new(COMMENTS).lacks(Comment::ISSUE)))
  };
  let guarded = "issue: Issue.tags: its elements are rows of Comment, which has a guard, and are \
                 read past it: `Elements::seen_with_parent` says why that is right";
  assert_eq!(with(bodies()), guarded);
  let why = "who reads an issue reads its comments";
  assert!(with(bodies().seen_with_parent(why)).starts_with("table issue\n"));

  // a row there may be nobody's element, so what says whose it is may be null there, and here not
  let slips = |text| {
    Elements::new()
      .table("slip")
      .parent(["album"])
      .position("place")
      .null_when_empty(Album::NOTES.item())
      .column(Note::TEXT, text)
  };
  let with = |notes| {
    let albums = Table::new(ALBUMS).lacks(Album::MARKS).lacks(Album::TRACKS);
    let set = bare().with(albums.elements(Album::NOTES, notes));
    lines(set.with(Table::new(Name::<Slip>::new("slip"))))
  };
  assert!(with(slips("text")).starts_with("table album\n"));
  // another form, and a null where there can be none
  for name in ["id", "title"] {
    let differ = format!(
      "album: Album.notes.text and slip: Slip.{name} lie in one table, and the two do not say \
       the same of a column"
    );
    assert_eq!(with(slips(name)), differ);
  }
}

/// Without memory for a part of it there is no set, and no list of faults that seems whole.
#[test]
fn memory() {
  let right = whole_or_out_of_memory(|alloc| {
    let shifts = Elements::new_in(alloc)
      .table("shifts")
      .parent(["line"])
      .column(Shift::START, "begins");
    let view = Table::view_in(Name::<HTTPLogLine>::new("log"), alloc)
      .like(LOG)
      .index(Index::on(HTTPLogLine::OK))
      .elements(HTTPLogLine::SHIFTS, shifts);
    lines(all(alloc).with(view))
  });
  let wrong = whole_or_out_of_memory(|alloc| {
    let plans = Table::new_in(PLANS, alloc).column(Plan::AMOUNT, "id");
    lines(all(alloc).with(plans))
  });
  assert!(right > 50 && wrong > 50, "{right} and {wrong}");
}

/// `like` refuses a mapping naming itself, even when it has other faults, and refuses a table name
/// that belongs to another entity in the set.
#[test]
fn like_rejects_self_and_other_entity() {
  let unknown = |set: Builder<Sqlite>| {
    let faults = set.build().unwrap_err();
    assert_eq!(faults.len(), 1, "{faults}");
    let fault = faults.iter().next().unwrap();
    assert!(fault.is_unknown(), "{fault}");
    fault.to_string()
  };

  let self_clean = bare().with(plan(Table::new(PLANS)).like(PLANS));
  assert_eq!(
    unknown(self_clean),
    "plan: `like` names plan, which is no other table of this entity in the set, or is itself like \
     another"
  );
  // even when another fault is present, self-like must never cancel faults against itself
  let self_with_fault = bare().with(Table::new(PLANS).like(PLANS));
  assert_eq!(
    unknown(self_with_fault),
    "plan: `like` names plan, which is no other table of this entity in the set, or is itself like \
     another"
  );
  let other_entity = builder()
    .with(board(Table::new(BOARDS)))
    .with(plan(Table::new(PLANS)).like(Name::<Plan>::new("board")));
  assert_eq!(
    unknown(other_entity),
    "plan: `like` names board, which is no other table of this entity in the set, or is itself \
     like another"
  );
}

/// `reads` refuses a table name that exists in the set under a different entity.
#[test]
fn reads_rejects_other_entity_table() {
  let self_wrong =
    bare().with(Table::new(PLANS).reads(Plan::PROJECT, Name::<Project>::new("plan")));
  let faults = self_wrong.build().unwrap_err();
  assert_eq!(
    faults.to_string(),
    "plan: Plan.project: `reads` names plan, which is not in the set"
  );

  let other_wrong = bare()
    .with(Table::new(Name::<Meter>::new("project")).stored(Meter::VALUE, Storage::I64))
    .with(Table::new(PLANS).reads(Plan::PROJECT, PROJECTS));
  let faults = other_wrong.build().unwrap_err();
  assert_eq!(
    faults.to_string(),
    "plan: Plan.project: `reads` names project, which is not in the set"
  );
}

/// A relation fails when the target table lacks a column that the relation compares.
#[test]
fn relation_fails_when_target_lacks_compared_column() {
  let set = builder()
    .with(told(planned(Table::new(ISSUES))))
    .with(plan(Table::new(PLANS)).lacks(Plan::PROJECT_ID));
  let faults = set.build().unwrap_err();
  assert_eq!(
    faults.to_string(),
    "plan: Plan.project_id is lacked by this table, and Issue.plan compares it: `lacks` takes the \
     relation out as well, and `reads` names another table for it"
  );
}

/// Non-derived members of a set's composite element are part of its key and cannot be lacked;
/// derived members are not part of the key.
#[test]
fn set_element_members_cannot_be_lacked() {
  #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, cribble::Composite)]
  struct Slot {
    from: u8,
    #[cribble(derived(from, until))]
    hours: u8,
    until: u8,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Roster {
    #[cribble(key)]
    id: i64,
    slots: BTreeSet<Slot>,
  }

  let with = |slots: Elements<Slot>| {
    bare()
      .with(Table::new(Name::<Roster>::new("roster")).elements(Roster::SLOTS, slots))
      .build()
  };
  let err = with(Elements::new().lacks(Slot::FROM)).unwrap_err();
  assert_eq!(
    err.to_string(),
    "roster: Roster.slots.from: no table lacks its key, nor that of a collection its element"
  );
  let err = with(Elements::new().lacks(Slot::UNTIL)).unwrap_err();
  assert_eq!(
    err.to_string(),
    "roster: Roster.slots.until: no table lacks its key, nor that of a collection its element"
  );
  assert!(with(Elements::new().lacks(Slot::HOURS)).is_ok());
}

/// A set whose element itself is nullable (`BTreeSet<Option<T>>`) is refused with `NullInSet`.
#[test]
fn nullable_set_element_is_refused() {
  #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, cribble::Composite)]
  struct Tag {
    code: i64,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct ScalarSet {
    #[cribble(key)]
    id: i64,
    items: BTreeSet<Option<i64>>,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct CompositeSet {
    #[cribble(key)]
    id: i64,
    tags: BTreeSet<Option<Tag>>,
  }

  let err = bare()
    .with(Table::new(Name::<ScalarSet>::new("scalar_set")))
    .build()
    .unwrap_err();
  assert_eq!(
    err.to_string(),
    "scalar_set: ScalarSet.items can be null, and is a part of the key of a set's table: a list \
     can have nulls"
  );
  let err = bare()
    .with(Table::new(Name::<CompositeSet>::new("composite_set")))
    .build()
    .unwrap_err();
  assert_eq!(
    err.to_string(),
    "composite_set: CompositeSet.tags can be null, and is a part of the key of a set's table: a \
     list can have nulls"
  );
}

/// `Builder::unchecked` clears form checks across all tables, presence columns, parent columns, and
/// collection elements, without suppressing `values_checked`.
#[test]
fn builder_unchecked_clears_form_checks() {
  let tables = all(Global).unchecked().build().unwrap();
  let set = tables.set();
  for table in set.tables() {
    assert!(set.columns(table.columns()).iter().all(|c| !c.is_checked()));
    for list in set.lists(table.lists()) {
      assert!(set.columns(list.columns()).iter().all(|c| !c.is_checked()));
    }
  }

  let tables = bare()
    .unchecked()
    .with(
      plan(Table::new(PLANS))
        .stored(Plan::AMOUNT, Storage::decimal(12, 2))
        .values_checked(Plan::AMOUNT),
    )
    .build()
    .unwrap();
  let set = tables.set();
  let amount = set
    .column(set.tables()[0].columns(), Plan::AMOUNT.steps())
    .unwrap();
  assert!(!amount.is_checked());
  assert!(amount.has_checked_values());

  // colliding form-checked names no longer collide when all form checks are disabled
  let long = Table::new(LOG)
    .column(HTTPLogLine::OK, "the_length_of_the_name_of_column_157538")
    .column(HTTPLogLine::SIZE, "the_length_of_the_name_of_column_296006");
  assert!(bare().unchecked().with(long).build().is_ok());
}

/// A presence column inside a nullable composite is itself nullable and tells the outer composite's
/// null, so the outer composite needs no presence word of its own. A derived member tells nothing
/// of the composite's null.
#[test]
fn presence_inside_nullable_composite() {
  #[derive(Clone, cribble::Composite)]
  struct Inner {
    text: Option<String>,
  }

  #[derive(Clone, cribble::Composite)]
  struct Outer {
    inner: Option<Inner>,
    #[cribble(derived(inner))]
    has_text: bool,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Boxed {
    #[cribble(key)]
    id: i64,
    outer: Option<Outer>,
  }

  const BOXED: Name<Boxed> = Name::new("boxed");
  let inner = Boxed::OUTER.then(Outer::INNER);

  let tables = bare()
    .with(Table::new(BOXED).presence(inner, "has_inner"))
    .build()
    .unwrap();
  let set = tables.set();
  let boxed = &set.tables()[0];
  let presence = set
    .columns(boxed.columns())
    .iter()
    .find(|c| c.role().is_presence())
    .unwrap();
  assert_eq!(set.name(presence.name()), "has_inner");
  assert!(presence.is_nullable());
  assert_eq!(presence.form().storage(), Storage::Bool);
  assert!(presence.is_checked());
  assert!(matches!(
    set.absence(boxed, Boxed::OUTER.steps()),
    Some(Absence::Within(col)) if set.name(col.name()) == "has_inner"
  ));
  assert!(matches!(
    set.absence(boxed, inner.steps()),
    Some(Absence::Presence(col)) if set.name(col.name()) == "has_inner"
  ));

  // without a presence word on `inner`, only `inner` is reported (not a second fault on `outer`)
  let err = bare().with(Table::new(BOXED)).build().unwrap_err();
  assert_eq!(
    err.to_string(),
    "boxed: Boxed.outer.inner can be null, and no column shows it: `presence` gives it one that \
     does, and by `null_when_empty` it is null where nothing is in it, if this table has more of \
     it than what is derived"
  );

  // adding a presence word on `outer` as well is idle because `has_inner` already tells it
  let err = bare()
    .with(
      Table::new(BOXED)
        .presence(inner, "has_inner")
        .presence(Boxed::OUTER, "has_outer"),
    )
    .build()
    .unwrap_err();
  assert_eq!(
    err.to_string(),
    "boxed: Boxed.outer: `presence` says nothing here: it is never null, or a column shows it \
     already"
  );

  // when `inner` is lacked, only the derived member remains: `null_when_empty` is refused and
  // `presence` on `outer` is required (and non-nullable)
  for table in [
    Table::new(BOXED).lacks(inner),
    Table::new(BOXED).lacks(inner).null_when_empty(Boxed::OUTER),
  ] {
    let err = bare().with(table).build().unwrap_err();
    assert_eq!(
      err.to_string(),
      "boxed: Boxed.outer can be null, and no column shows it: `presence` gives it one that does, \
       and by `null_when_empty` it is null where nothing is in it, if this table has more of it \
       than what is derived"
    );
  }
  let tables = bare()
    .with(
      Table::new(BOXED)
        .lacks(inner)
        .presence(Boxed::OUTER, "has_outer"),
    )
    .build()
    .unwrap();
  let set = tables.set();
  let boxed = &set.tables()[0];
  let outer_pres = set
    .columns(boxed.columns())
    .iter()
    .find(|c| c.role().is_presence())
    .unwrap();
  assert_eq!(set.name(outer_pres.name()), "has_outer");
  assert!(!outer_pres.is_nullable());
  assert!(matches!(
    set.absence(boxed, Boxed::OUTER.steps()),
    Some(Absence::Presence(col)) if set.name(col.name()) == "has_outer"
  ));
}

/// Two mappings sharing one collection's elements table cannot map distinct members or roles onto
/// the same column name.
#[test]
fn shared_elements_table_rejects_aliased_members() {
  #[derive(Clone, cribble::Composite)]
  struct Flag {
    text: Option<String>,
  }

  #[derive(Clone, cribble::Composite)]
  struct Entry {
    a: i64,
    b: i64,
    ok: bool,
    flag: Option<Flag>,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Ledger {
    #[cribble(key)]
    id: i64,
    rows: Vec<Entry>,
  }

  const LEDGER_A: Name<Ledger> = Name::new("ledger_a");
  const LEDGER_B: Name<Ledger> = Name::new("ledger_b");
  let a = Elements::new()
    .table("entries")
    .lacks(Entry::A)
    .lacks(Entry::OK)
    .lacks(Entry::FLAG)
    .column(Entry::B, "x");
  let b = Elements::new()
    .table("entries")
    .lacks(Entry::B)
    .lacks(Entry::OK)
    .lacks(Entry::FLAG)
    .column(Entry::A, "x");
  let err = bare()
    .with(Table::new(LEDGER_A).elements(Ledger::ROWS, a))
    .with(Table::new(LEDGER_B).elements(Ledger::ROWS, b))
    .build()
    .unwrap_err();
  assert_eq!(
    err.to_string(),
    "ledger_b: Ledger.rows.a and ledger_a: Ledger.rows.b lie in one table, and the two do not say \
     the same of a column"
  );

  // aliasing a presence column with a bool member of identical storage and checks is refused too
  let pres = Elements::new()
    .table("entries")
    .lacks(Entry::A)
    .lacks(Entry::B)
    .lacks(Entry::OK)
    .presence(Entry::FLAG, "x");
  let member = Elements::new()
    .table("entries")
    .lacks(Entry::A)
    .lacks(Entry::B)
    .lacks(Entry::FLAG)
    .column(Entry::OK, "x");
  let err = bare()
    .with(Table::new(LEDGER_A).elements(Ledger::ROWS, pres))
    .with(Table::new(LEDGER_B).elements(Ledger::ROWS, member))
    .build()
    .unwrap_err();
  assert_eq!(err.len(), 1, "{err}");
  assert!(err.iter().all(|f| f.is_disagree()), "{err}");
}

/// `SameCheck` catches colliding constraint names between `values_checked` columns even when their
/// storage forms have no form check.
#[test]
fn same_check_catches_values_checked_columns() {
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Bounded {
    #[cribble(key)]
    id: i64,
    a: u32,
    b: u32,
  }

  let table = || {
    Table::new(Name::<Bounded>::new("bounded"))
      .column(Bounded::A, "the_length_of_the_name_of_column_157538")
      .column(Bounded::B, "the_length_of_the_name_of_column_296006")
  };
  let err = bare()
    .with(
      table()
        .values_checked(Bounded::A)
        .values_checked(Bounded::B),
    )
    .build()
    .unwrap_err();
  assert_eq!(
    err.to_string(),
    "bounded: Bounded.b and Bounded.a: the checks of the two columns would have one name, and \
     another name of a column gives another"
  );
  assert!(
    bare()
      .with(table().values_checked(Bounded::A))
      .build()
      .is_ok()
  );
}

/// `Table::large`, `Index::selective`, and relation words are recorded on the mapping and are not
/// inherited through `Table::like`.
#[test]
fn large_selective_and_like_own_words() {
  let base = Table::new(PLANS)
    .large()
    .index(Index::on(Plan::AMOUNT).selective())
    .reads(Plan::PROJECT, PROJECTS)
    .enforced(Plan::PROJECT)
    .unindexed(Plan::PROJECT);
  let copy = Table::new(OLD_PLANS)
    .like(PLANS)
    .reads(Plan::PROJECT, OLD_PROJECTS);
  let tables = builder()
    .with(project(Table::new(PROJECTS)))
    .with(project(Table::new(OLD_PROJECTS)))
    .with(base)
    .with(copy)
    .build()
    .unwrap();
  let set = tables.set();
  let base = set.table(PLANS.raw(), Meta::of::<Plan>()).unwrap();
  let copy = set.table(OLD_PLANS.raw(), Meta::of::<Plan>()).unwrap();
  assert!(base.is_large());
  assert!(!copy.is_large());
  let text = shown(&tables);
  assert!(text.contains("table plan large\n"), "{text}");
  assert!(text.contains("table old_plan\n"), "{text}");

  let base_indexes = set.indexes(base.indexes());
  assert_eq!(base_indexes.len(), 1);
  assert!(base_indexes[0].is_selective());
  assert!(set.indexes(copy.indexes()).is_empty());

  let base_end = set.end(base, Plan::PROJECT.steps()).unwrap();
  assert!(base_end.is_enforced() && base_end.is_unindexed());
  let copy_end = set.end(copy, Plan::PROJECT.steps()).unwrap();
  assert!(!copy_end.is_enforced() && !copy_end.is_unindexed());

  // `reads` is not inherited via `like`: omitting it on `copy` triggers `WhichTable`
  let ambiguous = builder()
    .with(project(Table::new(PROJECTS)))
    .with(project(Table::new(OLD_PROJECTS)))
    .with(Table::new(PLANS).reads(Plan::PROJECT, PROJECTS))
    .with(Table::new(OLD_PLANS).like(PLANS))
    .build()
    .unwrap_err();
  assert_eq!(
    ambiguous.to_string(),
    "old_plan: Plan.project leads to Project, which several tables of the set hold: `reads` says \
     which one"
  );
}

/// `unindexed` on a backref whose collection elements lie only in a view is `OfView`; if a real
/// table shares those elements, `unindexed` is accepted.
#[test]
fn unindexed_backref_into_view_collection() {
  let issues = || {
    told(Table::new(ISSUES))
      .lacks(Issue::PROJECT)
      .lacks(Issue::WATCHED)
      .lacks(Issue::PARENT)
      .lacks(Issue::PARTS)
      .lacks(Issue::PLAN)
      .lacks(Issue::HOME.to(Home::OWNER))
  };
  let err = builder()
    .with(issues().unindexed(Issue::TIED))
    .with(Table::view(BOARDS))
    .build()
    .unwrap_err();
  assert_eq!(
    err.to_string(),
    "issue: Issue.tied: `unindexed` is about a table, and this lies in a view: say it of the table \
     beneath"
  );

  // when a real table backs the same `board_ties` table, `unindexed` is allowed
  let ok = builder()
    .with(issues().reads(Issue::TIED, BOARDS).unindexed(Issue::TIED))
    .with(Table::new(OLD_BOARDS))
    .with(Table::view(BOARDS).like(OLD_BOARDS))
    .build();
  assert!(ok.is_ok(), "{ok:?}");
}

/// More than 32,767 columns within the 8-step depth limit is refused with `Endless`.
#[test]
fn more_than_most_columns_is_endless() {
  macro_rules! eight_times {
    ($($Eight:ident $One:ident)*) => {$(
      #[derive(Clone, cribble::Composite)]
      struct $Eight {
        c0: $One,
        c1: $One,
        c2: $One,
        c3: $One,
        c4: $One,
        c5: $One,
        c6: $One,
        c7: $One,
      }
    )*};
  }
  eight_times!(N8 i64 N64 N8 N512 N64 N4096 N512 N32768 N4096);

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Wide {
    #[cribble(key)]
    id: i64,
    cols: N32768,
  }

  let err = bare()
    .with(Table::new(Name::<Wide>::new("wide")))
    .build()
    .unwrap_err();
  assert_eq!(err.len(), 1, "{err}");
  assert!(err.iter().all(|f| f.is_endless()), "{err}");
}

/// A `like` mapping that repeats a faulty `Elements::{table, parent}` word reports its own fault,
/// and a view with `enforced` or `unindexed` on a relation reports a single `OfView` fault.
#[test]
fn like_keeps_own_elements_name_fault_and_view_relation_words_told_once() {
  let base =
    issue(told(Table::new(ISSUES))).elements(Issue::TAGS, Elements::new().table("issue_watches"));
  let copy = Table::view(OPEN)
    .like(ISSUES)
    .elements(Issue::TAGS, Elements::new().table("issue_watches"));
  let err = builder().with(base).with(copy).build().unwrap_err();
  assert_eq!(err.len(), 2, "{err}");
  assert!(err.iter().all(|f| f.is_same_table()), "{err}");

  for (plans, word) in [
    (Table::view(PLANS).enforced(Plan::PROJECT), "enforced"),
    (Table::view(PLANS).unindexed(Plan::PROJECT), "unindexed"),
  ] {
    let err = builder()
      .with(project(Table::new(PROJECTS)))
      .with(plans)
      .build()
      .unwrap_err();
    assert_eq!(
      err.to_string(),
      format!(
        "plan: Plan.project: `{word}` is about a table, and this lies in a view: say it of the \
         table beneath"
      )
    );
  }
}
