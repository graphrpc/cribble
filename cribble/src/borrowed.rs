//! Operands that are only borrowed, and take no memory to be passed.
use crate::{
  Blob, Borrows, Cell, Composite, EnumMeta, Filter, Holds, Kind, Length, Members, Octets, Path,
  Ranged, Row, Scalar, Unstorable, Whole,
  guard::ReachedFrom,
  path::NullState,
  shape::{Compared, Facts, Shape},
};
use core::{marker::PhantomData, ops::Range};
use packvec::{InlineSize, Utf8Bytes};
use std::{alloc::Allocator, boxed::Box, rc::Rc, string::String, vec::Vec};

#[cfg(test)]
mod tests;

/// A text stands for itself, whatever it lies in, and so do bytes. Where they have one length, an
/// array of that length alone does: others would find nothing, and in silence.
macro_rules! as_it_stands {
  ($($(#[$attr:meta])* $v:ty [$($of:tt)*] => $codec:ty as $lent:ty $(, $n:ident of them)?;)*) => { $(
    $(#[$attr])*
    impl<$($of)*> Borrows<$v> for $codec {
      fn lower_borrowed(v: &$v) -> &$lent {
        const {
          assert!(
            !Self::LENGTH.is_exact() $(|| matches!(Self::LENGTH.most(), Some(n) if n as usize == $n))?,
            "bytes of one length are borrowed from an array of that length alone"
          )
        }
        v
      }

      fn storable_borrowed(_: &$v) -> Result<(), Unstorable> {
        Ok(())
      }
    }
  )* };
}

as_it_stands! {
  str [] => String as str;
  String [] => String as str;
  Utf8Bytes<B> [B: Allocator] => String as str;
  str [A: Allocator] => Utf8Bytes<A> as str;
  String [A: Allocator] => Utf8Bytes<A> as str;
  Utf8Bytes<B> [A: Allocator, B: Allocator] => Utf8Bytes<A> as str;
  str [] => &str as str;
  String [] => &str as str;
  Utf8Bytes<B> [B: Allocator] => &str as str;
  [u8] [T: Octets] => Blob<T> as [u8];
  [u8; N] [T: Octets, const N: usize] => Blob<T> as [u8], N of them;
  Vec<u8, B> [T: Octets, B: Allocator] => Blob<T> as [u8];
  Box<[u8], B> [T: Octets, B: Allocator] => Blob<T> as [u8];
  #[allow(
    clippy::disallowed_types,
    reason = "borrows through a caller-owned pointer without allocating"
  )]
  Rc<[u8]> [T: Octets] => Blob<T> as [u8];
  #[cfg(target_has_atomic = "ptr")]
  #[allow(
    clippy::disallowed_types,
    reason = "borrows through a caller-owned pointer without allocating"
  )]
  std::sync::Arc<[u8]> [T: Octets] => Blob<T> as [u8];
  packvec::Vec<u8, N, B> [T: Octets, N: InlineSize, B: Allocator] => Blob<T> as [u8];
}

/// A reference stands for what the value behind it stands for.
macro_rules! by_reference {
  ($($codec:ty [$($of:tt)*];)*) => { $(
    impl<$($of)* V: ?Sized> Borrows<&V> for $codec
    where
      Self: Borrows<V>,
    {
      fn lower_borrowed<'v>(v: &'v &V) -> <Self::Kind as Kind>::Ref<'v> {
        <Self as Borrows<V>>::lower_borrowed(v)
      }

      fn storable_borrowed(v: &&V) -> Result<(), Unstorable> {
        <Self as Borrows<V>>::storable_borrowed(v)
      }
    }
  )* };
}

by_reference! {
  String [];
  Utf8Bytes<A> [A: Allocator,];
  &str [];
  Blob<T> [T: Octets,];
}

/// What stands at a path whose operands are only borrowed: [`Path::borrowed`] makes it.
pub struct Borrowed<'t, S, V: ?Sized>(PhantomData<fn() -> (S, &'t V)>);

impl<'t, K: Borrows<V>, V: ?Sized> Scalar for Borrowed<'t, K, V> {
  type Value = &'t V;
  type Kind = K::Kind;
  type Ops = K::Ops;
  const HOLDS: Holds = K::HOLDS;
  const LENGTH: Length = K::LENGTH;
  const ENUM: Option<&'static EnumMeta> = K::ENUM;

  fn lower<'v>(v: &'v &'t V) -> <K::Kind as Kind>::Ref<'v> {
    K::lower_borrowed(v)
  }

  fn storable(v: &&'t V) -> Result<(), Unstorable> {
    K::storable_borrowed(v)
  }
}

/// A composite borrows any row of it.
impl<C: Composite, V: Row<Of = C>> Shape for Borrowed<'_, Whole<C>, V> {
  type Core = Self;
  type About = C;
  type Null = <Whole<C> as Shape>::Null;
  type Guarding = C::Guarding;
  type Borrowed<'u, W: ?Sized + 'u> = Borrowed<'u, Whole<C>, W>;
  const FACTS: Facts = <Whole<C> as Shape>::FACTS;
}

impl<'t, C: Composite, V: Row<Of = C>> Compared for Borrowed<'t, Whole<C>, V> {
  type Operand = &'t V;
  type Ops = C::Ops;

  fn as_cell<'v>(v: &'v &'t V) -> Cell<'v> {
    Cell::Row(*v)
  }

  /// Its members are asked one by one, as those of a whole composite are.
  fn without_form(_: &&'t V) -> Option<Unstorable> {
    None
  }
}

/// The ends of a stretch are borrowed as its points are.
impl<'t, R, C, V, N, A> Path<R, Borrowed<'t, Whole<C>, V>, N, A>
where
  R: Members,
  C: Ranged<Point: Borrows<V>, Guarding: ReachedFrom<R::Guarding>>,
  V: ?Sized,
  N: NullState,
  A: Allocator + Clone,
{
  /// They share an instant.
  pub fn overlaps(self, with: Range<&'t V>) -> Filter<R, A> {
    self.overlapping::<C, Borrowed<'t, C::Point, V>>(&with)
  }

  /// It has all of that range in it.
  pub fn encloses(self, other: Range<&'t V>) -> Filter<R, A> {
    self.enclosing::<C, Borrowed<'t, C::Point, V>>(&other)
  }

  /// That range has all of it.
  pub fn enclosed_by(self, other: Range<&'t V>) -> Filter<R, A> {
    self.enclosed::<C, Borrowed<'t, C::Point, V>>(&other)
  }
}

impl<R, S: Shape, N, A> Path<R, S, N, A> {
  /// The same path, whose operators take operands that are only borrowed:
  /// `Issue::TITLE.within(&arena).borrowed().eq("a text of any length")`. A scalar takes what it
  /// [`Borrows`]; a list what an element takes,
  /// `Issue::TAGS.within(&arena).borrowed().has("a tag of any length")`; and a composite any row of
  /// it that gives all its members, or what its points take where it is a stretch.
  pub fn borrowed<'t, V: ?Sized + 't>(self) -> Path<R, S::Borrowed<'t, V>, N, A> {
    Path::over_in(self.at(), self.into_alloc())
  }
}
