//! cribble's queries as SQL text with parameters, for any driver.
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

// A crate that no line names is not loaded, and a build without a heap would not see it.
use cribble as _;
use cribble_model as _;
use packvec as _;

mod dialect;
#[cfg(any(feature = "std", feature = "alloc"))]
mod elements;
#[cfg(any(feature = "std", feature = "alloc"))]
mod encode;
#[cfg(any(feature = "std", feature = "alloc"))]
mod fault;
#[cfg(any(feature = "std", feature = "alloc"))]
#[doc(hidden)]
pub mod form;
#[cfg(any(feature = "std", feature = "alloc"))]
mod index;
#[cfg(any(feature = "std", feature = "alloc"))]
mod name;
mod param;
#[cfg(any(feature = "std", feature = "alloc"))]
#[doc(hidden)]
pub mod pg;
#[cfg(any(feature = "std", feature = "alloc"))]
mod profile;
#[cfg(any(feature = "std", feature = "alloc"))]
mod query_error;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod samples;
#[cfg(any(feature = "std", feature = "alloc"))]
mod schema;
#[cfg(any(feature = "std", feature = "alloc"))]
mod sqlite;
mod storage;
#[cfg(any(feature = "std", feature = "alloc"))]
mod table;
#[cfg(any(feature = "std", feature = "alloc"))]
#[doc(hidden)]
pub mod tables;
#[cfg(any(feature = "std", feature = "alloc"))]
mod text;
#[cfg(any(feature = "std", feature = "alloc"))]
mod words;

pub use dialect::{Dialect, Sqlite};
pub use param::Param;
pub use storage::{
  BadStorage, BlobStorage, CoefficientStorage, DecimalStorage, OrderedStorage, Storage,
};

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use {
  elements::Elements,
  encode::{EncodeError, EncodeReason},
  fault::{
    DisagreeFault, Fault, Faults, ForAllFault, GuardedFault, IdleFault, LackedFault, Lies,
    NameFault, NoTableFault, OfViewFault, ParentFault, Place, SameCheckFault, SameColumnFault,
    SameTableFault, SharedFault, TwiceFault, UnfitFault, UnknownFault, UnlikeFault, UnsaidFault,
    WhichTableFault,
  },
  form::{Encoded, LengthMisfit, LongMisfit, Misfit, Unfit},
  index::Index,
  name::{Name, TableName},
  profile::TableProfile,
  query_error::{QueryError, QueryReason},
  schema::{BadLine, BadSchema, CheckError, Checks, NeedsError, Schema},
  table::{Part, Table},
  tables::{Builder, Tables},
  words::Word,
};

mod sealed {
  /// Only this crate says what is one.
  pub trait Sealed {}
}
