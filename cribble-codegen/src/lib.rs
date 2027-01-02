//! Rust items for cribble.
//!
//! cribble's derives are functions of this crate, [`derive_scalar`], [`derive_entity`],
//! [`derive_composite`], [`derive_filter_input`] and [`derive_order_input`], over a type with
//! `#[cribble(..)]` on it. Beside them stand the functions that write the same items from a model
//! of [`cribble_model`], for a generator that knows the type from elsewhere: [`scalar_enum`],
//! [`scalar_newtype`], [`members`], [`filter_input`] and [`order_input`]. Their [`Items`] say what
//! they are called, for whoever names them in items of its own.
//!
//! What is written are items: no `use`, no `extern crate` and no macro call stand among them, and
//! every path to cribble begins at [`Options::cribble`](cribble_model::Options::cribble). Nothing is
//! asked of the type itself.
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo.webp",
  html_favicon_url = "https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo_72x72.png"
)]
#![deny(missing_docs)]

mod attribute;
mod error;
mod filter;
mod head;
mod items;
mod order;
mod rows;
mod scalar;
mod shared;
#[cfg(test)]
mod testing;

pub use error::{CodegenError, NotRust};
pub use filter::{derive_filter_input, filter_input};
pub use items::Items;
pub use order::{derive_order_input, order_input};
pub use rows::{derive_composite, derive_entity, members};
pub use scalar::{derive_scalar, scalar_enum, scalar_newtype};
