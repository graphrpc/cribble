use core::{fmt, marker::PhantomData};
use cribble::{Path, RawSortKey, Scalar, SortKey, Steps, path::Stored};
use vitrina::View;

/// The most members that an index pins, and the most keys of its order.
const MOST: usize = 8;

/// An index of a table: members that a query holds to one value each, and then an order.
///
/// ```
/// use cribble::Entity;
/// use cribble_sql::Index;
///
/// #[derive(Entity)]
/// #[cribble(unguarded)]
/// struct Issue {
///   #[cribble(key)]
///   id: i64,
///   project_id: i64,
///   opened: i64,
/// }
///
/// # let _ =
/// Index::on(Issue::PROJECT_ID).by([Issue::OPENED.desc()])
/// # ;
/// ```
///
/// An order goes on by the entity's key, as the order of a page does, so that no two rows are level.
/// It is not said here: it is added.
pub struct Index<E> {
  raw: RawIndex,
  of: PhantomData<fn() -> E>,
}

/// An index without its entity.
#[derive(Clone, Copy, Debug, View)]
#[view(view = none, skip(get))]
pub struct RawIndex {
  pins: [Steps; MOST],
  pinned: u8,
  keys: [Option<RawSortKey>; MOST],
  sorted: u8,
  /// Whether few rows have one value.
  #[view(get(rename = is_selective, const))]
  selective: bool,
  /// Whether it says more than there is room for.
  #[view(get(rename = is_long, const, vis = pub(crate)))]
  long: bool,
}

impl RawIndex {
  /// The members that are held to one value.
  pub fn pins(&self) -> &[Steps] {
    &self.pins[..self.pinned.into()]
  }

  /// The order behind them, without what the key adds.
  pub fn keys(&self) -> impl Iterator<Item = RawSortKey> {
    self.keys.iter().take(self.sorted.into()).flatten().copied()
  }

  /// Each member that it names.
  pub(crate) fn members(&self) -> impl Iterator<Item = Steps> {
    let keys = self.keys().map(|key| key.at());
    self.pins().iter().copied().chain(keys)
  }
}

impl<E> Index<E> {
  /// An index that begins with that member.
  pub const fn on<K: Scalar, N: Stored>(member: Path<E, K, N>) -> Self {
    let raw = RawIndex {
      pins: [Steps::NONE; MOST],
      pinned: 0,
      keys: [None; MOST],
      sorted: 0,
      selective: false,
      long: false,
    };
    Self {
      raw,
      of: PhantomData,
    }
    .and(member)
  }

  /// And then with that one. At most eight are pinned.
  #[must_use]
  pub const fn and<K: Scalar, N: Stored>(mut self, member: Path<E, K, N>) -> Self {
    let raw = &mut self.raw;
    if (raw.pinned as usize) < MOST {
      raw.pins[raw.pinned as usize] = member.steps();
      raw.pinned += 1
    } else {
      raw.long = true
    }
    self
  }

  /// With this order behind them, of at most eight keys, without those that the entity's key adds:
  /// `[Issue::OPENED.desc()]`. A key that no query may have is a fault of the set, such as one with a
  /// client's null.
  #[must_use]
  pub fn by(mut self, order: impl IntoIterator<Item: Into<SortKey<E>>>) -> Self {
    for key in order {
      let raw = &mut self.raw;
      let Some(place) = raw.keys.get_mut(usize::from(raw.sorted)) else {
        raw.long = true;
        break;
      };
      *place = Some(key.into().raw());
      raw.sorted += 1
    }
    self
  }

  /// Few rows have one value of the members that are pinned: a promise to whoever prints a query.
  #[must_use]
  pub const fn selective(mut self) -> Self {
    self.raw.selective = true;
    self
  }

  pub(crate) const fn raw(&self) -> &RawIndex {
    &self.raw
  }
}

impl<E> Clone for Index<E> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<E> Copy for Index<E> {}

impl<E> fmt::Debug for Index<E> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Index")
      .field("on", &self.raw.pins())
      .field("by", &&self.raw.keys[..self.raw.sorted.into()])
      .field("selective", &self.raw.selective)
      .finish()
  }
}
