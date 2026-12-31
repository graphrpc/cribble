//! How a field's type says which shape it has, and how a row lends it.
//!
//! What a derive writes stands on this module, so nothing in it may go or change its meaning as
//! long as there are items that an older `cribble-codegen` wrote. Nobody else names it.
use crate::{
  Blob, Cell, List, ListKind, Nullable, Path, Scalar, Set, Shape,
  kind::Kind,
  path::{Never, NullState},
};
pub use vitrina::Nested;
use vitrina::layer;
#[cfg(any(feature = "std", feature = "alloc"))]
use {
  crate::{
    Compared, Composite, Entity, Link, Many, Members, One, Row, Whole, guard::ReachedFrom,
    ops::HasEq, path::Stored,
  },
  packvec::InlineSize,
  std::{alloc::Allocator, boxed::Box, collections::BTreeSet, rc::Rc, string::String, vec::Vec},
};

#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod tests;

/// What a field of a row is by its type alone: the shape to which a path to it leads.
///
/// | The field's type | Its shape |
/// |---|---|
/// | a [`Scalar`] of its own: a number, a `String`, a type with `#[derive(cribble::Scalar)]` | itself |
/// | a type with `#[derive(cribble::Composite)]`, or a `Box` of one | `Whole` of it |
/// | `Option<F>` | that of `F`, and it can be null |
/// | `Vec<F>`, `[F; N]`, `Box<[F]>`, packvec's `Vec<F>` | [`List`] of that of `F` |
/// | packvec's `Vec<u8>`, which is its `Bytes` | [`Blob`]: bytes are one value |
/// | `BTreeSet<F>`, `HashSet<F>` | [`Set`] of that of `F` |
/// | `Rc<F>`, `Arc<F>` | that of `F` |
/// | `Box<str>`, `Rc<str>`, `Arc<str>` | `String` |
///
/// A collection of collections has no shape, and an `Option` in an `Option` has none.
///
/// A `Vec<u8>` of std's is a list of numbers by its type, and `#[cribble(bytes)]` makes it one value.
/// A member of a type that is not here takes a word for each layer, `#[cribble(nullable(as = Codec))]`.
///
/// `#[derive(cribble::Composite)]` implements it, and so does cribble for every scalar. No type
/// implements it by hand: where a row holds a composite that is written by hand, the member takes a
/// word, `#[cribble(as = Whole<Money>)]`.
#[diagnostic::on_unimplemented(
  message = "`{Self}` does not say how a row lends it",
  label = "cribble knows no shape for this type",
  note = "a type of your own derives `cribble::Scalar` if it is one value, and `cribble::Composite` if it has members",
  note = "for a type of another crate name the type that speaks for it, `#[cribble(as = Codec)]`, inside a word for each layer: `nullable(..)`, `list(..)`, `set(..)`",
  note = "`#[cribble(skip)]` leaves a field out: there are no operators on a map, on a collection of collections, or on a null in a null"
)]
pub trait Field {
  /// Its shape.
  type Shape: Shape;

  /// The way in which [`Read`] lends it.
  #[doc(hidden)]
  type How;

  /// What packvec's vector of it is.
  #[doc(hidden)]
  type Packed: Packed;
}

/// What packvec's vector `V` of fields of one type is, whose shape is `S` and whose way is `H`.
pub trait Packed {
  /// Its shape.
  type Shape<V, S>;

  /// The way in which it is read.
  type How<H>;
}

/// A list of them.
#[derive(Debug)]
pub enum Apart {}

impl Packed for Apart {
  type Shape<V, S> = List<S>;
  type How<H> = In<H>;
}

/// One value: that of `u8` is packvec's `Bytes`.
#[derive(Debug)]
pub enum Joined {}

impl Packed for Joined {
  type Shape<V, S> = Blob<V>;
  type How<H> = Here;
}

/// What an element's shape is. The compiler names it where a field is a collection of collections.
pub trait NoCollection: Shape {}

impl<K: Scalar> NoCollection for K {}
impl<S: NoCollection + Shape<Null = Never>> NoCollection for Nullable<S> {}
#[cfg(any(feature = "std", feature = "alloc"))]
impl<C: Composite> NoCollection for Whole<C> {}

/// The value itself: a scalar's, or a composite.
#[derive(Debug)]
pub enum Here {}

/// Text in one piece, `str`, which is no value by itself.
#[derive(Debug)]
pub enum Run {}

/// One layer further in, by a layer that has a word.
#[derive(Debug)]
pub struct In<H>(H);

/// One layer further in, through a pointer: it has no word.
#[derive(Debug)]
pub struct Through<H>(H);

