use super::{
  write::{is_one_unique, serves},
  *,
};
use crate::{Elements, Index, Name, Sqlite, Storage, Table, samples::*, tables::Builder};
use core::{cmp::Ordering, num::NonZero};
use cribble::{Entity, NullOrder, Path, SortKey};
use cribble_testkit::memory::whole_or_out_of_memory;
use model::{Dice, is_right, schema};
use packvec::{Bytes, Utf8Bytes};
use std::{
  collections::BTreeSet,
  format,
  string::{String, ToString},
  vec,
  vec::Vec,
};

mod laws;
mod model;

fn text<A: Allocator + Clone>(set: Builder<Sqlite, A>, nulls: NullOrder) -> String {
  let set = match set.build() {
    Ok(set) => set,
    Err(faults) => return faults.to_string(),
  };
  match set.needs(&Settings::new().with_null_order(nulls)) {
    Ok(schema) => schema.to_string(),
    Err(why) => why.to_string(),
  }
}

/// What it says of one table.
fn section(text: &str, name: &str) -> String {
  let line = |word| format!("{word} {name}");
  let mut lines = text
    .lines()
    .skip_while(|l| *l != line("table") && *l != line("view"));
  let first = lines.next().unwrap_or_default();
  let rest = lines.take_while(|l| l.starts_with(' '));
  [first]
    .into_iter()
    .chain(rest)
    .map(|l| format!("{l}\n"))
    .collect()
}

/// Every table of the samples, letter by letter. A change here is a break: it stands in the file of
/// every service.
#[test]
fn golden() {
  let expected = "\
cribble-schema 1
table board
  entity Board
  column name member name storage text not-null
  key (name)
table board_ties
  elements of Board member ties list
  column at element at storage unix-ms null
  column board_name parent name storage text not-null
  column no element no storage i64 null
  column position position storage i64 not-null
  column project_id element project_id storage i64 holds u64 not-null
  key (board_name, position)
  index (project_id, no)
  reference (project_id, no) to issue (project_id, no)
table comment
  entity Comment
  column body member body storage text not-null
  column id member id storage i64 not-null
  column issue_no member issue_no storage i64 not-null
  column project_id member project_id storage i64 holds u64 not-null
  key (id)
  index (project_id, issue_no)
  reference (project_id, issue_no) to issue (project_id, no)
table http_log_line
  entity HTTPLogLine
  column body member body storage blob max 1000 null
  column digest member digest storage blob(16) not-null
  column letter member letter storage i64 holds u21 not-null
  column ok member ok storage bool not-null
  column rights member rights storage i64 holds flags(67) not-null
  column shift_end member shift.end storage i64 not-null
  column shift_hours member shift.hours storage i64 not-null
  column shift_start member shift.start storage i64 not-null
  column size member size storage i128 not-null
  column took member took storage f64 not-null
  key (digest)
table http_log_line_shifts
  elements of HTTPLogLine member shifts list
  column end element end storage i64 null
  column hours element hours storage i64 null
  column http_log_line_digest parent digest storage blob(16) not-null
  column position position storage i64 not-null
  column start element start storage i64 null
  key (http_log_line_digest, position)
table issue
  entity Issue
  column budget member budget storage decimal(9,2) null
  column has_phones present phones storage bool not-null
  column hash member hash storage u128 not-null
  column home_city member home.city storage text null
  column home_owner_id member home.owner_id storage i64 holds u64 null
  column home_spot_x member home.spot.x storage f64 null
  column home_spot_y member home.spot.y storage f64 null
  column no member no storage i64 not-null
  column parent_no member parent_no storage i64 null
  column project_id member project_id storage i64 holds u64 not-null
  column seen member seen storage unix-ms null
  column state member state storage i64 holds u32 enum not-null
    value todo 1
    value done 2
  column title member title storage text null
  key (project_id, no)
  index (home_owner_id)
  index (project_id, parent_no)
  reference (home_owner_id) to project (id)
  reference (project_id) to project (id)
  reference (project_id, parent_no) to issue (project_id, no)
table issue_phones
  elements of Issue member phones list
  column issue_no parent no storage i64 not-null
  column issue_project_id parent project_id storage i64 holds u64 not-null
  column kind element kind storage text null
  column number element number storage text not-null
  column position position storage i64 not-null
  key (issue_project_id, issue_no, position)
table issue_tags
  elements of Issue member tags list
  column issue_no parent no storage i64 not-null
  column issue_project_id parent project_id storage i64 holds u64 not-null
  column position position storage i64 not-null
  column value value storage text not-null
  key (issue_project_id, issue_no, position)
  index (value) by (issue_project_id, issue_no)
table issue_watches
  elements of Issue member watches set
  column issue_no parent no storage i64 not-null
  column issue_project_id parent project_id storage i64 holds u64 not-null
  column value value storage i64 holds u64 not-null
  key (issue_project_id, issue_no, value)
  index (value) by (issue_project_id, issue_no)
  reference (value) to project (id)
table plan
  entity Plan
  column amount member amount storage decimal(9,2) not-null
  column id member id storage i64 holds i32 not-null
  column project_id member project_id storage i64 holds u64 not-null
  key (id)
  unique (project_id)
  reference (project_id) to project (id)
table project
  entity Project
  column colour member colour storage text enum not-null
    value dark_blue
    value red
  column id member id storage i64 holds u64 not-null
  column name member name storage text max 80 not-null
  column opened member opened storage unix-ms not-null
  key (id)
  unique (name)
";
  let nulls = [
    NullOrder::Smallest,
    NullOrder::Largest,
    NullOrder::First,
    NullOrder::Last,
  ];
  for nulls in nulls {
    assert_eq!(text(all(Global), nulls), expected);
  }
}

#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
#[cribble(store = name)]
enum Stage {
  #[cribble(was = "open", was = "new one")]
  Todo,
  #[cribble(name = "in \"review\"")]
  Review,
  #[cribble(unknown)]
  Other(String),
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(store = number)]
enum Rank {
  #[cribble(number = 10)]
  High,
  #[cribble(number = 9, was = "cheap")]
  Low,
  #[cribble(unknown)]
  Other(u32),
}

/// What it is called needs quotes, and was called otherwise before.
#[derive(cribble::Entity)]
#[cribble(
  unguarded,
  name = "Work item",
  was = "Ticket",
  was = "Old ticket",
  revision = 3
)]
struct Item {
  #[cribble(key)]
  no: u32,
  #[cribble(name = "taken at", was = "seen")]
  taken: Option<At>,
  stage: Option<Stage>,
  rank: Rank,
  #[cribble(max = 40)]
  code: String,
  rights: Rights,
  #[cribble(was = "address")]
  place: Option<Place>,
  #[cribble(was = "labels", was = "tags")]
  stamps: Vec<Option<Stamp>>,
  seals: Vec<Stamp>,
  slots: BTreeSet<Slot>,
}

#[derive(Clone, Debug, PartialEq, PartialOrd, Eq, Ord, cribble::Composite)]
struct Slot {
  from: u8,
  #[cribble(derived(from, until))]
  hours: u8,
  until: u8,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
struct Place {
  #[cribble(was = "town")]
  city: Option<String>,
  floor: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, cribble::Composite)]
struct Stamp {
  text: Option<String>,
  #[cribble(was = "spot")]
  place: Option<Place>,
}

const ITEMS: Name<Item> = Name::new("item");
const OLD_ITEMS: Name<Item> = Name::qualified("old file", "item");

