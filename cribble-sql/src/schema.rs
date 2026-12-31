//! What a set of mappings needs of a database, as a text that lasts.
use crate::{Dialect, Tables};
use core::{fmt, str::FromStr};
use cribble::{FieldPath, OutOfMemory, Rejection, Settings};
use packvec::Utf8BytesMut;
use std::alloc::{Allocator, Global};
use vitrina::View;

pub(crate) mod line;
mod read;
#[cfg(test)]
mod tests;
mod write;

/// The tables, columns, keys and indexes that a set of mappings needs of its database.
///
/// It is a text, and nothing else: write it down beside the code, and a change of a type or of a
/// mapping that a database has to follow is a change of that file.
///
/// ```
/// use cribble::{Entity, Settings};
/// use cribble_sql::{Name, Schema, Sqlite, Table, Tables};
///
/// #[derive(Entity)]
/// #[cribble(unguarded)]
/// struct Issue {
///   #[cribble(key)]
///   no: u32,
///   #[cribble(max = 200, was = "headline")]
///   title: String,
///   closed: Option<i64>,
/// }
///
/// const ISSUES: Name<Issue> = Name::new("issue");
///
/// let tables = Tables::builder(Sqlite).with(Table::new(ISSUES)).build()?;
/// let schema = tables.needs(&Settings::new())?;
///
/// assert_eq!(
///   schema.to_string(),
///   "\
/// cribble-schema 1
/// table issue
///   entity Issue
///   column closed member closed storage i64 null
///   column no member no storage i64 holds u32 not-null
///   column title member title was (headline) storage text max 200 not-null
///   key (no)
/// "
/// );
/// assert!(schema.to_string().parse::<Schema>()? == schema);
/// # Ok::<(), Box<dyn core::error::Error>>(())
/// ```
///
/// # What it says
///
/// Beneath each `table`, and each `view`, stands what its rows are and what its columns hold. Of a
/// view nothing more is wanted.
///
/// | Line | It says |
/// |---|---|
/// | `entity` | whose rows lie there; the `revision` that their type states |
/// | `elements of … member …` | which collection's elements lie there, and whether it is a `list` or a `set` |
/// | `column` | what the column holds, how its cells lie, and whether it can be null |
/// | `value` | a value of the enum in the column above, with its number where that is stored |
/// | `key`, `unique` | columns of which no two rows have the same; those of the key are never null |
/// | `index` | the columns that a query holds to one value each, and the order in which it reads behind them; none that the key, a `unique` or another index makes needless |
/// | `unique … by …` | both in one: what tells the elements of one parent apart where they lie among the rows of an entity, and the order in which they are read |
/// | `reference` | columns that name a row of another table, and whether the database has to hold it to that |
///
/// A column holds a `member` of the entity or says whether one is `present`; for the elements it holds
/// an `element`, the `parent`'s key, the `position` in a list, or the `value` that is the whole
/// element. Behind that stand:
///
/// - `was (…)`: earlier names. Of a member inside another they stand for each step: `was (address).()`.
/// - `storage` and the word of its [`Storage`](crate::Storage).
/// - `holds u32`, `holds decimal(18,2)`, `holds flags(7)`: what the type holds, where the form does not
///   say it.
/// - `max 200` or `length 26`: how many bytes a value has at most, or each of them.
/// - `enum`, whose values follow, or `enum open`, which may hold others too.
/// - `null` or `not-null`.
/// - `unchecked`: no check that names the form is wanted, though the form has one.
/// - `values-checked`: a check of the values is.
///
/// # What it is good for
///
/// - **One set has one text.** Lines stand in the order of their letters, whatever the order in which
///   the tables were added. A name stands in quotes only if it has to.
/// - **What is read is spelled as cribble spells it,** in its words, names, quotes and numbers and in
///   the order of its lines, but for their ends, which may be those of Windows. Each name in it leads
///   to a column or a table that is there. Whether a set of mappings could ask for it is not judged:
///   a text that somebody wrote by hand can want something odd.
/// - What nothing on disk tells is not in it: the Rust name of an enum, [`Table::large`], a promise
///   that an index is selective.
/// - A later cribble writes the same for a service that uses nothing new, and an older one refuses a
///   word that it does not know. The number in the first line rises only if an old text would come to
///   mean something else.
///
/// [`Table::large`]: crate::Table::large
pub struct Schema<A: Allocator = Global> {
  text: Utf8BytesMut<A>,
}

impl<A: Allocator> PartialEq for Schema<A> {
  fn eq(&self, other: &Self) -> bool {
    self.text.as_str() == other.text.as_str()
  }
}

