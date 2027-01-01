use crate::sealed::Sealed;
#[cfg(any(feature = "std", feature = "alloc"))]
use crate::{Storage, sqlite};
#[cfg(any(feature = "std", feature = "alloc"))]
use core::cmp::Ordering;
use core::fmt;
#[cfg(any(feature = "std", feature = "alloc"))]
use cribble::{Op, Reason};
use vitrina::View;

/// The database that a text is written for.
pub trait Dialect: Sealed + Copy + Default + fmt::Debug + 'static {
  #[doc(hidden)]
  const ENGINE: Engine;
}

/// SQLite, from 3.46.1 on, but for 3.51.0 and 3.51.1, which answer some questions with `EXISTS`
/// wrongly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Sqlite;

impl Sealed for Sqlite {}

impl Dialect for Sqlite {
  const ENGINE: Engine = Engine::Sqlite;
}

/// A dialect as a value, for what is compiled once.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum Engine {
  /// [`Sqlite`](struct@Sqlite).
  Sqlite,
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl Engine {
  /// How two names stand to one another, and whether they are one. SQLite reads `A` to `Z` as `a` to
  /// `z`, in quotes too, and tells any two other letters apart.
  pub(crate) fn order(self, a: &str, b: &str) -> Ordering {
    fn folded(name: &str) -> impl Iterator<Item = u8> {
      name.bytes().map(|b| b.to_ascii_lowercase())
    }

    match self {
      Self::Sqlite => folded(a).cmp(folded(b)),
    }
  }

  /// The same of two parts of a database. The one that SQLite opens first is called `main`.
  pub(crate) fn order_parts(self, a: Option<&str>, b: Option<&str>) -> Ordering {
    match self {
      Self::Sqlite => self.order(a.unwrap_or("main"), b.unwrap_or("main")),
    }
  }

  /// The same of two tables, each by its part and its name there.
  pub(crate) fn order_tables(self, a: (Option<&str>, &str), b: (Option<&str>, &str)) -> Ordering {
    let parts = self.order_parts(a.0, b.0);
    parts.then_with(|| self.order(a.1, b.1))
  }

  /// Whether it does that with a column of this form exactly as cribble does it in memory.
  pub(crate) fn answers(self, form: Storage, op: Op) -> Result<(), Reason> {
    match self {
      Self::Sqlite => sqlite::answers(form, op),
    }
  }
}