/// Every word that a column has, and the names that need quotes.
#[test]
fn golden_words() {
  let stamps = Elements::new()
    .presence(Item::STAMPS.item(), "there")
    .null_when_empty(Stamp::PLACE)
    .index(Index::on(Stamp::TEXT));
  let seals = Elements::new().presence(Stamp::PLACE, "has place");
  let items = Table::new(ITEMS)
    .presence(Item::PLACE, "has place")
    .unchecked(Item::TAKEN)
    .values_checked(Item::CODE)
    .values_checked(Item::RIGHTS)
    .elements(Item::STAMPS, stamps)
    .elements(Item::SEALS, seals)
    .index(Index::on(Item::STAGE).by([Item::TAKEN.desc()]));
  let old = Table::view(OLD_ITEMS).like(ITEMS);
  let old = old
    .lacks(Item::STAMPS)
    .lacks(Item::SEALS)
    .lacks(Item::SLOTS)
    .column(Item::NO, "№");
  let set = Tables::builder(Sqlite).with_instants(Storage::UnixMs);
  let expected = "\
cribble-schema 1
table item
  entity \"Work item\" revision 3 was (Ticket, \"Old ticket\")
  column code member code storage text max 40 not-null values-checked
  column \"has place\" present place was (address) storage bool not-null
  column no member no storage i64 holds u32 not-null
  column place_city member place.city was (address).(town) storage text null
  column place_floor member place.floor was (address).() storage i64 holds u8 null
  column rank member rank storage i64 holds u32 enum open not-null
    value low 9 was (cheap)
    value high 10
  column rights member rights storage i64 holds flags(67) not-null values-checked
  column stage member stage storage text enum open null
    value \"in \"\"review\"\"\"
    value todo was (open, \"new one\")
  column \"taken at\" member \"taken at\" was (seen) storage unix-ms null unchecked
  key (no)
  index (stage) by (\"taken at\" desc nulls last, no desc)
table \"work item_seals\"
  elements of \"Work item\" member seals list
  column \"has place\" element-present place was (spot) storage bool not-null
  column place_city element place.city was (spot).(town) storage text null
  column place_floor element place.floor was (spot).() storage i64 holds u8 null
  column position position storage i64 not-null
  column text element text storage text null
  column \"work item_no\" parent no storage i64 holds u32 not-null
  key (\"work item_no\", position)
table \"work item_slots\"
  elements of \"Work item\" member slots set
  column from element from storage i64 holds u8 not-null
  column hours element hours storage i64 holds u8 not-null
  column until element until storage i64 holds u8 not-null
  column \"work item_no\" parent no storage i64 holds u32 not-null
  key (\"work item_no\", from, until)
table \"work item_stamps\"
  elements of \"Work item\" member stamps was (labels, tags) list
  column place_city element place.city was (spot).(town) storage text null
  column place_floor element place.floor was (spot).() storage i64 holds u8 null
  column position position storage i64 not-null
  column text element text storage text null
  column there value-present storage bool not-null
  column \"work item_no\" parent no storage i64 holds u32 not-null
  key (\"work item_no\", position)
  index (text) by (\"work item_no\")
view \"old file\".item
  entity \"Work item\" revision 3 was (Ticket, \"Old ticket\")
  column code member code storage text max 40 not-null
  column \"has place\" present place was (address) storage bool not-null
  column place_city member place.city was (address).(town) storage text null
  column place_floor member place.floor was (address).() storage i64 holds u8 null
  column rank member rank storage i64 holds u32 enum open not-null
    value low 9 was (cheap)
    value high 10
  column rights member rights storage i64 holds flags(67) not-null
  column stage member stage storage text enum open null
    value \"in \"\"review\"\"\"
    value todo was (open, \"new one\")
  column \"taken at\" member \"taken at\" was (seen) storage unix-ms null
  column \"№\" member no storage i64 holds u32 not-null
";
  assert_eq!(
    text(set.with(items).with(old), NullOrder::Smallest),
    expected
  );
}

/// A member of each type that cribble makes a scalar itself, and of each shape that its derive has.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Shipped {
  #[cribble(key)]
  id: ShippedId,
  truth: bool,
  i8: i8,
  i16: i16,
  i32: i32,
  i64: i64,
  i128: i128,
  u8: u8,
  u16: u16,
  u32: u32,
  u64: u64,
  u128: u128,
  over_zero: NonZero<u16>,
  over_zero_wide: NonZero<u128>,
  f32: f32,
  f64: f64,
  letter: char,
  text: String,
  utf8: Utf8Bytes,
  #[cribble(bytes)]
  code: [u8; 4],
  #[cribble(bytes)]
  blob: Vec<u8>,
  #[cribble(bytes)]
  shared: Bytes,
  #[cribble(list(bytes))]
  parts: Vec<[u8; 2]>,
  colour: Colour,
  state: State,
  stage: Stage,
  rank: Rank,
  rights: Rights,
  slug: Slug,
  digest: ShippedDigest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, cribble::Scalar)]
struct ShippedId(u64);

#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
struct Slug(String);

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct ShippedDigest(#[cribble(bytes)] [u8; 16]);

const SHIPPED: Name<Shipped> = Name::new("shipped");

/// What each of cribble's own types says of itself stands in the file of every service that has a
/// member of it. A change here is a break of all of them.
#[test]
fn what_cribble_states() {
  let expected = "\
cribble-schema 1
table shipped
  entity Shipped
  column blob member blob storage blob not-null
  column code member code storage blob(4) not-null
  column colour member colour storage text enum not-null
    value dark_blue
    value red
  column digest member digest storage blob(16) not-null
  column f32 member f32 storage f64 not-null
  column f64 member f64 storage f64 not-null
  column i128 member i128 storage i128 not-null
  column i16 member i16 storage i64 holds i16 not-null
  column i32 member i32 storage i64 holds i32 not-null
  column i64 member i64 storage i64 not-null
  column i8 member i8 storage i64 holds i8 not-null
  column id member id storage i64 holds u64 not-null
  column letter member letter storage i64 holds u21 not-null
  column over_zero member over_zero storage i64 holds u16 not-null
  column over_zero_wide member over_zero_wide storage u128 not-null
  column rank member rank storage i64 holds u32 enum open not-null
    value low 9 was (cheap)
    value high 10
  column rights member rights storage i64 holds flags(67) not-null
  column shared member shared storage blob not-null
  column slug member slug storage text not-null
  column stage member stage storage text enum open not-null
    value \"in \"\"review\"\"\"
    value todo was (open, \"new one\")
  column state member state storage i64 holds u32 enum not-null
    value todo 1
    value done 2
  column text member text storage text not-null
  column truth member truth storage bool not-null
  column u128 member u128 storage u128 not-null
  column u16 member u16 storage i64 holds u16 not-null
  column u32 member u32 storage i64 holds u32 not-null
  column u64 member u64 storage i64 holds u64 not-null
  column u8 member u8 storage i64 holds u8 not-null
  column utf8 member utf8 storage text not-null
  key (id)
table shipped_parts
  elements of Shipped member parts list
  column position position storage i64 not-null
  column shipped_id parent id storage i64 holds u64 not-null
  column value value storage blob(2) not-null
  key (shipped_id, position)
  index (value) by (shipped_id)
";
  let set = Tables::builder(Sqlite).with(Table::new(SHIPPED));
  assert_eq!(text(set, NullOrder::Smallest), expected);
}

/// Projects to which nothing leads.
fn project(table: Table<Project>) -> Table<Project> {
  table.lacks(Project::ISSUES).lacks(Project::PLAN)
}

/// The indexes that a text has, each without the blanks before it.
fn indexes(text: &str) -> Vec<&str> {
  let lines = text.lines().map(str::trim_start);
  lines.filter(|line| line.starts_with("index")).collect()
}

/// A view asks for its columns alone: no index stands on one, and none elsewhere because of it.
#[test]
fn a_view_asks_for_no_index() {
  #[derive(cribble::Entity)]
  #[cribble(unguarded, backref(rows = Row::OWNER))]
  struct Owner {
    #[cribble(key)]
    id: i64,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Row {
    #[cribble(key)]
    id: i64,
    #[cribble(ref(owner = Owner))]
    owner_id: i64,
  }

  const OWNERS: Name<Owner> = Name::new("owner");
  const ROWS: Name<Row> = Name::new("row");
  let owners = Table::<Owner>::new;
  let rows = Table::<Row>::new;
  let asks = |owner: Table<Owner>, row: Table<Row>| {
    let set = Tables::builder(Sqlite).with(owner).with(row);
    match indexes(&text(set, NullOrder::Smallest))[..] {
      [] => false,
      ["index (owner_id)"] => true,
      ref all => panic!("{all:?}"),
    }
  };
  // each end of the relation asks for it
  assert!(asks(owners(OWNERS), rows(ROWS)));
  assert!(asks(owners(OWNERS).lacks(Owner::ROWS), rows(ROWS)));
  assert!(asks(owners(OWNERS), rows(ROWS).lacks(Row::OWNER)));
  assert!(asks(Table::view(OWNERS), rows(ROWS)));
  assert!(!asks(Table::view(OWNERS), rows(ROWS).lacks(Row::OWNER)));
  assert!(!asks(owners(OWNERS), Table::view(ROWS)));
}

/// Two tables that only have something in common: what a query looks up is the far side, so there an
/// index is wanted, and no foreign key holds them together before a mapping says so.
#[test]
fn a_join_is_looked_up_on_the_far_side() {
  #[derive(cribble::Entity)]
  #[cribble(unguarded, join(beds = Bed, on(town = place)))]
  struct Guest {
    #[cribble(key)]
    id: i64,
    town: String,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Bed {
    #[cribble(key)]
    id: i64,
    place: String,
  }

  let asks = |guests: Table<Guest>| {
    let beds = Table::new(Name::<Bed>::new("bed"));
    let text = text(
      Tables::builder(Sqlite).with(guests).with(beds),
      NullOrder::Smallest,
    );
    let of = |table| {
      let lines = section(&text, table);
      let asked = lines.lines().filter(|line| {
        let line = line.trim_start();
        line.starts_with("index") || line.starts_with("reference")
      });
      asked.map(str::trim_start).collect::<Vec<_>>().join("; ")
    };
    [of("guest"), of("bed")]
  };
  let guests = || Table::new(Name::<Guest>::new("guest"));
  assert_eq!(asks(guests()), ["", "index (place)"]);
  assert_eq!(asks(guests().unindexed(Guest::BEDS)), ["", ""]);
}

/// Several relations over the same columns are one foreign key, which is enforced if one of them is.
#[test]
fn a_reference_stands_once() {
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Owner {
    #[cribble(key)]
    id: i64,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded, ref(keeper = Owner, by(owner_id)))]
  struct Row {
    #[cribble(key)]
    id: i64,
    #[cribble(ref(owner = Owner))]
    owner_id: i64,
  }

  let references = |rows: Table<Row>| {
    let owners = Table::new(Name::<Owner>::new("owner"));
    let text = text(
      Tables::builder(Sqlite).with(owners).with(rows),
      NullOrder::Smallest,
    );
    let found = text.lines().map(str::trim_start);
    let found = found.filter(|line| line.starts_with("reference"));
    found.collect::<Vec<_>>().join("; ")
  };
  let rows = || Table::new(Name::<Row>::new("row"));
  let to = "reference (owner_id) to owner (id)";
  let enforced = &*format!("{to} enforced");
  let all = [
    references(rows()),
    references(rows().enforced(Row::OWNER)),
    references(rows().enforced(Row::KEEPER)),
    references(rows().enforced(Row::OWNER).enforced(Row::KEEPER)),
  ];
  assert_eq!(all, [to, enforced, enforced, enforced]);
}

/// Where the nulls of an index stand is said exactly where there can be one: by the key itself, else
/// by the member, else by the settings.
#[test]
fn nulls() {
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Row {
    #[cribble(key)]
    id: i64,
    n: i64,
    a: Option<i64>,
    #[cribble(nulls = last)]
    b: Option<i64>,
    cells: Vec<Cell>,
  }

  #[derive(cribble::Composite)]
  struct Cell {
    n: i64,
    a: Option<i64>,
    #[cribble(nulls = last)]
    b: Option<i64>,
  }

  const ROWS: Name<Row> = Name::new("row");
  // the same order of a row and of an element
  let both = |row: [SortKey<Row>; 1], cell: [SortKey<Cell>; 1], nulls| {
    let cells = Elements::new().index(Index::on(Cell::N).by(cell));
    let row = Table::new(ROWS).index(Index::on(Row::N).by(row));
    let set = Tables::builder(Sqlite);
    let of_rows = text(set.with(row), nulls);
    let set = Tables::builder(Sqlite);
    let of_cells = text(
      set.with(Table::new(ROWS).elements(Row::CELLS, cells)),
      nulls,
    );
    let one = |text: &str| {
      let all = indexes(text);
      assert!(all.len() <= 1, "{all:?}");
      let index = all.first().copied().unwrap_or(text);
      index.replace("row_id", "id").replace("Row.cells", "Row")
    };
    let said = one(&of_rows);
    assert_eq!(said, one(&of_cells));
    said
  };
  let line = |key: &str, id| format!("index (n) by ({key}, {id})");
  let owed = "an index goes by Row.a, and has to say whether its nulls come first or last";
  let orders = [
    (NullOrder::Smallest, "first", "last"),
    (NullOrder::Largest, "last", "first"),
    (NullOrder::First, "first", "first"),
    (NullOrder::Last, "last", "last"),
    (NullOrder::Explicit, "", ""),
  ];
  for (nulls, up, down) in orders {
    let asked = both([Row::A.asc()], [Cell::A.asc()], nulls);
    let turned = both([Row::A.desc()], [Cell::A.desc()], nulls);
    if nulls == NullOrder::Explicit {
      assert_eq!((asked.as_str(), turned.as_str()), (owed, owed));
    } else {
      assert_eq!(asked, line(&format!("a nulls {up}"), "id"));
      assert_eq!(turned, line(&format!("a desc nulls {down}"), "id desc"));
    }
    // the member says it, whichever way the order goes
    let asked = both([Row::B.asc()], [Cell::B.asc()], nulls);
    assert_eq!(asked, line("b nulls last", "id"));
    let turned = both([Row::B.desc()], [Cell::B.desc()], nulls);
    assert_eq!(turned, line("b desc nulls last", "id desc"));
    // and the key itself before the member
    let (row, cell) = (Row::B.desc().nulls_first(), Cell::B.desc().nulls_first());
    assert_eq!(
      both([row], [cell], nulls),
      line("b desc nulls first", "id desc")
    );
    let (row, cell) = (Row::A.asc().nulls_last(), Cell::A.asc().nulls_last());
    assert_eq!(both([row], [cell], nulls), line("a nulls last", "id"));
  }

  // where no member says it, their collection does
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Loose {
    #[cribble(key)]
    id: i64,
    #[cribble(nulls = last)]
    cells: Option<Vec<Cell>>,
  }
  let cells = Elements::new().index(Index::on(Cell::N).by([Cell::A.asc()]));
  let loose = Table::new(Name::<Loose>::new("loose")).null_when_empty(Loose::CELLS);
  let set = Tables::builder(Sqlite).with(loose.elements(Loose::CELLS, cells));
  let text = text(set, NullOrder::Explicit);
  assert_eq!(indexes(&text), ["index (n) by (a nulls last, loose_id)"]);
}

/// An index makes another needless exactly where it serves whatever that one does: the rows with one
/// value of each pinned column lie side by side in it, in the other's order or in that turned round.
/// Looked at over every row of three columns.
#[test]
fn needless() {
  #[derive(Clone, Copy, PartialEq)]
  struct By(usize, bool, bool);

  type Cells = [Option<u8>; 3];
  let columns = ["a", "b", "c"];
  let compare = |keys: &[By], one: &Cells, other: &Cells| {
    let each = keys.iter().map(|By(column, descending, first)| {
      let place = |cells: &Cells| (cells[*column].is_none() != *first, cells[*column]);
      let (a, b) = (place(one), place(other));
      let values = if *descending {
        b.1.cmp(&a.1)
      } else {
        a.1.cmp(&b.1)
      };
      // where one of them is null
      a.0.cmp(&b.0).then(values)
    });
    each.fold(Ordering::Equal, Ordering::then)
  };
  let line = |pins: &[usize], keys: &[By]| {
    let pins: Vec<_> = pins.iter().map(|pin| columns[*pin]).collect();
    let key = |By(column, descending, first): &By| {
      let turn = if *descending { " desc" } else { "" };
      format!(
        "{}{turn} nulls {}",
        columns[*column],
        if *first { "first" } else { "last" }
      )
    };
    let keys: Vec<_> = keys.iter().map(key).collect();
    let keys = if keys.is_empty() {
      String::new()
    } else {
      format!(" by ({})", keys.join(", "))
    };
    format!("  index ({}){keys}", pins.join(", "))
  };
  // every index over some of them
  let mut all: Vec<(Vec<usize>, Vec<By>)> = Vec::new();
  let orders: &[&[usize]] = &[
    &[0],
    &[1],
    &[2],
    &[0, 1],
    &[1, 0],
    &[0, 2],
    &[2, 0],
    &[1, 2],
    &[2, 1],
    &[0, 1, 2],
    &[2, 1, 0],
  ];
  for order in orders {
    for pinned in 1..=order.len() {
      let (pins, rest) = order.split_at(pinned);
      for ways in 0..4_usize.pow(rest.len() as u32) {
        let by = |(n, column): (usize, &usize)| {
          let way = ways >> (2 * n);
          By(*column, way & 1 == 1, way & 2 == 2)
        };
        all.push((pins.to_vec(), rest.iter().enumerate().map(by).collect()))
      }
    }
  }
  let cell = |n: usize| [None, Some(0), Some(1)][n % 3];
  // each row twice, and in no order: so an index has what it leaves open
  let mixed = |step: usize| -> Vec<Cells> {
    let rows = (0..54).map(|n| n * step % 54);
    rows.map(|n| [cell(n), cell(n / 3), cell(n / 9)]).collect()
  };
  let mixed = [mixed(5), mixed(11)];
  let is_read_in = |pins: &[usize], has: &[By], wanted: &(Vec<usize>, Vec<By>), rows: &[Cells]| {
    let mut order: Vec<_> = pins.iter().map(|pin| By(*pin, false, true)).collect();
    order.extend(has);
    let mut rows = rows.to_vec();
    rows.sort_by(|one, other| compare(&order, one, other));
    let ends = |turned: bool| {
      let of = |cells: &Cells| -> Vec<_> { wanted.0.iter().map(|pin| cells[*pin]).collect() };
      let runs: Vec<_> = rows.chunk_by(|one, other| of(one) == of(other)).collect();
      let mut values: Vec<_> = runs.iter().map(|run| of(&run[0])).collect();
      values.sort();
      let are_one = values.windows(2).all(|two| two[0] != two[1]);
      are_one
        && runs.iter().all(|run| {
          run.windows(2).all(|two| {
            let order = compare(&wanted.1, &two[0], &two[1]);
            if turned { order.is_ge() } else { order.is_le() }
          })
        })
    };
    ends(false) || ends(true)
  };
  // which of the pinned columns comes first nobody says
  let serves_it = |has: &(Vec<usize>, Vec<By>), wanted: &(Vec<usize>, Vec<By>)| {
    let orders = match has.0[..] {
      [a] => vec![vec![a]],
      [a, b] => vec![vec![a, b], vec![b, a]],
      [a, b, c] => vec![vec![a, b, c], vec![b, c, a], vec![c, a, b], vec![c, b, a]],
      _ => unreachable!(),
    };
    let is_read_in = |pins: &Vec<_>| {
      mixed
        .iter()
        .all(|rows| is_read_in(pins, &has.1, wanted, rows))
    };
    orders.iter().all(is_read_in)
  };
  let mut found = [0; 2];
  for has in &all {
    for wanted in &all {
      let is_right = serves_it(has, wanted);
      let (one, other) = (line(&has.0, &has.1), line(&wanted.0, &wanted.1));
      let is_served = serves(&one, &other, |_| true);
      assert_eq!(is_served, is_right, "{one} for {other}");
      // where each column can be null, a unique in that order serves for the same
      let unique = one.replace("index", "unique");
      let is_served = serves(&unique, &other, |_| true);
      assert_eq!(is_served, is_right, "{unique} for {other}");
      found[usize::from(is_right)] += 1
    }
  }
  assert!(found[0] > 1000 && found[1] > 100, "{found:?}");

  // of one value of a key, or of a unique, there is one row, and it stands in any order
  let key = |line| serves("  key (a, b)", line, |_| false);
  assert!(key("  index (b, a, c)") && key("  index (a, c, b) by (d desc)"));
  assert!(key("  index (a)") && key("  index (a) by (b desc)") && key("  index (a) by (b)"));
  assert!(!key("  index (b)") && !key("  index (a) by (c)") && !key("  index (a) by (b, c)"));
  let unique = |line| serves("  unique (a, b)", line, |_| false);
  assert!(unique("  index (b, a)") && unique("  index (a, b, c) by (d nulls last)"));
  // which column of it comes first nobody says
  assert!(!unique("  index (a)") && !unique("  index (a) by (b)"));
  // unless it says so
  let ordered = |line| serves("  unique (a) by (b)", line, |_| false);
  assert!(ordered("  index (a) by (b desc)") && ordered("  index (b, a) by (c)"));
  assert!(!ordered("  index (b)") && !ordered("  index (a) by (b, c)"));
  // but of one value of a unique there are many rows if a part of it is null
  let may_be_null = |line| {
    let is_b = |name: line::Spelled<'_>| name.chars().eq("b".chars());
    serves("  unique (a, b)", line, is_b)
  };
  assert!(may_be_null("  index (b, a)"));
  assert!(!may_be_null("  index (b, a) by (c)") && !may_be_null("  index (a, b, c)"));
  // where a part of a key can be null, the key does not say where that stands
  assert!(!key("  index (a) by (b nulls first)"));
}

/// Two mappings that ask for the same get it once, and one that asks for less gets nothing more.
#[test]
fn what_nobody_needs_twice() {
  let of = |set| {
    let text = text(set, NullOrder::Smallest);
    let section = section(&text, "project");
    indexes(&section)
      .into_iter()
      .map(String::from)
      .collect::<Vec<_>>()
  };
  let index = Index::on(Project::COLOUR);
  let table = |all: &[Index<Project>]| {
    let table = project(Table::new(PROJECTS));
    let table = all.iter().fold(table, |table, index| table.index(*index));
    Tables::builder(Sqlite)
      .with_instants(Storage::UnixMs)
      .with(table)
  };
  let by_time = index.by([Project::OPENED.desc()]);
  let none: [&str; 0] = [];
  // the key goes on by itself, and is no index of its own
  assert_eq!(of(table(&[index])), ["index (colour) by (id)"]);
  assert_eq!(of(table(&[index, index])), ["index (colour) by (id)"]);
  assert_eq!(of(table(&[Index::on(Project::ID)])), none);
  assert_eq!(
    of(table(&[
      Index::on(Project::NAME).by([Project::OPENED.asc()])
    ])),
    none
  );
  // another order is another index, and the same turned round is none
  let both = [
    "index (colour) by (id)",
    "index (colour) by (opened desc, id desc)",
  ];
  assert_eq!(of(table(&[by_time, index])), both);
  let turned = index.by([Project::OPENED.asc()]);
  let first = ["index (colour) by (opened desc, id desc)"];
  assert_eq!(of(table(&[by_time, turned])), first);
  assert_eq!(of(table(&[turned, by_time])), first);

  // whoever sits somewhere has one seat, and many seats are free
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Seat {
    #[cribble(key)]
    no: i64,
    #[cribble(unique)]
    label: String,
    #[cribble(unique, ref(guest = Project))]
    guest_id: Option<ProjectId>,
  }
  let seats = |index| {
    let seats = Table::new(Name::<Seat>::new("seat"));
    let set = Tables::builder(Sqlite).with_instants(Storage::UnixMs);
    let set = set.with(project(Table::new(PROJECTS)));
    let text = text(set.with(seats.index(index)), NullOrder::Smallest);
    let section = section(&text, "seat");
    indexes(&section)
      .into_iter()
      .map(String::from)
      .collect::<Vec<_>>()
  };
  assert_eq!(seats(Index::on(Seat::LABEL)), none);
  let free = ["index (guest_id) by (no)"];
  assert_eq!(seats(Index::on(Seat::GUEST_ID)), free)
}

/// The elements of a collection in the table of an entity: one table, told from both sides.
#[test]
fn an_entity_as_an_element() {
  /// A row of its own, or a note of an album, or both.
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Slip {
    #[cribble(key)]
    id: i64,
    album: Option<i64>,
    text: Option<String>,
  }

  let notes = Elements::new()
    .table("slip")
    .parent(["album"])
    .position("place")
    .null_when_empty(Album::NOTES.item());
  let albums = Table::new(Name::new("album"));
  let albums = albums.lacks(Album::MARKS).lacks(Album::TRACKS);
  let set = Tables::builder(Sqlite).with(albums.elements(Album::NOTES, notes));
  let set = set.with(Table::new(Name::<Slip>::new("slip")));
  let expected = "\
cribble-schema 1
table album
  entity Album
  column id member id storage i64 not-null
  key (id)
table slip
  entity Slip
  elements of Album member notes list
  column album member album parent id storage i64 null
  column id member id storage i64 not-null
  column place position storage i64 null
  column text member text element text storage text null
  key (id)
  unique (album) by (place nulls first)
";
  assert_eq!(text(set, NullOrder::Smallest), expected);
}

/// What a mapping says beside its columns: what the database has to hold, and what needs no index.
#[test]
fn golden_wants() {
  let boards = |ties, enforced: bool, unindexed: bool| {
    let link = Board::TIES.each(Tie::ISSUE);
    let mut table = Table::new(Name::<Board>::new("board")).elements(Board::TIES, ties);
    if enforced {
      table = table.enforced(link)
    }
    if unindexed {
      table = table.unindexed(link)
    }
    let issues = Table::new(Name::<Issue>::new("issue"));
    let issues = issues
      .presence(Issue::PHONES, "has_phones")
      .null_when_empty(Issue::HOME);
    let issues = issues
      .lacks(Issue::PROJECT)
      .lacks(Issue::WATCHED)
      .lacks(Issue::PLAN);
    let issues = issues.lacks(Issue::HOME.to(Home::OWNER)).lacks(Issue::TIED);
    let set = Tables::builder(Sqlite).with_instants(Storage::UnixMs);
    let text = text(set.with(table).with(issues), NullOrder::Smallest);
    let section = section(&text, "board_ties");
    let wants = section
      .lines()
      .skip_while(|line| !line.starts_with("  key"))
      .skip(1);
    wants.map(String::from).collect::<Vec<_>>()
  };
  let index = "  index (project_id, no)";
  let to = "  reference (project_id, no) to issue (project_id, no)";
  let enforced = format!("{to} enforced");
  assert_eq!(boards(Elements::new(), false, false), [index, to]);
  assert_eq!(boards(Elements::new(), true, false), [index, &enforced]);
  assert_eq!(boards(Elements::new(), true, true), [enforced.as_str()]);
  // its own index serves the relation too
  let own = Index::on(Tie::PROJECT_ID).and(Tie::NO).by([Tie::AT.asc()]);
  let line = "  index (project_id, no) by (at nulls first, board_name)";
  assert_eq!(boards(Elements::new().index(own), false, false), [line, to]);

  // the elements of a set, and by which of them nobody asks
  let tags = |tags| {
    let issues = Table::new(Name::<Issue>::new("issue")).elements(Issue::TAGS, tags);
    let issues = issues
      .presence(Issue::PHONES, "has_phones")
      .null_when_empty(Issue::HOME);
    let issues = issues
      .lacks(Issue::PROJECT)
      .lacks(Issue::WATCHED)
      .lacks(Issue::PLAN);
    let issues = issues.lacks(Issue::HOME.to(Home::OWNER)).lacks(Issue::TIED);
    let set = Tables::builder(Sqlite).with_instants(Storage::UnixMs);
    let text = text(set.with(issues), NullOrder::Smallest);
    indexes(&section(&text, "issue_tags")).len()
  };
  assert_eq!(
    (tags(Elements::new()), tags(Elements::new().unindexed())),
    (1, 0)
  );
}

/// What two entities of one name need, in lines that one of them alone has.
fn parted(one: &str, other: &str) -> Vec<String> {
  let alone = |a: &str, b: &str| {
    let is_alone = |line: &&str| !b.lines().any(|other| other == *line);
    a.lines()
      .filter(is_alone)
      .map(String::from)
      .collect::<Vec<_>>()
  };
  let mut lines = alone(one, other);
  lines.extend(alone(other, one));
  lines
}

fn of_one<E: Entity>(table: impl FnOnce(Table<E>) -> Table<E>) -> String {
  let table = table(Table::new(Name::new("thing")));
  let set = Tables::builder(Sqlite).with_instants(Storage::UnixMs);
  text(set.with(table), NullOrder::Smallest)
}

/// An entity with the members that are given, and what its table needs.
macro_rules! thing {
  ($(#[$of:meta])* {$($member:tt)*}) => {{
    #[derive(cribble::Entity)]
    #[cribble(unguarded)]
    $(#[$of])*
    struct Thing {
      #[cribble(key)]
      id: i64,
      $($member)*
    }
    of_one::<Thing>(|table| table)
  }};
}

/// An enum with those variants, in a member of its own.
macro_rules! listed {
  ($(#[$of:meta])* {$($variant:tt)*}) => {{
    #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
    $(#[$of])*
    enum Kind {
      $($variant)*
    }
    thing!({ x: Kind })
  }};
}

/// A `u64` that uses all its bits has a form with room for each, in a list as well. A table that says
/// another has its way, and the text tells it like every `u64` in an integer.
#[test]
fn a_u64_that_uses_all_its_bits() {
  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(all_bits)]
  struct ContentHash(u64);

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct File {
    #[cribble(key)]
    id: u64,
    #[cribble(all_bits)]
    hash: Option<u64>,
    #[cribble(all_bits)]
    parts: Vec<u64>,
    whole: ContentHash,
  }

  let columns = |set: Builder<Sqlite>, table: Table<File>| {
    let text = text(set.with(table), NullOrder::Smallest);
    let read = text.parse::<Schema>().map(|schema| schema.to_string());
    assert_eq!(read.as_deref(), Ok(text.as_str()));
    let columns = text
      .lines()
      .filter_map(|line| line.strip_prefix("  column "));
    columns.map(String::from).collect::<Vec<_>>()
  };
  let files = || Table::new(Name::<File>::new("file"));
  let set = || Tables::builder(Sqlite);
  let mut expected = [
    "hash member hash storage u64 null",
    "id member id storage i64 holds u64 not-null",
    "whole member whole storage u64 not-null",
    "file_id parent id storage i64 holds u64 not-null",
    "position position storage i64 not-null",
    "value value storage u64 not-null",
  ];
  assert_eq!(columns(set(), files()), expected);
  // the word for the whole set is further away
  let all = set().with_u64s(Storage::I64);
  assert_eq!(columns(all, files()), expected);
  expected[2] = "whole member whole storage i64 holds u64 not-null";
  let files = files().stored(File::WHOLE, Storage::I64);
  assert_eq!(columns(set(), files), expected);

  // a key and what refers to it say it alike, which is told, and which a type does for both
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Piece {
    #[cribble(key)]
    hash: ContentHash,
    #[cribble(ref(before = Piece))]
    before_hash: Option<ContentHash>,
    #[cribble(ref(first = Leaf))]
    leaf: u64,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Leaf {
    #[cribble(key, all_bits)]
    hash: u64,
  }

  let set = |table: fn(Table<Piece>) -> Table<Piece>| {
    let pieces = table(Table::new(Name::new("piece")));
    set()
      .with(pieces)
      .with(Table::new(Name::<Leaf>::new("leaf")))
      .build()
  };
  let told: Vec<_> = set(|table| table)
    .unwrap_err()
    .iter()
    .map(|fault| fault.to_string())
    .collect();
  let apart = "piece: Piece.first compares Piece.leaf, stored as `i64`, with Leaf.hash, stored as \
               `u64`: no two cells would be equal";
  assert_eq!(told, [apart]);
  assert!(set(|table| table.stored(Piece::LEAF, Storage::unsigned(64))).is_ok())
}

/// Whatever a database has to follow is a change of the text, in the line that is about it.
#[test]
fn every_change_shows() {
  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(flags(A = 1, B = 2))]
  struct Few(u8);

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(flags(A = 1, B = 2, C = 4))]
  struct More(u8);

  let x = "  column x ";
  let whole = thing!({ x: i64 });
  let text = thing!({ x: String });
  let closed = listed!({ A, B });
  let numbers =
    listed!(#[cribble(store = number)] { #[cribble(number = 1)] A, #[cribble(number = 2)] B });
  let changes = [
    ("a width", whole.clone(), thing!({ x: i32 }), x),
    ("a sign", whole.clone(), thing!({ x: u64 }), x),
    ("a wider number", whole.clone(), thing!({ x: i128 }), x),
    (
      "all bits",
      thing!({ x: u64 }),
      thing!({ #[cribble(all_bits)] x: u64 }),
      x,
    ),
    ("a null", whole.clone(), thing!({ x: Option<i64> }), x),
    ("a type", whole.clone(), text.clone(), x),
    ("an instant", whole.clone(), thing!({ x: At }), x),
    ("an amount", whole.clone(), thing!({ x: Cents }), x),
    ("a flag more", thing!({ x: Few }), thing!({ x: More }), x),
    (
      "a length",
      text.clone(),
      thing!({ #[cribble(max = 9)] x: String }),
      x,
    ),
    (
      "another length",
      thing!({ #[cribble(max = 8)] x: String }),
      thing!({ #[cribble(max = 9)] x: String }),
      x,
    ),
    ("a new name", whole.clone(), thing!({ y: i64 }), "  column "),
    (
      "an earlier name",
      whole.clone(),
      thing!({ #[cribble(was = "y")] x: i64 }),
      x,
    ),
    (
      "an enum",
      text.clone(),
      closed.clone(),
      "  column x |    value ",
    ),
    (
      "a value more",
      closed.clone(),
      listed!({ A, B, C }),
      "    value ",
    ),
    (
      "a value's name",
      closed.clone(),
      listed!({ A, #[cribble(name = "c")] B }),
      "    value ",
    ),
    (
      "a value's earlier name",
      closed.clone(),
      listed!({ A, #[cribble(was = "c")] B }),
      "    value b",
    ),
    (
      "a value's number",
      numbers.clone(),
      listed!(#[cribble(store = number)] { #[cribble(number = 1)] A, #[cribble(number = 3)] B }),
      "    value b",
    ),
    (
      "a number's name",
      numbers.clone(),
      listed!(#[cribble(store = number)] { #[cribble(number = 1)] A, #[cribble(number = 2)] C }),
      "    value ",
    ),
    (
      "how it is stored",
      closed.clone(),
      numbers.clone(),
      "  column x |    value ",
    ),
    (
      "a unique",
      whole.clone(),
      thing!({ #[cribble(unique)] x: i64 }),
      "  unique (x)",
    ),
    (
      "a revision",
      whole.clone(),
      thing!(#[cribble(revision = 1)] { x: i64 }),
      "  entity Thing",
    ),
    (
      "a type's name",
      whole.clone(),
      thing!(#[cribble(name = "Other")] { x: i64 }),
      "  entity ",
    ),
    (
      "a type's earlier name",
      whole.clone(),
      thing!(#[cribble(was = "Other")] { x: i64 }),
      "  entity Thing",
    ),
    (
      "a list for a set",
      thing!({ x: Vec<i64> }),
      thing!({ x: BTreeSet<i64> }),
      "  elements of |  column position |  key ",
    ),
  ];
  for (what, one, other, lines) in changes {
    assert!(
      one.starts_with(line::VERSION) && other.starts_with(line::VERSION),
      "{one}{other}"
    );
    let parted = parted(&one, &other);
    assert!(!parted.is_empty(), "{what}: nothing tells it");
    let is_known = |line: &String| lines.split('|').any(|begin| line.starts_with(begin));
    assert!(parted.iter().all(is_known), "{what}: {parted:?}");
  }
  // and what a mapping says of a column
  let x = Path::<Thing, i64>::new(1);
  let changes = [
    (
      "a form",
      of_one(|table: Table<Thing>| table.stored(x, Storage::TextNumber)),
      "  column x ",
    ),
    (
      "a column",
      of_one(|table: Table<Thing>| table.column(x, "y")),
      "  column ",
    ),
    (
      "an index",
      of_one(|table: Table<Thing>| table.index(Index::on(x))),
      "  index (x)",
    ),
  ];
  for (what, other, begin) in changes {
    let parted = parted(&whole, &other);
    assert!(
      !parted.is_empty() && parted.iter().all(|line| line.starts_with(begin)),
      "{what}: {parted:?}"
    );
  }
}

/// The same members as in the test above.
#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Thing {
  #[cribble(key)]
  id: i64,
  x: i64,
}

/// What no database has to follow changes nothing.
#[test]
fn silent_changes() {
  let one = listed!({ A, B });
  let renamed = {
    #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
    #[cribble(name = "Sort", was = "Kind")]
    enum Sort {
      B,
      A,
    }
    thing!({ x: Sort })
  };
  assert_eq!(one, renamed);
  // a promise, and a table that is read with care
  let x = Path::<Thing, i64>::new(1);
  let index = Index::on(x);
  let plain = of_one(|table: Table<Thing>| table.index(index));
  let promised = of_one(|table: Table<Thing>| table.index(index.selective()).large());
  assert_eq!(plain, promised);
  // a form that the set gives, and one that the table says
  let given = of_one(|table: Table<Project>| project(table));
  let said = Table::new(Name::new("thing")).stored(Project::OPENED, Storage::UnixMs);
  let said = text(
    Tables::builder(Sqlite).with(project(said)),
    NullOrder::Smallest,
  );
  assert_eq!(given, said);
  // the order in which the tables are added: they stand by the bytes of their names, though to the
  // engine `Z` is a `z`
  let comments = || Table::new(Name::<Comment>::new("comment")).lacks(Comment::ISSUE);
  let things = || Table::new(Name::<Thing>::new("thing"));
  let zones = || Table::new(Name::<Thing>::new("Zone"));
  let (set, turned) = (Tables::builder(Sqlite), Tables::builder(Sqlite));
  let set = set.with(comments()).with(things()).with(zones());
  let turned = turned.with(zones()).with(things()).with(comments());
  let there = text(set, NullOrder::Smallest);
  assert_eq!(there, text(turned, NullOrder::Smallest));
  let tables = there.lines().filter(|line| line.starts_with("table"));
  assert_eq!(
    tables.collect::<Vec<_>>(),
    ["table Zone", "table comment", "table thing"]
  );
}

/// What holds for the text of any set: it is one that cribble reads, and nothing in it makes an index
/// needless.
fn stands(text: &str) {
  let read = text.parse::<Schema>().map(|schema| schema.to_string());
  assert_eq!(read.as_deref(), Ok(text), "{text}");
  assert_eq!(is_right(text), Ok(()), "{text}");
  for table in text.split("\ntable ") {
    let lines: Vec<_> = table.lines().collect();
    let is_nullable = |name: line::Spelled<'_>| {
      let mut columns = lines.iter().map(|line| line::Line::read(line));
      columns.any(
        |line| matches!(line, Ok(line::Line::Column(c)) if c.name() == name && c.is_nullable()),
      )
    };
    for (n, index) in lines.iter().enumerate() {
      let mut others = lines.iter().enumerate().filter(|(other, _)| *other != n);
      let is_needless = |other| serves(other, index, is_nullable) || is_one_unique(other, index);
      let needless = others.find(|(_, other)| is_needless(other));
      assert_eq!(needless, None, "{index}");
    }
  }
}

/// What a mapping says beside its name.
type Say<E> = fn(Table<E>) -> Table<E>;

/// Whatever the mappings say, a set that builds needs a text which is read back, in which no index
/// makes another needless, and which does not tell in what order they were added.
#[test]
fn sound() {
  fn some<E: Entity>(dice: &mut Dice, words: &[Say<E>]) -> Vec<Say<E>> {
    words
      .iter()
      .filter(|_| dice.roll(8) == 0)
      .copied()
      .collect()
  }

  fn with<E: Entity>(name: Name<E>, words: &[Say<E>]) -> Table<E> {
    words.iter().fold(Table::new(name), |table, say| say(table))
  }

  let projects: &[Say<Project>] = &[
    |table| table.column(Project::NAME, "the \"name\""),
    |table| table.values_checked(Project::COLOUR),
    |table| table.stored(Project::OPENED, Storage::UnixNs),
    |table| table.unchecked(Project::OPENED),
    |table| table.lacks(Project::ISSUES),
    |table| table.lacks(Project::NAME),
    |table| table.unindexed(Project::ISSUES),
    |table| table.index(Index::on(Project::COLOUR)),
    |table| table.index(Index::on(Project::COLOUR).by([Project::NAME.desc()])),
  ];
  let issues: &[Say<Issue>] = &[
    |table| table.column(Issue::TITLE, "Seen"),
    |table| table.column(Issue::HOME.then(Home::CITY), "home"),
    |table| table.stored(Issue::HASH, Storage::unsigned(256)),
    |table| table.stored(Issue::BUDGET, Storage::coefficient(2)),
    |table| table.values_checked(Issue::BUDGET),
    |table| table.values_checked(Issue::STATE),
    |table| table.unchecked(Issue::HASH),
    |table| table.lacks(Issue::TITLE),
    |table| table.lacks(Issue::SEEN),
    |table| table.lacks(Issue::PLAN),
    |table| table.lacks(Issue::PARENT),
    |table| table.lacks(Issue::TAGS),
    |table| table.enforced(Issue::PARENT),
    |table| table.enforced(Issue::PROJECT),
    |table| table.enforced(Issue::PLAN),
    |table| table.unindexed(Issue::PARENT),
    |table| table.unindexed(Issue::PARTS),
    |table| table.index(Index::on(Issue::PROJECT_ID)),
    |table| table.index(Index::on(Issue::PROJECT_ID).and(Issue::PARENT_NO)),
    |table| table.index(Index::on(Issue::STATE).by([Issue::SEEN.desc()])),
    |table| table.index(Index::on(Issue::STATE).by([Issue::SEEN.asc(), Issue::TITLE.asc()])),
    |table| table.index(Index::on(Issue::STATE).by([Issue::SEEN.asc().nulls_last()])),
    |table| table.elements(Issue::TAGS, Elements::new().unindexed()),
    |table| {
      let tags = Elements::new().table("a tag").parent(["p", "n"]);
      table.elements(
        Issue::TAGS,
        tags.position("at").column(Issue::TAGS.item(), "it"),
      )
    },
    |table| {
      let phones = Index::on(Phone::NUMBER).by([Phone::KIND.asc()]);
      table.elements(Issue::PHONES, Elements::new().index(phones))
    },
  ];
  let boards: &[Say<Board>] = &[
    |table| table.enforced(Board::TIES.each(Tie::ISSUE)),
    |table| table.unindexed(Board::TIES.each(Tie::ISSUE)),
    |table| {
      let own = Index::on(Tie::PROJECT_ID).and(Tie::NO).by([Tie::AT.desc()]);
      table.elements(Board::TIES, Elements::new().index(own))
    },
    |table| {
      let ties = Elements::new().index(Index::on(Tie::PROJECT_ID));
      table.elements(Board::TIES, ties.stored(Tie::AT, Storage::UnixS))
    },
  ];
  let orders = [
    NullOrder::Smallest,
    NullOrder::Largest,
    NullOrder::First,
    NullOrder::Last,
    NullOrder::Explicit,
  ];
  let (mut dice, mut built) = (Dice(7), 0);
  let all = if cfg!(miri) { 3 } else { 4_000 };
  for _ in 0..all {
    let project = some(&mut dice, projects);
    let (issue, board) = (some(&mut dice, issues), some(&mut dice, boards));
    let nulls = orders[dice.roll(orders.len())];
    let project = || with(PROJECTS, &project);
    let issue = || told(with(ISSUES, &issue));
    let board = || with(BOARDS, &board);
    let set = || Tables::builder(Sqlite).with_instants(Storage::UnixMs);
    let one = set()
      .with(project())
      .with(issue())
      .with(board())
      .with(Table::new(PLANS));
    let other = set()
      .with(Table::new(PLANS))
      .with(board())
      .with(issue())
      .with(project());
    let (one, other) = (text(one, nulls), text(other, nulls));
    if !one.starts_with(line::VERSION) {
      assert!(!other.starts_with(line::VERSION), "{one}");
      continue;
    }
    assert_eq!(one, other);
    built += 1;
    stands(&one)
  }
  assert!(built > all / 10, "{built} of {all}");
}

/// A schema is read back as it was written, whatever its names are, and so it is with the line ends
/// of Windows.
#[test]
fn reads_back() {
  let mut dice = Dice(3);
  for _ in 0..if cfg!(miri) { 5 } else { 5_000 } {
    let text = schema(&mut dice);
    let read = text.parse::<Schema>().map(|schema| schema.to_string());
    assert_eq!(read.as_deref(), Ok(text.as_str()), "{text}");
    let read = text.replace('\n', "\r\n").parse::<Schema>();
    assert_eq!(
      read.map(|schema| schema.to_string()).as_deref(),
      Ok(text.as_str())
    );
    assert_eq!(is_right(&text), Ok(()), "{text}");
  }
}

/// One that was changed by hand, or by a merge, is refused with the number of a line, or it is
/// spelled as cribble would spell it, and names only what is there.
#[test]
fn damaged() {
  let mut dice = Dice(5);
  let texts: Vec<_> = (0..if cfg!(miri) { 2 } else { 200 })
    .map(|_| schema(&mut dice))
    .collect();
  let letters: Vec<char> = "ab_1 0\"(),.\n\r*é\u{7f}-".chars().collect();
  let mut taken = 0;
  for n in 0..if cfg!(miri) { 20 } else { 60_000 } {
    let text = &texts[n % texts.len()];
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    let (from, to) = (dice.roll(lines.len()), dice.roll(lines.len()));
    let damaged = match dice.roll(6) {
      0 => {
        lines.remove(from);
        lines.concat()
      }
      1 => {
        lines.insert(to, lines[from]);
        lines.concat()
      }
      2 => {
        lines.swap(from, to);
        lines.concat()
      }
      what => {
        let mut chars: Vec<char> = text.chars().collect();
        let (at, letter) = (dice.roll(chars.len()), letters[dice.roll(letters.len())]);
        match what {
          3 => chars[at] = letter,
          4 => chars.insert(at, letter),
          _ => drop(chars.remove(at)),
        }
        chars.into_iter().collect()
      }
    };
    match damaged.parse::<Schema>() {
      Ok(schema) => {
        let text = schema.to_string();
        assert_eq!(text, damaged.replace("\r\n", "\n"));
        assert_eq!(is_right(&text), Ok(()), "{text}");
        taken += 1
      }
      Err(why) => {
        let lines = damaged.split_inclusive('\n').count() as u32;
        assert!(
          (1..=lines.max(1)).contains(&why.line()),
          "{why} in {damaged}"
        );
        assert!(!why.reason().is_out_of_memory());
      }
    }
  }
  assert!(cfg!(miri) || taken > 1_000, "{taken}");
}

/// Each line that is refused, with its reason, beside one that is taken.
#[test]
fn what_is_refused() {
  let whole = "\
cribble-schema 1
table a
  entity A
  elements of B member c list
  column i member i parent k storage i64 not-null
  column n member n storage i64 enum null
    value one 1
    value two 2
  column o position storage i64 null
  column s member s storage text max 9 null
  column t member t storage unix-ms null
  key (i)
  unique (s, t)
  index (i) by (t desc nulls last)
  reference (t) to b (c)
view b
  entity B
  column c member c storage text not-null
";
  assert!(whole.parse::<Schema>().is_ok());
  let refused = [
    // the line of the text that is another one, and what is wrong there
    (1, "cribble-schema 2", BadLine::Version),
    (1, "cribble-schema 1 ", BadLine::Version),
    (2, "table a.b.c", BadLine::Word),
    (2, "table 1a", BadLine::Name),
    (2, "table \"a\"", BadLine::Name),
    (2, "table \"\"", BadLine::Name),
    (2, "table \"a b", BadLine::Name),
    (2, "table \"a\u{7}b\"", BadLine::Name),
    (3, "  entity A revision 0", BadLine::Number),
    (3, "  entity A revision 01", BadLine::Number),
    (3, "  entity A revision 4294967296", BadLine::Number),
    (3, "  entity A was ()", BadLine::Name),
    (4, "  elements of B member c bag", BadLine::Word),
    (4, "  elements of B member c was () list", BadLine::Word),
    (4, "  elements of B member c.d was (e) list", BadLine::Word),
    (5, "  column i storage i64 not-null", BadLine::Place),
    (
      5,
      "  column i element k member i storage i64 not-null",
      BadLine::Word,
    ),
    (5, "  column i member i parent k storage i64", BadLine::Word),
    (
      5,
      "  column i member i parent k storage int64 not-null",
      BadLine::Storage,
    ),
    (
      5,
      "  column i member i parent k storage i64 holds i64 not-null",
      BadLine::Storage,
    ),
    (
      5,
      "  column i member i parent k storage u64 holds i64 not-null",
      BadLine::Storage,
    ),
    (
      5,
      "  column i member i parent k storage i64 holds i032 not-null",
      BadLine::Storage,
    ),
    (
      5,
      "  column i member i parent k storage i64 max 9 not-null",
      BadLine::Storage,
    ),
    (
      5,
      "  column i member i parent k storage i64 not-null unchecked",
      BadLine::Storage,
    ),
    (
      5,
      "  column i member i parent k storage i64 not-null values-checked",
      BadLine::Storage,
    ),
    (
      6,
      "  column n member n storage f64 enum null",
      BadLine::Storage,
    ),
    (7, "    value one", BadLine::Number),
    (8, "    value two 1", BadLine::Order),
    (9, "  column o position storage text null", BadLine::Storage),
    (9, "  column o present x storage i64 null", BadLine::Storage),
    (9, "  column m position storage i64 null", BadLine::Order),
    (9, "  column n position storage i64 null", BadLine::Order),
    (
      10,
      "  column s member s storage text max 09 null",
      BadLine::Number,
    ),
    (
      10,
      "  column s member s storage blob length 9 null",
      BadLine::Storage,
    ),
    (
      5,
      "  column i member i parent k storage i64 holds flags(9223372036854775808) not-null",
      BadLine::Storage,
    ),
    (
      10,
      "  column s member s storage blob(16) max 4 null",
      BadLine::Storage,
    ),
    (12, "  key (i, i)", BadLine::Order),
    (12, "  key (x)", BadLine::Unlisted),
    (12, "  key ()", BadLine::Name),
    (12, "  key (i,s)", BadLine::Word),
    (13, "  key (i)", BadLine::Order),
    (13, "  unique (s) by (t)", BadLine::Word),
    (13, "  unique (s) by (s nulls first)", BadLine::Order),
    (14, "  index (i) by (t desc)", BadLine::Word),
    (14, "  index (t) by (i nulls first)", BadLine::Word),
    (14, "  index (i) by (i)", BadLine::Order),
    (14, "  index (i) by ()", BadLine::Name),
    (14, "  unique (a)", BadLine::Order),
    (15, "  reference (t) to b", BadLine::Word),
    (15, "  reference (t) to b (c, d)", BadLine::Word),
    (15, "  reference (x) to b (c)", BadLine::Unlisted),
    (15, "  reference (t, t) to a (i, n)", BadLine::Order),
    (15, "  reference (s, t) to a (i, i)", BadLine::Order),
    // what it names is looked for in all of the text
    (15, "  reference (t) to b (t)", BadLine::Unlisted),
    (15, "  reference (t) to c (c)", BadLine::Unlisted),
    (15, "  reference (t) to a.b (c)", BadLine::Unlisted),
    (15, "  something (x)", BadLine::Word),
    (15, "   reference (t) to b (c)", BadLine::Word),
    (15, "", BadLine::Word),
    (16, "view a", BadLine::Order),
    (17, "  key (c)", BadLine::Place),
    (
      18,
      "  column c member c storage text max 9 not-null values-checked",
      BadLine::Place,
    ),
    (
      18,
      "  column c member c storage bool not-null unchecked",
      BadLine::Place,
    ),
  ];
  let with = |number: usize, line: &str| {
    let lines = whole.lines().enumerate();
    let lines = lines.map(|(n, old)| if n + 1 == number { line } else { old });
    lines.map(|line| format!("{line}\n")).collect::<String>()
  };
  for (number, line, reason) in refused {
    let why = with(number, line).parse::<Schema>().unwrap_err();
    assert_eq!(why, BadSchema::new(number as u32, reason), "{line}: {why}");
  }
  // a length that the names of an enum say as well is told at the column, though they stand behind
  for (form, reason) in [
    ("max 4 enum", Some(BadLine::Number)),
    ("max 3 enum", None),
    ("length 4 enum", None),
    ("max 4 enum open", None),
  ] {
    let line = format!("  column s member s storage text {form} null\n    value a\n    value four");
    let read = with(10, &line).parse::<Schema>().map(|_| ());
    let expected = reason.map_or(Ok(()), |reason| Err(BadSchema::new(10, reason)));
    assert_eq!(read, expected, "{form}")
  }
  for (number, line) in [
    (
      5,
      "  column i member i parent k storage i64 holds flags(9223372036854775807) not-null",
    ),
    (10, "  column s member s storage blob max 9 null"),
    (13, "  unique (s) by (t desc nulls first)"),
    (15, "  reference (s, t) to a (i, n)"),
  ] {
    assert!(with(number, line).parse::<Schema>().is_ok(), "{line}")
  }
  // distinct second entity, elements, or key lines are refused even when lexicographically greater
  let single_only = [
    (
      "cribble-schema 1\ntable a\n  entity A\n  entity B\n  column a member a storage i64 not-null\n  key (a)\n",
      4,
      BadLine::Order,
    ),
    (
      "cribble-schema 1\ntable a\n  elements of B member c list\n  elements of C member d set\n  column a element a storage i64 not-null\n  key (a)\n",
      4,
      BadLine::Order,
    ),
    (
      "cribble-schema 1\ntable a\n  entity A\n  column a member a storage i64 not-null\n  column b member b storage i64 not-null\n  key (a)\n  key (b)\n",
      7,
      BadLine::Order,
    ),
    // column roles must match the section's entity/elements headers
    (
      "cribble-schema 1\ntable a\n  elements of B member c list\n  column a member a storage i64 not-null\n  key (a)\n",
      4,
      BadLine::Place,
    ),
    (
      "cribble-schema 1\ntable a\n  elements of B member c list\n  column a present a storage bool not-null\n  key (a)\n",
      4,
      BadLine::Place,
    ),
    (
      "cribble-schema 1\ntable a\n  entity A\n  column a element a storage i64 not-null\n  key (a)\n",
      4,
      BadLine::Place,
    ),
    (
      "cribble-schema 1\ntable a\n  entity A\n  column a parent a storage i64 not-null\n  key (a)\n",
      4,
      BadLine::Place,
    ),
    (
      "cribble-schema 1\ntable a\n  entity A\n  column a value storage i64 not-null\n  key (a)\n",
      4,
      BadLine::Place,
    ),
  ];
  for (text, line, reason) in single_only {
    let why = text.parse::<Schema>().unwrap_err();
    assert_eq!(why, BadSchema::new(line, reason), "{text}: {why}");
  }
  // some are wrong for a line behind them, and are told there
  let refused = [
    (2, "table c", 16, BadLine::Order),
    // enforced and not, they would be one
    (
      15,
      "  reference (t) to b (c)\n  reference (t) to b (c) enforced",
      16,
      BadLine::Order,
    ),
    (4, "  elements of B member c set", 9, BadLine::Place),
    (
      5,
      "  column i member i parent k storage i64 null",
      12,
      BadLine::Place,
    ),
    (6, "  column n member n storage i64 null", 7, BadLine::Place),
    (
      6,
      "  column n member n storage text enum null",
      7,
      BadLine::Number,
    ),
    (7, "    value one 3", 8, BadLine::Order),
    (12, "  unique (s, t)", 13, BadLine::Order),
  ];
  for (number, line, told, reason) in refused {
    let why = with(number, line).parse::<Schema>().unwrap_err();
    assert_eq!(why, BadSchema::new(told, reason), "{line}: {why}");
  }
  // what a table lacks is told at its own line, and a text that breaks off at its last
  let without = |begin: &str| {
    let lines = whole.lines().filter(|line| !line.starts_with(begin));
    let text = lines.map(|line| format!("{line}\n")).collect::<String>();
    text.parse::<Schema>().map(|_| ()).unwrap_err()
  };
  assert_eq!(without("  key"), BadSchema::new(2, BadLine::Cut));
  assert_eq!(without("  column c"), BadSchema::new(16, BadLine::Cut));
  let cut = whole.trim_end().parse::<Schema>().map(|_| ()).unwrap_err();
  assert_eq!(cut, BadSchema::new(18, BadLine::Cut));
  let nothing = "".parse::<Schema>().map(|_| ()).unwrap_err();
  assert_eq!(nothing, BadSchema::new(1, BadLine::Version));
  // a schema without a table is one
  assert!("cribble-schema 1\n".parse::<Schema>().is_ok());
}

/// Where memory is refused there is no schema, no check statements, and none that lacks a line.
#[test]
fn memory() {
  let written = whole_or_out_of_memory(|alloc| text(all(alloc), NullOrder::Smallest));
  let whole = text(all(Global), NullOrder::Smallest);
  let read = whole_or_out_of_memory(|alloc| match Schema::read_in(&whole, alloc) {
    Ok(schema) => schema.to_string(),
    Err(why) => why.to_string(),
  });
  let rich = "\
cribble-schema 1
table item
  entity Item
  column code member code storage text max 40 not-null values-checked
  column id member id storage i64 not-null
  column seen member seen storage unix-ms null
  column wide member wide storage decimal(76,18) null
  key (id)
  index (seen) by (id)
  reference (id) to item (id) enforced
view shown
  entity Item
  column id member id storage i64 not-null
";
  let checked = whole_or_out_of_memory(|alloc| {
    let schema = match Schema::read_in(rich, alloc) {
      Ok(schema) => schema,
      Err(why) => return why.to_string(),
    };
    match schema.check_text(Sqlite) {
      Ok(checks) => checks.iter().collect::<Vec<_>>().join("\n;\n"),
      Err(why) => why.to_string(),
    }
  });
  assert!(
    written > 50 && read > 10 && checked > 20,
    "{written}, {read}, and {checked}"
  );
}

/// When a table and a view share a collection's elements table, the elements table stays a `table`
/// with its key, indexes, and checks regardless of registration order.
#[test]
fn table_beats_view_for_shared_elements() {
  const OPEN_BOARDS: Name<Board> = Name::new("open_board");
  let base = || {
    let ties = Elements::new()
      .unchecked(Tie::AT)
      .index(Index::on(Tie::PROJECT_ID));
    Table::new(BOARDS)
      .lacks(Board::TIES.each(Tie::ISSUE))
      .elements(Board::TIES, ties)
  };
  let view = || Table::view(OPEN_BOARDS).like(BOARDS);
  let first = text(
    Tables::builder(Sqlite)
      .with_instants(Storage::UnixMs)
      .with(base())
      .with(view()),
    NullOrder::Smallest,
  );
  let second = text(
    Tables::builder(Sqlite)
      .with_instants(Storage::UnixMs)
      .with(view())
      .with(base()),
    NullOrder::Smallest,
  );
  assert_eq!(first, second);
  stands(&first);
  let ties = section(&first, "board_ties");
  assert!(ties.starts_with("table board_ties\n"), "{ties}");
  assert!(
    ties.contains("  column at element at storage unix-ms null unchecked\n"),
    "{ties}"
  );
  assert!(ties.contains("  key (board_name, position)\n"), "{ties}");
  assert!(
    ties.contains("  index (project_id) by (board_name)\n"),
    "{ties}"
  );
}

/// `Builder::unchecked` emits `unchecked` on every form-checked column of tables, and never on
/// views or on forms that have no check of their own.
#[test]
fn builder_unchecked_in_schema() {
  let base = || {
    Tables::builder(Sqlite)
      .with_instants(Storage::UnixMs)
      .unchecked()
      .with(project(Table::new(PROJECTS)))
      .with(project(Table::view(Name::new("seen_project"))).like(PROJECTS))
  };
  let s = text(base(), NullOrder::Smallest);
  stands(&s);
  let proj = section(&s, "project");
  assert!(
    proj.contains("  column opened member opened storage unix-ms not-null unchecked\n"),
    "{proj}"
  );
  assert!(
    proj.contains("  column name member name storage text max 80 not-null\n"),
    "{proj}"
  );
  let view = section(&s, "seen_project");
  assert!(!view.contains("unchecked"), "{view}");
}

/// Implicit parent and position keys of elements lodged in an entity's table follow
/// `Settings::null_order()` and key direction.
#[test]
fn lodged_elements_follow_null_order() {
  #[derive(Clone, cribble::Composite)]
  struct Note {
    text: Option<String>,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Book {
    #[cribble(key)]
    id: i64,
    notes: Vec<Note>,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Slip {
    #[cribble(key)]
    id: i64,
    book: Option<i64>,
    place: Option<i64>,
    text: Option<String>,
  }

  let make = |nulls| {
    let notes = Elements::new()
      .table("slip")
      .parent(["book"])
      .position("place")
      .index(Index::on(Note::TEXT).by([Note::TEXT.desc().nulls_first()]));
    let books = Table::new(Name::<Book>::new("book")).elements(Book::NOTES, notes);
    let set = Tables::builder(Sqlite)
      .with(books)
      .with(Table::new(Name::<Slip>::new("slip")));
    let s = text(set, nulls);
    stands(&s);
    section(&s, "slip")
  };

  for (nulls, place_nulls, book_nulls) in [
    (NullOrder::Smallest, "first", "last"),
    (NullOrder::Largest, "last", "first"),
    (NullOrder::First, "first", "first"),
    (NullOrder::Last, "last", "last"),
    (NullOrder::Explicit, "first", "first"),
  ] {
    let slip = make(nulls);
    assert!(
      slip.contains(&format!("  unique (book) by (place nulls {place_nulls})\n")),
      "{nulls:?}:\n{slip}"
    );
    assert!(
      slip.contains(&format!(
        "  index (text) by (book desc nulls {book_nulls})\n"
      )),
      "{nulls:?}:\n{slip}"
    );
  }
}

/// When two sides of a shared table spell the table or a column in different ASCII case, the schema
/// keeps one canonical spelling (independent of registration order) and round-trips through
/// `Schema::from_str`.
#[test]
fn shared_table_case_folding_is_canonical() {
  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Owner {
    #[cribble(key)]
    id: i64,
    items: Vec<Entry>,
  }

  #[derive(Clone, cribble::Composite)]
  struct Entry {
    #[cribble(ref(owner = Owner))]
    owner_id: i64,
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Row {
    #[cribble(key)]
    id: i64,
    owner_id: i64,
    parent: Option<i64>,
    place: Option<i64>,
  }

  let owners = || {
    let items = Elements::new()
      .table("ROW")
      .parent(["PARENT"])
      .position("PLACE")
      .column(Entry::OWNER_ID, "OWNER_ID");
    Table::new(Name::<Owner>::new("owner")).elements(Owner::ITEMS, items)
  };
  let rows = || Table::new(Name::<Row>::new("row"));
  let a = text(
    Tables::builder(Sqlite).with(owners()).with(rows()),
    NullOrder::Smallest,
  );
  let b = text(
    Tables::builder(Sqlite).with(rows()).with(owners()),
    NullOrder::Smallest,
  );
  assert_eq!(a, b);
  stands(&a);
  let row = section(&a, "row");
  assert!(
    row.contains("  reference (owner_id) to owner (id)\n"),
    "{row}"
  );

  // two tables sharing a collection's elements table with different ASCII case
  let b1 = || {
    let ties = Elements::new().table("Ties").column(Tie::NO, "NO");
    Table::new(BOARDS)
      .lacks(Board::TIES.each(Tie::ISSUE))
      .elements(Board::TIES, ties)
  };
  let b2 = || {
    let ties = Elements::new().table("ties").column(Tie::NO, "no");
    Table::new(Name::<Board>::new("old_board"))
      .lacks(Board::TIES.each(Tie::ISSUE))
      .elements(Board::TIES, ties)
  };
  let first = text(
    Tables::builder(Sqlite)
      .with_instants(Storage::UnixMs)
      .with(b1())
      .with(b2()),
    NullOrder::Smallest,
  );
  let second = text(
    Tables::builder(Sqlite)
      .with_instants(Storage::UnixMs)
      .with(b2())
      .with(b1()),
    NullOrder::Smallest,
  );
  assert_eq!(first, second);
  stands(&first);
}
