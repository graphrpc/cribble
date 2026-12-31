//! cribble's queries as SQL text with parameters, for any driver.
#![cfg_attr(not(feature = "std"), no_std)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(docsrs, allow(unused_attributes))]
#![deny(missing_docs)]

#[cfg(all(not(feature = "std"), not(test), feature = "alloc"))]
extern crate alloc as std;

#[cfg(any(feature = "std", test))]
extern crate std;

// A crate that no line names is not loaded, and a build without a heap would not see it.
use packvec as _;

mod dialect;
#[cfg(any(feature = "std", feature = "alloc"))]
#[doc(hidden)]
pub mod form;
mod param;
#[cfg(any(feature = "std", feature = "alloc"))]
mod sqlite;
mod storage;
#[cfg(any(feature = "std", feature = "alloc"))]
mod text;

pub use dialect::{Dialect, Sqlite};
pub use param::Param;
pub use storage::{
  BadStorage, BlobStorage, CoefficientStorage, DecimalStorage, OrderedStorage, Storage,
};

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use form::{Encoded, LengthMisfit, LongMisfit, Misfit};

mod sealed {
  /// Only this crate says what is one.
  pub trait Sealed {}
}
