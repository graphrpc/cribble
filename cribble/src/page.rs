//! One page of a list: how many rows, from which end, and beyond which row; and the rows that came of
//! it.
use crate::{Gate, Limit, Limits, Rejection, rejection::PagingRejection};
use core::fmt;
use packvec::Utf8BytesMut;
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

#[cfg(test)]
mod tests;

/// A page of a list: how many rows, from which end, and beyond which row. The server's own code makes
/// one by [`first`](Self::first) and [`last`](Self::last), and [`Gate::read_page`] of what a client
/// asks.
///
/// It lends its token. A request keeps a copy of its own.
///
/// ```
/// # use cribble::{Request, Take};
/// # fn pages<E: Clone>(list: Request<E>, end: &str, start: &str) -> [Request<E>; 3] {
/// let first = list.clone().take(Take::first(20));
/// // with the token of a page's last row, and with that of its first
/// let next = list.clone().take(Take::first(20).after(end));
/// let back = list.take(Take::last(20).before(start));
/// # [first, next, back]
/// # }
/// ```
#[derive(Clone, Copy, Default, View)]
pub struct Take<'t> {
  /// Whether it is the last rows that are asked for.
  #[view(get(rename = is_last, const))]
  last: bool,
  /// How many rows, if somebody said so.
  #[view(option, get(by = copy, const), with(const, vis = pub(crate)), skip(ref, ref_mut))]
  size: Option<u32>,
  /// The token of the row beyond which they are: after it, or before it if they are the last.
  #[view(get(by = copy, const, vis = pub(crate)), with(const, vis = pub(crate)))]
  token: Option<&'t str>,
}

impl<'t> Take<'t> {
  /// The first rows. Go on by [`after`](TakeFirst::after).
  pub const fn first(size: u32) -> TakeFirst<'t> {
    TakeFirst {
      size: Some(size),
      token: None,
    }
  }

  /// The last rows, in the order's own direction. Go back by [`before`](TakeLast::before).
  pub const fn last(size: u32) -> TakeLast<'t> {
    TakeLast {
      size: Some(size),
      token: None,
    }
  }

  /// The same without its token.
  pub(crate) const fn bare(self) -> Take<'static> {
    Take {
      last: self.last,
      size: self.size,
      token: None,
    }
  }
}

/// It shows no token: one holds a row's values.
impl fmt::Debug for Take<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Take")
      .field("last", &self.last)
      .field("size", &self.size)
      .field("token", &self.token.is_some())
      .finish()
  }
}

/// The first rows, or those after a row: [`Take::first`] makes it.
#[derive(Clone, Copy, Default, View)]
#[view(view = none, skip(get))]
pub struct TakeFirst<'t> {
  size: Option<u32>,
  /// The rows after the one with this token.
  #[view(option, with(rename = after, const), skip(ref, ref_mut))]
  token: Option<&'t str>,
}

/// The last rows, or those before a row: [`Take::last`] makes it.
#[derive(Clone, Copy, Default, View)]
#[view(view = none, skip(get))]
pub struct TakeLast<'t> {
  size: Option<u32>,
  /// The rows before the one with this token.
  #[view(option, with(rename = before, const), skip(ref, ref_mut))]
  token: Option<&'t str>,
}

macro_rules! ways {
  ($($T:ident $last:literal)*) => { $(
    impl<'t> From<$T<'t>> for Take<'t> {
      fn from(way: $T<'t>) -> Self {
        Self {
          last: $last,
          size: way.size,
          token: way.token,
        }
      }
    }

    impl fmt::Debug for $T<'_> {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Take::from(*self).fmt(f)
      }
    }
  )* };
}

ways! { TakeFirst false TakeLast true }

/// What a client says of a page: the `first` rows, `after` a token; or the `last` ones, `before` a
/// token. [`Gate::read_page`] makes a page of it, if it is one.
///
/// `T` is the text of a token, such as a `String` or a `&str`. Like an [`input`](crate::input) it is
/// filled by the names of its fields: each has a `with_` and a `set_`.
///
/// ```
/// use cribble::{Gate, Paging, Settings};
///
/// let settings = Settings::new();
/// let gate = Gate::untrusted(&settings);
/// let page = Paging::<&str>::new().with_first(Some(20));
/// assert_eq!(gate.read_page(&page)?.size(), Some(20));
/// // the first rows are before nothing
/// assert!(gate.read_page(&page.with_before(Some("a token"))).is_err());
/// # Ok::<(), cribble::Rejection>(())
/// ```
#[derive(Clone, Copy, View)]
#[view(
  new(
    const,
    doc = "With nothing said: the first rows, as many as the service has set."
  ),
  default,
  get(const),
  with,
  set
)]
pub struct Paging<T> {
  /// How many rows from the start.
  #[view(default(value = None))]
  first: Option<i32>,
  /// The token of the row after which they start.
  #[view(get(by = as_ref), default(value = None))]
  after: Option<T>,
  /// How many rows up to the end.
  #[view(default(value = None))]
  last: Option<i32>,
  /// The token of the row before which they end.
  #[view(get(by = as_ref), default(value = None))]
  before: Option<T>,
}

