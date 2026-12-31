//! What a service sets once.
use crate::Limits;
use cribble_model::NullPlace;
use vitrina::View;

#[cfg(test)]
mod tests;

/// Where a null sorts when neither the sort key nor the member says so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum NullOrder {
  /// Below every value: first ascending, last descending. One index serves both directions.
  #[default]
  Smallest,
  /// Above every value.
  Largest,
  /// First, in both directions.
  First,
  /// Last, in both directions.
  Last,
  /// Nowhere: a sort by what may be null has to say it. The member says it for every order, the key
  /// for its own, and a client where the member leaves it to clients.
  ///
  /// A member beyond a reference is null in a row whose reference leads to none, even one that is
  /// never null in a row of its own. Of such a one the key alone can say it, and so the service does,
  /// for what its clients sort by too: `Issue::PROJECT.then(Project::NAME).asc().nulls_last()`.
  Explicit,
}

impl NullOrder {
  /// Where nulls stand in an order that rises, and in one that falls. `None`: each key says it.
  #[doc(hidden)]
  pub const fn places(self) -> Option<[NullPlace; 2]> {
    match self {
      Self::Smallest => Some([NullPlace::First, NullPlace::Last]),
      Self::Largest => Some([NullPlace::Last, NullPlace::First]),
      Self::First => Some([NullPlace::First; 2]),
      Self::Last => Some([NullPlace::Last; 2]),
      Self::Explicit => None,
    }
  }
}

/// What a service sets once, for its gate and for its wanted schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(
  new(
    const,
    doc = "The limits for a client, [`NullOrder::Smallest`], and 50 rows in a page."
  ),
  default,
  get(const),
  with(const)
)]
pub struct Settings {
  /// How much a client may ask.
  #[view(default(value = Limits::untrusted()))]
  limits: Limits,
  /// Where a null sorts when neither the sort key nor the member says so.
  #[view(default(value = NullOrder::Smallest))]
  null_order: NullOrder,
  /// How many rows a page has where nobody asked a size.
  #[view(default(value = 50))]
  page_size: u32,
}
