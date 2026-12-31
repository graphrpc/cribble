//! Bytes as one value, whatever holds them.
use crate::{BadKind, BadValue, KindName, Length, LiftIn, Scalar, ValueRef, kind, ops};
use core::marker::PhantomData;
#[cfg(any(feature = "std", feature = "alloc"))]
use {
  crate::OutOfMemory,
  packvec::{Bytes, InlineSize, TryReserveError},
  std::{alloc::Allocator, boxed::Box, rc::Rc, vec::Vec},
};

#[cfg(test)]
mod tests;

macro_rules! blob {
  ($($default:tt)*) => {
    /// Bytes as one value, in the type that a row keeps them in: packvec's [`Bytes`], a `Vec<u8>`, an
    /// array. `#[cribble(bytes)]` puts it where a type would be a list of numbers by itself.
    ///
    /// An array has one length, and so has its column.
    ///
    /// [`Bytes`]: packvec::Bytes
    pub struct Blob<T $($default)*>(PhantomData<fn() -> T>);
  };
}

#[cfg(any(feature = "std", feature = "alloc"))]
blob!(= Bytes);
#[cfg(not(any(feature = "std", feature = "alloc")))]
blob!();

impl<T: Octets> Scalar for Blob<T> {
  type Value = T;
  type Kind = kind::Bytes;
  type Ops = ops::Ordered;
  const LENGTH: Length = T::LENGTH;

  fn lower(v: &T) -> &[u8] {
    v.octets()
  }
}

impl<A, T: OctetsIn<A>> LiftIn<A> for Blob<T> {
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<T, BadValue> {
    let ValueRef::Bytes(v) = v else {
      return Err(BadValue::Kind(BadKind::new(KindName::Bytes, v.kind())));
    };
    T::from_octets_in(v, alloc)
  }
}

/// A type whose value a [`Blob`] reads as bytes in one piece.
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot be read as bytes",
  note = "`bytes` stands on an array, a `Vec` or a boxed slice of `u8`, and on packvec's `Bytes`",
  note = "each layer around it takes a word: `nullable(bytes)`, `list(bytes)`, `set(bytes)`",
  note = "for another type write a codec, a type of your own that implements `Scalar`, and name it: `#[cribble(as = Codec)]`"
)]
pub trait Octets {
  /// How many they can be.
  const LENGTH: Length = Length::UNSTATED;

  /// Lends them.
  fn octets(&self) -> &[u8];
}

/// The way back: a value of the same bytes, made in the memory of `A`.
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot be made of bytes in the memory of `{A}`",
  note = "a `Vec<u8>` lives on the heap alone: elsewhere bytes are `packvec::Bytes<{A}>` or a `Vec<u8, {A}>`"
)]
pub trait OctetsIn<A>: Octets + Sized {
  /// Takes these bytes. A length that it does not hold is [`BadValue::Range`].
  fn from_octets_in(v: &[u8], alloc: &A) -> Result<Self, BadValue>;
}

impl<const N: usize> Octets for [u8; N] {
  const LENGTH: Length = {
    assert!(N <= u32::MAX as usize, "a value has at most 2^32 - 1 bytes");
    Length::exactly(N as u32)
  };

  fn octets(&self) -> &[u8] {
    self
  }
}

impl<A, const N: usize> OctetsIn<A> for [u8; N] {
  fn from_octets_in(v: &[u8], _: &A) -> Result<Self, BadValue> {
    v.try_into().map_err(|_| BadValue::Range)
  }
}

impl Octets for [u8] {
  fn octets(&self) -> &[u8] {
    self
  }
}

macro_rules! pointers {
  ($($(#[$attr:meta])* [$($g:tt)*] $t:ty;)*) => { $(
    $(#[$attr])*
    impl<$($g)*> Octets for $t {
      const LENGTH: Length = T::LENGTH;

      fn octets(&self) -> &[u8] {
        T::octets(self)
      }
    }
  )* };
}

pointers! {
  [T: Octets + ?Sized] &T;
  #[cfg(any(feature = "std", feature = "alloc"))]
  [T: Octets + ?Sized, A: Allocator] Box<T, A>;
  #[cfg(any(feature = "std", feature = "alloc"))]
  #[allow(
    clippy::disallowed_types,
    reason = "borrows through a caller-owned pointer without allocating"
  )]
  [T: Octets + ?Sized] Rc<T>;
  #[cfg(all(any(feature = "std", feature = "alloc"), target_has_atomic = "ptr"))]
  #[allow(
    clippy::disallowed_types,
    reason = "borrows through a caller-owned pointer without allocating"
  )]
  [T: Octets + ?Sized] std::sync::Arc<T>;
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<A: Allocator> Octets for Vec<u8, A> {
  fn octets(&self) -> &[u8] {
    self
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<A: Allocator + Clone> OctetsIn<A> for Vec<u8, A> {
  fn from_octets_in(v: &[u8], alloc: &A) -> Result<Self, BadValue> {
    let mut out = Self::new_in(alloc.clone());
    out.try_reserve_exact(v.len()).map_err(|_| OutOfMemory)?;
    out.extend_from_slice(v);
    Ok(out)
  }
}

/// What was asked for is what was taken, so the vector gives nothing back on its way into the box.
#[cfg(any(feature = "std", feature = "alloc"))]
impl<A: Allocator + Clone> OctetsIn<A> for Box<[u8], A> {
  fn from_octets_in(v: &[u8], alloc: &A) -> Result<Self, BadValue> {
    Vec::from_octets_in(v, alloc).map(Vec::into_boxed_slice)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<N: InlineSize, A: Allocator> Octets for packvec::Vec<u8, N, A> {
  fn octets(&self) -> &[u8] {
    self.as_slice()
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<N: InlineSize, A: Allocator + Clone> OctetsIn<A> for packvec::Vec<u8, N, A> {
  /// On a target without pointer-wide atomics packvec keeps no more than lies in the handle, of
  /// [`Bytes`] 30 bytes where a pointer has 64 bits and 14 where it has 32, unless its feature
  /// `extra-platforms` is on. Longer ones are [`BadValue::Range`] there, though nothing is wrong
  /// with them. A `Vec<u8>` has no such limit.
  fn from_octets_in(v: &[u8], alloc: &A) -> Result<Self, BadValue> {
    kept(Self::try_copy_from_slice_in(v, alloc.clone()))
  }
}

/// packvec refuses what a target cannot share, and what the memory has no room for.
#[cfg(any(feature = "std", feature = "alloc"))]
pub(crate) fn kept<T>(v: Result<T, TryReserveError>) -> Result<T, BadValue> {
  v.map_err(|why| match why {
    TryReserveError::Bounded(_) => BadValue::Range,
    _ => BadValue::OutOfMemory,
  })
}
