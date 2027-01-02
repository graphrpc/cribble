//! The words and rules of cribble: operators, the neutral model of an entity, the names it gives, and cribble's inputs as plain facts.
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

#[cfg(any(feature = "std", feature = "alloc"))]
mod error;
mod facts;
#[cfg(any(feature = "std", feature = "alloc"))]
mod filter;
#[cfg(all(test, any(feature = "std", feature = "alloc")))]
mod fixture;
#[cfg(any(feature = "std", feature = "alloc"))]
mod model;
#[cfg(any(feature = "std", feature = "alloc"))]
mod names;
#[cfg(any(feature = "std", feature = "alloc"))]
mod newtype;
#[cfg(any(feature = "std", feature = "alloc"))]
mod order;
mod words;

pub use facts::{Input, InputEnum, InputField, Of, SharedOf, WORDS, inputs};
pub use words::{
  CompositeSort, EntitySort, MAX_KEY_PARTS, MAX_PAIRS, MAX_STEPS, NullPlace, Ops, Place,
  PolicyWord, Role, Skip, Sort, Store, is_name, snake_chars,
};

#[cfg(any(feature = "std", feature = "alloc"))]
#[cfg_attr(docsrs, doc(cfg(any(feature = "std", feature = "alloc"))))]
pub use {
  error::{
    BitsError, DerivedError, EmptyError, EmptyUniqueError, FlagsError, FoldedError, GuardWordError,
    KeyPartsError, KeySizeError, LayerError, MisplacedError, ModelError, NameError, NestedError,
    NoFilterError, NoMemberError, NoNumberError, NoValueError, NullKeyError, OneFieldError,
    OperatorsError, PairsError, RepeatedError, SameConstantError, SameFieldError, SameNumberError,
    SameUniqueError, SkippedError, SortPathError, TwiceError, UnstoredError,
  },
  filter::{FilterField, FilterFieldKind, FilterModel, SkippedMember, filter_model},
  model::{
    Access, AllocatorParam, AskedAs, BackTie, CatchAll, CompositeShape, Definition, EnumModel,
    EnumValue, Guarding, JoinTie, ManyShape, Member, MethodsAccess, Model, Pair, ReferenceTie,
    ReferencesTie, Relation, Shape, SortBy, Tie, Words,
  },
  names::{
    Names, Options, Pick, SharedPick, constant, key_type, names, pick, pick_relation, snake,
  },
  newtype::{Flag, NewtypeModel},
  order::{OrderField, OrderModel, OrderStep, OrderVariant, order_model},
};
