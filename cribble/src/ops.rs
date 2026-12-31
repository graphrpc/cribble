//! The operators of a type, as one type that the compiler reads and one set that a program reads.
use crate::{Scalar, kind, kind::Kind, sealed::Sealed};
use vitrina::View;

#[cfg(test)]
mod tests;

/// Flags for equality, order, tests on text, tests on bits, and regular expressions. Use the
/// aliases.
#[derive(Clone, Copy, Debug)]
pub enum Ops<const EQ: bool, const ORD: bool, const TEXT: bool, const BITS: bool, const REGEX: bool>
{}

/// Nothing can be asked.
pub type Opaque = Ops<false, false, false, false, false>;

/// `eq`, `ne`, `is_in`, `not_in`.
pub type Equal = Ops<true, false, false, false, false>;

/// Those, and an order.
pub type Ordered = Ops<true, true, false, false, false>;

/// Those, and the tests on text.
pub type Textual = Ops<true, true, true, false, false>;

/// Equality, and the tests on bits. A set of flags is a whole number, and
/// [`Scalar::lower`] lends it with scale 0: one that has a scale meets neither a
/// test on bits nor its `not`, even if it is whole.
pub type Flags = Ops<true, false, false, true, false>;

/// Equality.
#[diagnostic::on_unimplemented(
  message = "this type's operators do not include equality",
  label = "no `eq`, `ne`, `is_in` or `not_in` here"
)]
pub trait HasEq: Sealed {}

/// An order.
#[diagnostic::on_unimplemented(
  message = "this type's operators do not include an order",
  label = "no `lt`, `le`, `gt`, `ge`, `in_range`, `asc` or `desc` here",
  note = "if an order has a meaning, its `Scalar` impl says `type Ops = ops::Ordered`, and a derived one `#[cribble(ops = ordered)]`"
)]
pub trait HasOrd: Sealed {}

/// Tests on text.
#[diagnostic::on_unimplemented(message = "this type's operators do not include text search")]
pub trait HasText: Sealed {}

/// Tests on bits.
#[diagnostic::on_unimplemented(
  message = "this type's operators do not include tests on bits",
  note = "a set of flags derives `Scalar` and names its bits, `#[cribble(flags(READ = 1, WRITE = 2))]`; by hand it says `type Ops = ops::Flags`"
)]
pub trait HasBits: Sealed {}

/// Regular expressions.
#[diagnostic::on_unimplemented(
  message = "this member has no regular expressions",
  note = "a member opts in with `#[cribble(regex)]`, and the crate feature `regex_1` must be on"
)]
pub trait HasRegex: Sealed {}

impl<const E: bool, const O: bool, const T: bool, const B: bool, const R: bool> Sealed
  for Ops<E, O, T, B, R>
{
}

impl<const O: bool, const T: bool, const B: bool, const R: bool> HasEq for Ops<true, O, T, B, R> {}

impl<const E: bool, const T: bool, const B: bool, const R: bool> HasOrd for Ops<E, true, T, B, R> {}

impl<const E: bool, const O: bool, const B: bool, const R: bool> HasText for Ops<E, O, true, B, R> {}

impl<const E: bool, const O: bool, const T: bool, const R: bool> HasBits for Ops<E, O, T, true, R> {}

impl<const E: bool, const O: bool, const T: bool, const B: bool> HasRegex
  for Ops<E, O, T, B, true>
{
}

/// The same flags, when the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(view = copy, get(const))]
pub struct OpSet {
  /// Whether it has equality.
  eq: bool,
  /// Whether it has an order.
  ord: bool,
  /// Whether it has the tests on text.
  text: bool,
  /// Whether it has the tests on bits.
  bits: bool,
  /// Whether it takes regular expressions.
  regex: bool,
}

/// Operators that exist on a kind.
#[diagnostic::on_unimplemented(message = "these operators do not exist on the kind `{K}`")]
pub trait OpsOn<K: Kind>: Sealed {
  /// The set, for whoever reads it when the program runs.
  const SET: OpSet;
}

/// Every kind has equality and an order, or neither.
impl<const E: bool, const O: bool, K: Kind> OpsOn<K> for Ops<E, O, false, false, false> {
  const SET: OpSet = OpSet {
    eq: E,
    ord: O,
    text: false,
    bits: false,
    regex: false,
  };
}

// What is after `Ops<E, O,` for the kinds that have tests of their own: text, bits, regular
// expressions.
macro_rules! on {
  ($($k:ident: $t:tt $b:tt $r:tt;)*) => { $(
    impl<const E: bool, const O: bool> OpsOn<kind::$k> for Ops<E, O, $t, $b, $r> {
      const SET: OpSet = OpSet { eq: E, ord: O, text: $t, bits: $b, regex: $r };
    }
  )* };
}

on! {
  Number: false true false;
  Octet: false true false;
  Text: true false false;
  Text: true false true;
}

/// Refuses operators of `K` that `Of` does not have. A derive writes it for a type over another that
/// says what may be asked of it.
#[doc(hidden)]
pub const fn fewer<K: Scalar, Of: Scalar>() {
  let said = <K::Ops as OpsOn<K::Kind>>::SET;
  let has = <Of::Ops as OpsOn<Of::Kind>>::SET;
  assert!(
    (has.eq || !said.eq)
      && (has.ord || !said.ord)
      && (has.text || !said.text)
      && (has.bits || !said.bits)
      && (has.regex || !said.regex),
    "a type over another has the operators of its inside or fewer, and `ops` says one that the inside does not have"
  )
}

/// Operators that exist on a composite as a whole: none, equality, or an order too.
#[diagnostic::on_unimplemented(
  message = "these operators do not exist on a composite",
  note = "it says `ops::Opaque`, `ops::Equal` or `ops::Ordered`"
)]
pub trait OpsOnWhole: Sealed {
  /// The set, for whoever reads it when the program runs.
  const SET: OpSet;
}

impl<const E: bool, const O: bool> OpsOnWhole for Ops<E, O, false, false, false> {
  const SET: OpSet = OpSet {
    eq: E,
    ord: O,
    text: false,
    bits: false,
    regex: false,
  };
}