/// A field, or a layer of one, lent as the shape `S`. `How` keeps two ways to the same shape apart
/// for the compiler, which finds the one that fits.
#[diagnostic::on_unimplemented(
  message = "the words say `{S}`, and the field, or this layer of it, is `{Self}`",
  label = "the words do not fit this type",
  note = "one word for each layer, from the outside in: `nullable(..)` for an `Option`, `list(..)`, `set(..)`, and at the end `as = Codec` or `bytes`",
  note = "`Box`, `Rc` and `Arc` take no word"
)]
pub trait Read<S, How> {
  /// What stands there. It has no receiver: `x.cell()` would look through a pointer by itself.
  fn cell(this: &Self) -> Cell<'_>;

  /// What [`Row::each`](crate::Row::each) does with it.
  fn each(_: &Self, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

impl<V, K: Scalar<Value = V>> Read<K, Here> for V {
  fn cell(this: &Self) -> Cell<'_> {
    Cell::Value(K::lower(this).into())
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<V: Row<Of = C>, C> Read<Whole<C>, Here> for V {
  fn cell(this: &Self) -> Cell<'_> {
    Cell::Row(this)
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl Read<String, Run> for str {
  fn cell(this: &Self) -> Cell<'_> {
    Cell::Value(this.into())
  }
}

/// The only value inside, if there is one.
fn inside<F: Nested + ?Sized>(this: &F) -> Option<&F::Inside> {
  let mut one = None;
  Nested::visit(this, &mut |v| {
    one = Some(v);
    true
  });
  one
}

impl<F, S, H> Read<Nullable<S>, In<H>> for F
where
  F: Nested<Kind = layer::Nullable, Inside: Read<S, H>> + ?Sized,
{
  fn cell(this: &Self) -> Cell<'_> {
    inside(this).map_or(Cell::Null, Read::cell)
  }

  fn each(this: &Self, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    inside(this).and_then(|v| Read::each(v, f))
  }
}

impl<F, S, H> Read<S, Through<H>> for F
where
  F: Nested<Kind = layer::Pointer, Inside: Read<S, H>> + ?Sized,
{
  fn cell(this: &Self) -> Cell<'_> {
    inside(this).map_or(Cell::Null, Read::cell)
  }

  fn each(this: &Self, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    inside(this).and_then(|v| Read::each(v, f))
  }
}

macro_rules! collections {
  ($($shape:ident $kind:ident;)*) => { $(
    impl<F, S, H> Read<$shape<S>, In<H>> for F
    where
      F: Nested<Kind = layer::$kind, Inside: Read<S, H>> + ?Sized,
    {
      fn cell(_: &Self) -> Cell<'_> {
        Cell::List
      }

      fn each(this: &Self, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
        Some(Nested::visit(this, &mut |v| f(Read::cell(v))))
      }
    }
  )* };
}

collections! {
  List List;
  Set Set;
}

impl<K: Scalar<Value = K>> Field for K {
  type Shape = K;
  type How = Here;
  type Packed = <K::Kind as Kind>::Packed;
}

macro_rules! fields {
  ($($(#[$attr:meta])* [$($g:tt)*] $t:ty => $shape:ty, $how:ty $(, where [$($bounds:tt)*])?;)*) => { $(
    $(#[$attr])*
    impl<$($g)*> Field for $t $(where $($bounds)*)? {
      type Shape = $shape;
      type How = $how;
      type Packed = Apart;
    }
  )* };
}

fields! {
  [F: Field] Option<F> => Nullable<F::Shape>, In<F::How>, where [F::Shape: Shape<Null = Never>];
  [F: Field] [F] => List<F::Shape>, In<F::How>, where [F::Shape: NoCollection];
  [F: Field, const N: usize] [F; N] => List<F::Shape>, In<F::How>, where [F::Shape: NoCollection];
}

// No `Box<F>`: another crate may make a scalar of a box of its own type, so the two could meet.
#[cfg(any(feature = "std", feature = "alloc"))]
fields! {
  [F: Field, A: Allocator] Vec<F, A> => List<F::Shape>, In<F::How>, where [F::Shape: NoCollection];
  [F: Field, A: Allocator] Box<[F], A> => List<F::Shape>, Through<In<F::How>>,
    where [F::Shape: NoCollection];
  [F: Field, N: InlineSize, A: Allocator] packvec::Vec<F, N, A> =>
    <F::Packed as Packed>::Shape<Self, F::Shape>,
    <F::Packed as Packed>::How<F::How>,
    where [F::Shape: NoCollection, <F::Packed as Packed>::Shape<Self, F::Shape>: Shape];
  #[allow(
    clippy::disallowed_types,
    reason = "describes a caller-owned set without allocating"
  )]
  [F: Field] BTreeSet<F> => Set<F::Shape>, In<F::How>, where [F::Shape: NoCollection];
  #[allow(
    clippy::disallowed_types,
    reason = "describes a caller-owned pointer without allocating"
  )]
  [F: Field + ?Sized] Rc<F> => F::Shape, Through<F::How>;
  #[cfg(target_has_atomic = "ptr")]
  #[allow(
    clippy::disallowed_types,
    reason = "describes a caller-owned pointer without allocating"
  )]
  [F: Field + ?Sized] std::sync::Arc<F> => F::Shape, Through<F::How>;
  [] str => String, Run;
  [A: Allocator] Box<str, A> => String, Through<Run>;
}