impl<A: Allocator> Eq for Schema<A> {}

impl<A: Allocator> fmt::Display for Schema<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.text.as_str())
  }
}

impl<A: Allocator> fmt::Debug for Schema<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    fmt::Display::fmt(self, f)
  }
}

impl<A: Allocator + Clone> Schema<A> {
  /// Reads a schema that was written down, into the memory of `alloc`. With the default allocator
  /// `text.parse()` does.
  pub fn read_in(text: &str, alloc: A) -> Result<Self, BadSchema> {
    read::read(text, alloc).map(|text| Self { text })
  }
}

impl FromStr for Schema {
  type Err = BadSchema;

  fn from_str(text: &str) -> Result<Self, BadSchema> {
    Self::read_in(text, Global)
  }
}

impl<D: Dialect, A: Allocator + Clone> Tables<D, A> {
  /// What these mappings need of a database. The settings are those of the service's gate: they say
  /// where nulls stand in an order, and an index is of use only if it has them there.
  pub fn needs(&self, settings: &Settings) -> Result<Schema<A>, NeedsError> {
    write::write(self.set(), settings).map(|text| Schema { text })
  }
}

/// Why a set of mappings has no schema.
#[derive(Clone, Copy, Debug, PartialEq, View)]
#[view(view = copy, unwrap, try_unwrap)]
#[non_exhaustive]
pub enum NeedsError {
  /// An index goes by this member, which can be null, and nothing says where its nulls stand: neither
  /// the index nor the member, and the settings are
  /// [`NullOrder::Explicit`](cribble::NullOrder::Explicit).
  Nulls(FieldPath),
  /// The order of an index is refused for another reason. That is a [`Fault`](crate::Fault) of a set,
  /// told as it is built, so none that was built has such an index.
  Refused(Rejection),
  /// There was no memory for it.
  OutOfMemory,
}

impl From<OutOfMemory> for NeedsError {
  fn from(_: OutOfMemory) -> Self {
    Self::OutOfMemory
  }
}

impl fmt::Display for NeedsError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Nulls(field) => write!(
        f,
        "an index goes by {field}, and has to say whether its nulls come first or last"
      ),
      Self::Refused(why) => write!(f, "the order of an index is refused: {why}"),
      Self::OutOfMemory => OutOfMemory.fmt(f),
    }
  }
}

impl core::error::Error for NeedsError {}

/// The first line of a text for which it is no schema, and why. What a line says of others is looked at
/// behind all the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy, new(const, vis = pub(crate)), get(by = copy, const))]
pub struct BadSchema {
  /// The number of the line, from 1.
  line: u32,
  /// What is wrong with it.
  reason: BadLine,
}

/// What is wrong with a line of a schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum BadLine {
  /// The first line is not `cribble-schema 1`.
  Version,
  /// A word that no such line has, or one that is missing. A later cribble may know it.
  Word,
  /// A name that is none, or one with quotes that it does not need, or without those that it does.
  Name,
  /// A form that there is not, or one that is not for what the column holds. A later cribble may know
  /// it.
  Storage,
  /// A number that is written otherwise, is too large, or is there or missing against the rule.
  Number,
  /// It says something that is not said there: an index of a view, a value beneath a column without
  /// an enum, a place among the elements of a set, a key over a column that can be null.
  Place,
  /// It belongs before the last one, or says the same.
  Order,
  /// It names a column that the table does not have, or a table that the schema does not have.
  Unlisted,
  /// The text ends in the middle of this line, or this table lacks its columns, its key or what lies
  /// there.
  Cut,
  /// There was no memory for it.
  OutOfMemory,
}

impl fmt::Display for BadSchema {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(f, "line {}: {}", self.line, self.reason)
  }
}

impl fmt::Display for BadLine {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Version => "a schema begins with `cribble-schema 1`, or a later cribble wrote it",
      Self::Word => "a word is wrong or missing, or is a word of a later cribble",
      Self::Name => "a name is missing, or stands in quotes against the rule",
      Self::Storage => "no such form for this column, or a word of a later cribble",
      Self::Number => "a number is wrong, or is there or missing against the rule",
      Self::Place => "this is not said here",
      Self::Order => "this is said already, or belongs before the last line",
      Self::Unlisted => "there is no such column, or no such table",
      Self::Cut => {
        "the line has no end, or the table lacks its columns, its key or what lies there"
      }
      Self::OutOfMemory => return OutOfMemory.fmt(f),
    })
  }
}

impl core::error::Error for BadSchema {}