/// It shows no token: one holds a row's values.
impl<T> fmt::Debug for Paging<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Paging")
      .field("first", &self.first)
      .field("after", &self.after.is_some())
      .field("last", &self.last)
      .field("before", &self.before.is_some())
      .finish()
  }
}

impl Gate<'_> {
  /// The page that a client asks for. Two sizes, two tokens, and a size with a token of the other
  /// way are refused by name; so is a size that is no page, and what passes a limit.
  pub fn read_page<'t, T: AsRef<str>>(&self, page: &'t Paging<T>) -> Result<Take<'t>, Rejection> {
    let (first, last) = (page.first, page.last);
    let (after, before) = (page.after.as_ref(), page.before.as_ref());
    let crossed = match (first, after, last, before) {
      (Some(_), _, Some(_), _) => Some("`first` and `last` go opposite ways"),
      (_, Some(_), _, Some(_)) => Some("`after` and `before` go opposite ways"),
      (Some(_), _, _, Some(_)) => Some("`first` goes with `after`"),
      (_, Some(_), Some(_), _) => Some("`last` goes with `before`"),
      _ => None,
    };
    if let Some(why) = crossed {
      return Err(Rejection::Paging(PagingRejection::new(why)));
    }
    let limits = self.limits();
    let token = after.or(before).map(AsRef::as_ref);
    limits.hold(Limit::Token, token.map_or(0, str::len))?;
    // a size below zero has room for no row either
    let size = first.or(last).map(|n| u32::try_from(n).unwrap_or(0));
    size.map_or(Ok(()), |n| limits.hold_page(n))?;
    Ok(Take {
      last: last.is_some() || before.is_some(),
      size,
      token,
    })
  }
}

impl Limits {
  /// How many rows a page may have. None at all would hide from whoever made it so, the service too,
  /// why the answer is empty.
  pub(crate) fn hold_page(&self, size: u32) -> Result<(), Rejection> {
    if size == 0 {
      let why = PagingRejection::new("it has room for no row");
      return Err(Rejection::Paging(why));
    }
    self.hold(Limit::PageSize, size as usize)
  }
}

/// The place of a row in an order, as a text for a client: with it a page begins after that row, or
/// ends before it.
///
/// It lies in the memory of the query.
#[derive(View)]
#[view(view = none, skip(get), new(const, vis = pub(crate)))]
pub struct PageToken<A: Allocator = Global> {
  /// Its text.
  #[view(into)]
  text: Utf8BytesMut<A>,
}

impl<A: Allocator> PageToken<A> {
  /// Its text: letters, digits, `-` and `_`.
  pub fn as_str(&self) -> &str {
    &self.text
  }
}

impl<A: Allocator> AsRef<str> for PageToken<A> {
  fn as_ref(&self) -> &str {
    self.as_str()
  }
}

impl<A: Allocator> fmt::Display for PageToken<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// It does not show its text, which holds a row's values: [`as_str`](PageToken::as_str) gives it.
impl<A: Allocator> fmt::Debug for PageToken<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("PageToken(..)")
  }
}

/// Whether there are more rows on one side of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(view = copy)]
pub enum More {
  /// There are none.
  No,
  /// There are some.
  Yes,
  /// Nobody has looked: the page began at a token, and this is the side from which it came.
  Perhaps,
}

/// A page of a list, in the order's own direction whichever way it was reached.
#[derive(Debug, View)]
#[view(new(const, vis = pub(crate)))]
pub struct Page<T, A: Allocator = Global> {
  /// The rows.
  // pinned: through `Viewable`, `Page::items` as a function would ask for rows that live for ever
  #[view(get(type = &[T], fn = Vec::as_slice), into)]
  items: Vec<T, A>,
  /// The token of the first row: the page before this one ends before it.
  #[view(get(by = as_ref))]
  start: Option<PageToken<A>>,
  /// The token of the last row: the page after this one begins after it.
  #[view(get(by = as_ref))]
  end: Option<PageToken<A>>,
  /// Whether there are rows before the first.
  #[view(get(const))]
  before: More,
  /// Whether there are rows after the last.
  #[view(get(const))]
  after: More,
}
