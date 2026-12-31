//! The kinds of values. The set is closed, so every backend knows them all.
use crate::{
  Nanos, Number as Lent, ValueRef,
  layers::{self, Apart, Joined},
  sealed::Sealed,
};
use core::fmt;
use vitrina::View;

/// What a value is, to memory and to every backend.
pub trait Kind: Sealed + 'static {
  /// What a scalar of this kind lends.
  type Ref<'a>: Copy + Into<ValueRef<'a>>;

  /// Its name when the program runs.
  const NAME: KindName;

  /// What packvec's vector of such scalars is.
  #[doc(hidden)]
  type Packed: layers::Packed;
}

/// A kind, when the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum KindName {
  /// `true` and `false`.
  Bool,
  /// An integer or a decimal, of any width. An octet is one too.
  Number,
  /// A binary64.
  Float,
  /// Text.
  Text,
  /// Bytes.
  Bytes,
  /// An instant.
  Time,
}

impl fmt::Display for KindName {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(match self {
      Self::Bool => "a bool",
      Self::Number => "a number",
      Self::Float => "a float",
      Self::Text => "text",
      Self::Bytes => "bytes",
      Self::Time => "an instant",
    })
  }
}

macro_rules! kinds {
  ($($(#[$doc:meta])* $k:ident: $r:ty, $n:ident, $packed:ident;)*) => { $(
    $(#[$doc])*
    #[derive(Clone, Copy, Debug)]
    pub enum $k {}
    impl Sealed for $k {}
    impl Kind for $k {
      type Ref<'a> = $r;
      const NAME: KindName = KindName::$n;
      type Packed = $packed;
    }
  )* };
}

kinds! {
  /// `true` and `false`.
  Bool: bool, Bool, Apart;
  /// An integer or a decimal, of any width.
  Number: Lent<'a>, Number, Apart;
  /// `u8`, and no other type: to a backend it is a number. Its packed vector is bytes.
  Octet: u8, Number, Joined;
  /// A binary64.
  Float: f64, Float, Apart;
  /// Text, compared by its UTF-8 bytes.
  Text: &'a str, Text, Apart;
  /// Bytes.
  Bytes: &'a [u8], Bytes, Apart;
  /// An instant.
  Time: Nanos, Time, Apart;
}
