//! What a client says of one member, one relation or one sort key: the fields that a service's own
//! filter and order are made of.
//!
//! ```
//! use cribble::input::{Ordered, Presence, TextualOrNull};
//!
//! #[derive(Default)]
//! struct IssueFilter {
//!   not: Presence<Box<IssueFilter>>,
//!   number: Presence<Ordered<i64>>,
//!   title: Presence<TextualOrNull<String>>,
//! }
//!
//! let small = IssueFilter {
//!   number: Presence::Value(Ordered::default().with_lt(100)),
//!   ..IssueFilter::default()
//! };
//! assert!(small.title.is_absent() && small.not.is_absent());
//! ```
//!
//! Which one stands beside a member follows from what the member is, and any other one does not
//! compile there. One that can be null takes the twin, whose name ends in `OrNull`.
//!
//! | Input | For |
//! | --- | --- |
//! | [`Equal`] | a value that has equality alone; a whole composite |
//! | [`Ordered`] | a number, an instant, bytes |
//! | [`Textual`], [`Matching`] | a text; one that takes regular expressions too |
//! | [`Flags`] | a set of flags |
//! | [`Stretch`] | a composite that goes from one of its members up to another, asked as a range alone |
//! | [`Items`] | a collection of scalars |
//! | [`Each`] | a collection of composites, and a relation to many |
//! | [`To`] | a relation to one |
//!
//! A composite has a filter of its own too, a struct with a field for each of its members, and the
//! operators on the whole stand there beside them: see [`FilterInput`](crate::FilterInput).
//!
//! An operand is a [`Presence`]. What is absent is no condition, and a null is refused where the
//! filter is checked: `is_null` is how a client asks for null. A service whose clients write a null
//! for nothing at all makes it absent where it decodes. A [`Span`] alone has to have both of its
//! fields, and is refused there without one. `Debug` shows which operators there are, and none of
//! their operands.
//!
//! What an operator is called and what it takes stays as it is. Whoever writes these inputs to a
//! wire gives each operator a word or a number there, so one that had another name or another type,
//! or was gone, would break what others have stored or sent. A new one may come.
//!
//! An input is filled by the names of its fields: its `default()` says nothing, and each field has a
//! `with_` and a `set_`. Whoever decodes a wire needs no more than these, and they stay too. Each has
//! a getter of its name as well, and `eq` and `ne` are two of them: so `a == b` compares two inputs,
//! and `a.eq(&b)` does not compile.
//!
//! With the feature `serde_1`, each input, [`Direction`], [`Nulls`] and [`Paging`](crate::Paging)
//! implement `Serialize` and `Deserialize` for the default allocator, by the wire names of
//! `cribble_model::inputs()`. Absent fields are omitted when written and each input reads by the
//! kind the format holds, so the format has to name its fields and know the kinds of its values
//! (JSON, CBOR, MessagePack with names; not CSV, postcard or bincode). On an input, nulls are read
//! as [`Presence::Null`] for the gate to refuse, and a value a format itself writes as null (such
//! as an infinite float in JSON) is read as null and refused there too. In
//! [`Paging`](crate::Paging) a null is the same as an absent field, since clients send
//! `after: null` for the first page. Unknown and duplicate fields fail by name, and a leaf value
//! that cannot be read fails by naming its field without printing what the client sent. An error
//! of the reader itself in the middle of a value is reported that way too, so a service reading
//! from a socket takes the message in whole first; a filter of the application's own words its
//! errors itself. `#[serde(flatten)]` is not supported. What a message costs in memory while being
//! decoded into structs is the decoder's: see [`Gate::read`](crate::Gate::read).
use core::fmt;
use packvec::Utf8Bytes;
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

pub use vitrina::Presence;

mod asked;
#[cfg(feature = "serde_1")]
mod serde;
#[cfg(test)]
mod tests;

pub use asked::{Filterable, InputFor, Sortable};

