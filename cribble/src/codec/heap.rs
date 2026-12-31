use super::*;
use crate::{LiftIn, OutOfMemory, octets::kept};
use packvec::Utf8Bytes;
use std::{
  alloc::{Allocator, Global},
  string::String,
};

#[cfg(test)]
mod tests;

impl Scalar for String {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Textual;

  fn lower(v: &Self) -> &str {
    v
  }
}

impl LiftIn<Global> for String {
  fn lift_in(v: ValueRef<'_>, _: &Global) -> Result<Self, BadValue> {
    if let ValueRef::Text(v) = v {
      let mut out = Self::new();
      out.try_reserve_exact(v.len()).map_err(|_| OutOfMemory)?;
      out.push_str(v);
      Ok(out)
    } else {
      Err(other(KindName::Text, v))
    }
  }
}

impl<A: Allocator> Scalar for Utf8Bytes<A> {
  type Value = Self;
  type Kind = kind::Text;
  type Ops = ops::Textual;

  fn lower(v: &Self) -> &str {
    v.as_str()
  }
}

impl<A: Allocator + Clone> LiftIn<A> for Utf8Bytes<A> {
  /// On a target without pointer-wide atomics packvec keeps no more than lies in the handle, 30
  /// bytes where a pointer has 64 bits and 14 where it has 32, unless its feature
  /// `extra-platforms` is on. A longer text is [`BadValue::Range`] there, though nothing is wrong
  /// with it. `String` has no such limit.
  fn lift_in(v: ValueRef<'_>, alloc: &A) -> Result<Self, BadValue> {
    let ValueRef::Text(v) = v else {
      return Err(other(KindName::Text, v));
    };
    kept(Self::try_copy_from_str_in(v, alloc.clone()))
  }
}
