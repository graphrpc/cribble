//! Typed queries over your own structs: filter, order and page, in memory or in a database.
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo.webp",
  html_favicon_url = "https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo_72x72.png"
)]
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![deny(missing_docs)]

#[cfg(all(not(feature = "std"), not(test), feature = "alloc"))]
extern crate alloc as std;

#[cfg(any(feature = "std", test))]
extern crate std;

// A crate that no line names is not loaded, and a link without a heap would not see it.
use packvec as _;

mod codec;
pub mod enums;
#[cfg(test)]
mod fixture;
pub mod guard;
mod holds;
pub mod kind;
#[doc(hidden)]
pub mod layers;
mod limit;
mod number;
mod octets;
pub mod ops;
pub mod path;
mod row;
mod scalar;
mod settings;
mod shape;
pub mod stored;
mod value;

#[cfg(feature = "derive")]
#[cfg_attr(docsrs, doc(cfg(feature = "derive")))]
pub use cribble_derive::{Composite, Entity, FilterInput, OrderInput, Scalar};
pub use cribble_model::{NullPlace, PolicyWord};
pub use enums::EnumMeta;
pub use holds::{DecimalForm, FlagsForm, Holds, HoldsForm, IntegerForm, Length};
pub use kind::{Kind, KindName};
pub use layers::{Field, PathTo};
pub use limit::{Limit, Limits};
pub use number::{Limbs, Number};
pub use octets::{Blob, Octets, OctetsIn};
pub use ops::OpSet;
pub use path::{Path, Steps};
pub use row::{Cell, Row};
pub use scalar::{Borrows, Lift, LiftIn, Scalar};
pub use settings::{NullOrder, Settings};
pub use shape::{Compared, Item, List, ListKind, ListOf, Nullable, Set, SetOf, Shape};
pub use value::{
  BadKind, BadValue, KnownUnstorable, Nanos, NoNameUnstorable, UndeclaredBitsUnstorable,
  Unstorable, ValueRef,
};

#[cfg(any(feature = "std", feature = "alloc"))]
mod backend;
#[cfg(any(feature = "std", feature = "alloc"))]
mod borrowed;
#[cfg(any(feature = "std", feature = "alloc"))]
mod check;
#[cfg(any(feature = "std", feature = "alloc"))]
mod checked;
#[cfg(any(feature = "std", feature = "alloc"))]
mod cost;
#[cfg(any(feature = "std", feature = "alloc"))]
mod field;
#[cfg(any(feature = "std", feature = "alloc"))]
mod filter;
#[cfg(any(feature = "std", feature = "alloc"))]
mod gate;
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub mod input;
#[cfg(any(feature = "std", feature = "alloc"))]
mod link;
#[cfg(any(feature = "std", feature = "alloc"))]
mod loaded;
#[cfg(any(feature = "std", feature = "alloc"))]
mod matcher;
#[cfg(any(feature = "std", feature = "alloc"))]
mod memory;
#[cfg(any(feature = "std", feature = "alloc"))]
mod meta;
#[cfg(any(feature = "std", feature = "alloc"))]
mod op;
#[cfg(any(feature = "std", feature = "alloc"))]
mod operand;
#[cfg(any(feature = "std", feature = "alloc"))]
mod page;
#[cfg(any(feature = "std", feature = "alloc"))]
#[doc(hidden)]
pub mod plan;
#[cfg(any(feature = "std", feature = "alloc"))]
mod policy;
#[cfg(any(feature = "std", feature = "alloc"))]
mod reach;
#[cfg(any(feature = "std", feature = "alloc"))]
mod rejection;
#[cfg(any(feature = "std", feature = "alloc"))]
mod request;

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use {
  backend::{Answer, Profile, Projection, Reason, Seal, SealError},
  borrowed::Borrowed,
  check::{RowError, RowFault, check_row},
  checked::{Checked, RelationCondition},
  cost::Cost,
  field::FieldPath,
  filter::{AsciiCi, Count, Filter, Ranged, read::FilterInput},
  gate::Gate,
  input::{Filterable, InputFor, Sortable},
  layers::LinkBy,
  link::{Link, Many, One, Pair, PairOp, RawLink, RawPair, ToMany, ToOne, pair},
  loaded::Loaded,
  matcher::Matcher,
  memory::{Memory, OutOfMemory},
  meta::{
    Composite, Entity, GuardIn, Guarded, KeyPaths, MemberMeta, Members, Meta, MetaId, Parts, Whole,
  },
  number::{BadNumber, Fit, NumberBuf},
  op::{Op, Quant},
  page::{More, Page, PageToken, Paging, Take, TakeFirst, TakeLast},
  policy::{CursorUse, FieldRef, InsideUse, Policy, TestUse, Use, Verdict},
  rejection::{
    Ask, LimitRejection, NeedsRowsRejection, NoGuardRejection, NoLargestRejection, NotOneRejection,
    NotThisEntityRejection, NotYetRejection, NullPlaceRejection, NullRejection,
    NullUnderNotRejection, OperandRejection, OtherContextRejection, PagingRejection,
    PatternRejection, RefusedRejection, Rejection, ReversedRangeRejection, TokenFault,
    TooLongRejection, UnansweredRejection, UndeclaredBitsRejection, UnfoldedRejection,
    UnknownRejection, UnpairedRejection, UnsaidNullsRejection, UnstorableRejection,
  },
  request::{RawSortKey, Request, SortKey, Wanted},
};

/// What a client sends, piece by piece: the [`Reader`](read::Reader) that a [`FilterInput`] hands its
/// fields to, and that [`Gate::read_with`] gives to whoever decodes a message without a struct.
/// An input of a service's own implements [`Operators`](read::Operators).
#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub mod read {
  pub use crate::filter::read::{Group, Operators, Reader, Values};
}

/// For generated code only; nothing here is promised between versions.
#[doc(hidden)]
pub mod __private {
  pub use crate::{
    BadValue, Blob, Borrows, Cell, EnumMeta, Field, Holds, Kind, Length, LiftIn, List, NullPlace,
    Nullable, Number, Path, PathTo, PolicyWord, Row, Scalar, Set, Steps, Unstorable, ValueRef,
    enums, guard, kind, layers, ops, path,
  };
  #[cfg(any(feature = "std", feature = "alloc"))]
  pub use crate::{
    Composite, Entity, FilterInput, Filterable, Guarded, KeyPaths, Link, LinkBy, Many, Members,
    Meta, One, Parts, Ranged, SortKey, Sortable, Whole, input, pair, read,
  };
}

mod sealed {
  /// Only this crate says what is one.
  pub trait Sealed {}
}