/// A name, and whether something is there. It asks nothing of the operand's type.
fn shown<T>(out: &mut fmt::DebugStruct<'_, '_>, name: &str, v: &Presence<T>) {
  let there = match v {
    Presence::Absent => return,
    Presence::Null => "null",
    Presence::Value(_) => "..",
  };
  out.field(name, &format_args!("{there}"));
}

/// Makes the structs out of groups of fields, as `cribble_model::inputs` has them.
macro_rules! inputs {
  ($($(#[$doc:meta])* $n:ident<$($p:ident),+ $(; $a:ident)?> [$($group:ident)+])*) => { $(
    inputs!(@ [$(#[$doc])* $n [$($p),+] [$($a)?]] {} $($group)+);
  )* };
  (@ $head:tt {$($f:tt)*} null $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// Whether it is null.
      is_null "isNull" value: bool,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} differs $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// It is another value than that, or null.
      differs_from "differsFrom" value: T,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} equal $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// It is that value.
      eq "eq" value: T,
      /// It is another value.
      ne "ne" value: T,
      /// It is one of those values. None of them: no row. A client writes it `in`.
      is_in "in" value: Vec<T, A>,
      /// It is none of those values. None of them: every row.
      not_in "notIn" value: Vec<T, A>,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} order $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// It lies below.
      lt "lt" value: T,
      /// It lies below, or is that value.
      le "le" value: T,
      /// It lies above.
      gt "gt" value: T,
      /// It lies above, or is that value.
      ge "ge" value: T,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} text $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// It begins with that text.
      starts_with "startsWith" value: Utf8Bytes<A>,
      /// It ends with that text.
      ends_with "endsWith" value: Utf8Bytes<A>,
      /// That text stands in it.
      contains "contains" value: Utf8Bytes<A>,
      /// Whether `A` to `Z` are read as `a` to `z` by equality and by the tests on text that stand
      /// beside it. An order and a pattern are refused beside it.
      ascii_ci "asciiCi" value: bool,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} pattern $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// That regular expression matches it.
      matches "matches" value: Utf8Bytes<A>,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} bits $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// Every bit of that mask is set.
      has_all "hasAll" value: T,
      /// A bit of that mask is set.
      has_any "hasAny" value: T,
      /// No bit of that mask is set.
      has_none "hasNone" value: T,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} stretch $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// They share an instant.
      overlaps "overlaps" nested: Span<T>,
      /// It has all of that range in it.
      encloses "encloses" nested: Span<T>,
      /// That range has all of it.
      enclosed_by "enclosedBy" nested: Span<T>,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} ends $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// Where it starts.
      start "start" value: T,
      /// Where it ends, which is not in it.
      end "end" value: T,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} members $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// That value is among them.
      has "has" value: T,
      /// Each of those values is among them. No value: every row.
      has_all "hasAll" value: Vec<T, A>,
      /// One of those values is among them.
      has_any "hasAny" value: Vec<T, A>,
      /// Every element is one of those values.
      within_set "withinSet" value: Vec<T, A>,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} each $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// One of them meets that condition.
      any "any" nested: F,
      /// Each of them meets it. It holds where there is none.
      all "all" nested: F,
      /// None of them meets it.
      none "none" nested: F,
      /// Whether there is none.
      is_empty "isEmpty" value: bool,
      /// How many they are.
      count "count" nested: Ordered<i32, A>,
    } $($rest)*);
  };
  (@ $head:tt {$($f:tt)*} one $($rest:ident)*) => {
    inputs!(@ $head {
      $($f)*
      /// It is there, and meets that condition.
      is "is" nested: F,
      /// Whether it is there, and may be seen.
      is_found "isFound" value: bool,
    } $($rest)*);
  };
  (@
    [$(#[$doc:meta])* $n:ident [$($p:ident),+] [$($a:ident)?]]
    {$($(#[$said:meta])* $f:ident $wire:literal $kind:ident: $t:ty,)+}
  ) => {
    $(#[$doc])*
    #[derive(Clone, View)]
    #[view(view = none, get(by = ref, const), with(into), set(into), default(fields))]
    pub struct $n<$($p,)+ $($a: Allocator = Global)?> {
      $($(#[$said])* $f: Presence<$t>,)+
    }

    #[cfg(test)]
    impl<$($p,)+ $($a: Allocator)?> tests::Listed for $n<$($p,)+ $($a)?> {
      const FIELDS: &'static [(&'static str, &'static str, &'static str)] =
        &[$((stringify!($f), $wire, stringify!($t)),)+];
    }

    impl<$($p: PartialEq,)+ $($a: Allocator)?> PartialEq for $n<$($p,)+ $($a)?> {
      fn eq(&self, other: &Self) -> bool {
        $(self.$f == other.$f)&&+
      }
    }

    impl<$($p,)+ $($a: Allocator)?> fmt::Debug for $n<$($p,)+ $($a)?> {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct(stringify!($n));
        $(shown(&mut out, stringify!($f), &self.$f);)+
        out.finish()
      }
    }

    #[cfg(feature = "serde_1")]
    serde::input_serde!($n [$($p),+] { $($f $wire $kind,)+ });
  };
}

inputs! {
  /// What a collection of composites holds, or a relation to many: `F` is the filter of one.
  Each<F; A> [each]
  /// [`Each`], for a collection that can be null.
  EachOrNull<F; A> [null each]
  /// A value that has equality alone, or a whole composite.
  Equal<T; A> [equal]
  /// [`Equal`], for a member that can be null.
  EqualOrNull<T; A> [null differs equal]
  /// A set of flags. An operand of a test on bits is a mask, a set of flags too.
  Flags<T; A> [equal bits]
  /// [`Flags`], for a member that can be null.
  FlagsOrNull<T; A> [null differs equal bits]
  /// What a collection of scalars holds: `T` is an element's value, and `F` its own input.
  Items<T, F; A> [members each]
  /// [`Items`], for a collection that can be null.
  ItemsOrNull<T, F; A> [null members each]
  /// A text that takes regular expressions.
  Matching<T; A> [equal order text pattern]
  /// [`Matching`], for a member that can be null.
  MatchingOrNull<T; A> [null differs equal order text pattern]
  /// A value that has an order: a number, an instant, bytes.
  Ordered<T; A> [equal order]
  /// [`Ordered`], for a member that can be null.
  OrderedOrNull<T; A> [null differs equal order]
  /// A range from `start` up to `end`, which is not in it. One whose ends are equal is an instant.
  /// It has both of them: a filter with one that has not is refused where it is checked.
  Span<T> [ends]
  /// A composite that goes from one of its members up to another. `T` is the value of both.
  Stretch<T> [stretch]
  /// [`Stretch`], for a member that can be null.
  StretchOrNull<T> [null stretch]
  /// A text. What it is searched for is any text, and no value of its type.
  Textual<T; A> [equal order text]
  /// [`Textual`], for a member that can be null.
  TextualOrNull<T; A> [null differs equal order text]
  /// The one row that a relation leads to: `F` is its filter.
  To<F> [one]
}

impl<T> Span<T> {
  /// From `start` up to `end`.
  pub const fn new(start: T, end: T) -> Self {
    Self {
      start: Presence::Value(start),
      end: Presence::Value(end),
    }
  }
}

/// Which way a client sorts. A client writes `ASC` or `DESC`, and where it writes neither, the
/// service's own key says which: [`SortKey::sorted`](crate::SortKey::sorted).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, View)]
#[view(view = copy)]
pub enum Direction {
  /// The smallest first.
  #[default]
  Asc,
  /// The largest first.
  Desc,
}

/// Where a client puts the nulls, whatever the direction. A client writes `FIRST` or `LAST`, of a
/// member that leaves it to clients.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, View)]
#[view(view = copy)]
pub enum Nulls {
  /// Before every value.
  First,
  /// Behind every value.
  Last,
}
