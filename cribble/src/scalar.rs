use crate::{
  BadValue, EnumMeta, Holds, Kind, Length, Unstorable, ValueRef, ops::OpsOn, path::Heap,
};

/// A type that speaks for one value of a column: often the value's own type, else a local type that
/// speaks for a foreign one.
///
/// Equal values lower alike, unequal ones do not, and an order is kept.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no scalar",
  note = "derive `Scalar` for your own type; for a foreign one write a codec, a type of your own that implements `Scalar`, and name it: `#[cribble(as = Codec)]`",
  note = "a collection is asked through its elements: `any`, `all`, `has`"
)]
pub trait Scalar {
  /// What a row holds and a caller passes.
  type Value;

  /// What it is to every backend.
  type Kind: Kind;

  /// What can be asked of it: one of [`ops`](crate::ops).
  type Ops: OpsOn<Self::Kind>;

  /// What its numbers can be.
  const HOLDS: Holds = Holds::UNSTATED;

  /// How long its text or its bytes can be.
  const LENGTH: Length = Length::UNSTATED;

  /// The names and numbers of an enum.
  const ENUM: Option<&'static EnumMeta> = None;

  /// Lends the neutral form. It lends and never makes: it runs for each row.
  fn lower(value: &Self::Value) -> <Self::Kind as Kind>::Ref<'_>;

  /// Asked before a value is written, sent or used as an operand. Only an enum with a catch-all can
  /// refuse.
  fn storable(_: &Self::Value) -> Result<(), Unstorable> {
    Ok(())
  }
}

/// A scalar that borrows an operand: a `&V` stands for a value of it, and takes no memory to be
/// passed.
///
/// - Every scalar borrows its own values: what a client sends is asked for where it lies. A derive
///   writes that, and one over an allocator borrows them from any memory: a `Status` a
///   `Status<&Arena>`.
/// - A text borrows a `str`, a `String`, and packvec's `Utf8Bytes` of any memory. Bytes of any
///   length borrow a `[u8]`, an array, a `Vec`, and packvec's `Bytes` of any memory. Both borrow a
///   reference to one.
/// - A codec by hand says for itself what stands for a value of it, its own values first:
///   `impl Borrows<Slug> for Slug`. One that is a text as it stands borrows whatever `String` does
///   too: `impl<V: ?Sized> Borrows<V> for Slug where String: Borrows<V>`.
///
/// What is only spelled alike is refused. An enum borrows no `str`, since a word that is none of
/// its names would find nothing, and in silence; and so would a text that a newtype's constructor
/// folds or refuses.
#[diagnostic::on_unimplemented(
  message = "this operand cannot be borrowed for `{Self}`",
  label = "it stands for no value of it",
  note = "a text borrows any text, bytes any bytes, and every scalar its own values, one over an allocator from any memory",
  note = "a newtype borrows what its inner type does if every such value is one of its own, and it says so: `#[cribble(borrows = inner)]`",
  note = "a codec by hand says it itself: `impl Borrows<Slug> for Slug`"
)]
pub trait Borrows<V: ?Sized>: Scalar {
  /// What [`lower`](Scalar::lower) gives for the value that this one stands for.
  fn lower_borrowed(v: &V) -> <Self::Kind as Kind>::Ref<'_>;

  /// What [`storable`](Scalar::storable) says of it. It has no default: left out, a value without a
  /// stored form would be asked for in silence.
  fn storable_borrowed(v: &V) -> Result<(), Unstorable>;
}

/// The way back, where rows or inputs are read.
///
/// A codec has this one or [`LiftIn`], and whoever has that has this one too.
#[diagnostic::on_unimplemented(
  message = "a value of `{Self}` cannot be made from what is stored",
  note = "write `impl Lift for {Self}`"
)]
pub trait Lift: Scalar {
  /// Undoes `lower`, and takes nothing else.
  fn lift(v: ValueRef<'_>) -> Result<Self::Value, BadValue>;

  /// For an input: more spellings, each of them exact.
  fn read(v: ValueRef<'_>) -> Result<Self::Value, BadValue> {
    Self::lift(v)
  }
}

/// The same for rows whose values lie in the memory of `A`: a value that owns memory takes it from
/// there, and one that owns none is made for every `A`.
#[diagnostic::on_unimplemented(
  message = "`{Self}` cannot be made in the memory of `{A}`",
  note = "a type that owns no memory implements `LiftIn<A>` for every `A`, in place of `Lift`",
  note = "`String` lives on the heap alone: elsewhere a text is `packvec::Utf8Bytes<{A}>`"
)]
pub trait LiftIn<A>: Scalar {
  /// Undoes `lower`, and takes nothing else. Where `alloc` has no room left, it says
  /// [`BadValue::OutOfMemory`].
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<Self::Value, BadValue>;

  /// For an input: more spellings, each of them exact.
  fn read_in(v: ValueRef<'_>, alloc: &A) -> Result<Self::Value, BadValue> {
    Self::lift_in(v, alloc)
  }
}

impl<K: LiftIn<Heap>> Lift for K {
  fn lift(v: ValueRef<'_>) -> Result<Self::Value, BadValue> {
    K::lift_in(v, &Heap)
  }

  fn read(v: ValueRef<'_>) -> Result<Self::Value, BadValue> {
    K::read_in(v, &Heap)
  }
}