#[cfg(feature = "std")]
fields! {
  #[allow(
    clippy::disallowed_types,
    reason = "describes a caller-owned set without allocating"
  )]
  [F: Field, S] std::collections::HashSet<F, S> => Set<F::Shape>, In<F::How>,
    where [F::Shape: NoCollection];
}

/// Refuses a layer in `as`: a list or a null in it would have the path's shape, and the row would lend
/// no such thing.
pub const fn leaf<S: Shape>() {
  assert!(
    matches!(S::FACTS.list(), ListKind::No) && !<S::Null as NullState>::NULLABLE,
    "`as` names what speaks for one value: a codec, or `Whole` of a composite. A layer has a word of its own: `nullable(as = ..)`, `list(as = ..)`, `set(as = ..)`"
  )
}

/// A field that says by its type how it is lent.
pub fn natural<F: Field + Read<F::Shape, F::How> + ?Sized>(field: &F) -> Cell<'_> {
  <F as Read<F::Shape, F::How>>::cell(field)
}

/// The elements of one.
pub fn natural_each<F: Field + Read<F::Shape, F::How> + ?Sized>(
  field: &F,
  f: &mut dyn FnMut(Cell<'_>) -> bool,
) -> Option<bool> {
  <F as Read<F::Shape, F::How>>::each(field, f)
}

/// A field whose words say `S`.
pub fn worded<S, H, F: Read<S, H> + ?Sized>(field: &F) -> Cell<'_> {
  <F as Read<S, H>>::cell(field)
}

/// The elements of one.
pub fn worded_each<S, H, F: Read<S, H> + ?Sized>(
  field: &F,
  f: &mut dyn FnMut(Cell<'_>) -> bool,
) -> Option<bool> {
  <F as Read<S, H>>::each(field, f)
}

/// The path from `R` to a field of the type `F`: what `Issue::TITLE` is, for a derive that does not
/// know what `F` stands for.
pub type PathTo<R, F> = Path<R, Core<F>, <<F as Field>::Shape as Shape>::Null>;

/// What stands at the end of a path to a field, without its null.
pub type Core<F> = <<F as Field>::Shape as Shape>::Core;

/// The relation from `S` to `T` that a field of the type `F` holds: the key of a row of `T`, or a
/// list of keys.
#[cfg(any(feature = "std", feature = "alloc"))]
pub type LinkBy<S, T, F> = Link<S, T, Ends<Core<F>, T>>;

/// To how many rows of `T` a member of the shape `K` leads.
#[cfg(any(feature = "std", feature = "alloc"))]
pub type Ends<K, T> = <K as HoldsKey<<T as Entity>::KeyPaths>>::Ends;

/// A member that holds a whole key by itself: one, or a list of them. `P` is the key's `KeyPaths`.
#[cfg(any(feature = "std", feature = "alloc"))]
#[diagnostic::on_unimplemented(
  message = "`{Self}` is not the key that this reference names",
  label = "this member does not hold the target's key",
  note = "a key of several parts is held by several members, and the reference stands on the type: `#[cribble(ref(parent = Issue, by(project_id, parent_no)))]`"
)]
pub trait HoldsKey<P> {
  /// [`One`] or [`Many`].
  type Ends;

  /// Whether it is a list.
  const LIST: bool;
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, K: Compared<Ops: HasEq>> HoldsKey<(Path<T, K>,)> for K {
  type Ends = One;
  const LIST: bool = false;
}

#[cfg(any(feature = "std", feature = "alloc"))]
impl<T, L: Shape, O> HoldsKey<(Path<T, L::Core>,)> for List<L, O> {
  type Ends = Many;
  const LIST: bool = true;
}

/// The relation of a member that holds its target's key, or a list of keys.
#[cfg(any(feature = "std", feature = "alloc"))]
pub const fn held<S: Members, T: Entity, K: HoldsKey<T::KeyPaths>, N: Stored>(
  number: u16,
  name: &'static str,
  member: Path<S, K, N>,
) -> Link<S, T, K::Ends>
where
  T::Guarding: ReachedFrom<S::Guarding>,
{
  Link::held(number, name, member.at(), K::LIST)
}

/// The composite in a box: its derive writes `Field` for one, which cribble cannot.
#[cfg(any(feature = "std", feature = "alloc"))]
pub use std::boxed::Box as Boxed;
