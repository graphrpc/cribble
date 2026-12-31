//! Scalars by the derive, as another crate has them: each is stored, read and asked as its words
//! say.
//!
//! case_a_value_without_a_number: "`Weight.heavy` has no number, and `Weight` is stored by number", at "Heavy"
//! case_a_word_that_is_none: "cribble has no such word; on a variant stand `name`, `number`, `unknown`, `was`", at "nmae"
//! case_a_catch_all_of_no_name: E0277, "a catch-all cannot hold `bool`", at "bool), // the catch-all"
//! case_a_catch_all_of_no_number: E0277, "this enum is stored by its number, and `String` cannot hold an unknown one", at "String), // the catch-all"
//! case_a_field_that_is_no_scalar: E0277, "Stamp` is no scalar", at "foreign::Stamp); // the field"
//! case_a_codec_of_another_type: E0271, "<Seconds as Scalar>::Value == i64", at "Seconds)] i64"
//! case_bytes_of_a_text: E0277, "`String` cannot be read as bytes", at "String); // no bytes"
//! case_a_search_in_numbers: E0277, "these operators do not exist on the kind", at "ops = textual)] // of a number"
//! case_flags_of_a_text: E0277, "these operators do not exist on the kind", at "flags(READ = 1))] // of a text"
//! case_a_flag_that_is_too_wide: "literal out of range for `u8`", at "WIDE"
//! case_all_bits_over_an_i64: E0080, "`all_bits` is for a `u64`", at "all_bits)] // of a sign"
//! case_all_bits_over_a_parameter: E0080, "`all_bits` is for a `u64`"
//! case_a_newtype_that_borrows_unasked: E0277, "this operand cannot be borrowed for `Secret`"
//! case_borrowed_bytes_of_one_length: E0080, "bytes of one length are borrowed from an array of that length alone"
//! case_made_on_the_heap_alone: E0277, "`String` cannot be made in the memory of `&Metered`"
//! case_an_operator_that_was_left_out: E0277, "this type's operators do not include an order"
//! case_a_search_in_an_enum: E0080, "`ops` says one that the inside does not have", at "ops = textual)] // of an enum"
//! case_an_order_over_none: E0080, "`ops` says one that the inside does not have", at "ops = ordered)] // over none"
//! case_an_order_over_a_parameter: E0080, "`ops` says one that the inside does not have", at "ops = ordered)] // over a parameter"
//! case_a_field_without_a_default: E0277, "Stamp: Default` is not satisfied", at "skip)] foreign::Stamp"
//! case_earlier_name_collides_after_case_folding: "`open` and `OPEN` differ in case alone", at ""OPEN""
//! case_text_ops_on_number: E0277, "these operators do not exist on the kind"
//! case_bits_ops_on_text: E0277, "these operators do not exist on the kind"
//! case_suffixed_name_literal: "this is written `name = "todo"`", at ""done"typo"
//! case_suffixed_was_literal: "this is written `was = "open"`", at ""old"junk"
//! case_enum_non_allocator: E0277, "Allocator", at "allocator = A)] // enum non-alloc"
//! case_newtype_non_allocator: E0277, "Allocator", at "allocator = A)] // newtype non-alloc"
//! case_enum_written_raw_name: "a name does not begin with `r#`", at ""r#State""
//! case_enum_written_raw_was: "a name does not begin with `r#`", at ""r#Status""
//! case_variant_written_raw_name: "a name does not begin with `r#`", at ""r#done""
//! case_variant_written_raw_was: "a name does not begin with `r#`", at ""r#old""
#![allow(unexpected_cfgs)]

use cribble::{
  BadValue, Blob, Borrows, EnumMeta, FilterInput, Gate, Holds, Length, Lift, LiftIn, Nanos, Number,
  OpSet, Path, Rejection, Request, Scalar, Settings, SortKey, Unstorable, ValueRef,
  enums::{EnumValue, NO_NAME},
  input::{Flags, Presence},
  kind, ops,
  read::Reader,
};
use cribble_testkit::memory::Metered;
use packvec::{Bytes, Utf8Bytes};
use std::{
  alloc::{Allocator, Global},
  fmt::Debug,
  marker::PhantomData,
};

/// Longer than the thirty bytes that packvec keeps in the handle.
const LONG: &str = "a name that does not lie in the handle";

fn low<K: Scalar>(v: &K::Value) -> ValueRef<'_> {
  K::lower(v).into()
}

fn ops_of<K: Scalar>() -> OpSet {
  <K::Ops as ops::OpsOn<K::Kind>>::SET
}

fn names(of: &EnumMeta) -> Vec<&str> {
  of.values().iter().map(EnumValue::name).collect()
}

fn text(v: &str) -> ValueRef<'_> {
  ValueRef::Text(v)
}

fn int(v: i128) -> ValueRef<'static> {
  ValueRef::Number(Number::int(v))
}

/// What is stored comes back, and an input may write it the same way.
fn there_and_back<K: Lift<Value: Debug + PartialEq>>(values: &[K::Value]) {
  for v in values {
    assert_eq!(K::storable(v), Ok(()));
    assert_eq!(K::lift(low::<K>(v)).as_ref(), Ok(v));
    assert_eq!(K::read(low::<K>(v)).as_ref(), Ok(v));
  }
}

// ---- enums

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(name = "state", store = name, was = "status", was = "condition")]
enum State {
  Todo,
  #[cribble(name = "done", was = "closed", was = "finished", number = 7)]
  Finished,
  InReview,
}

#[test]
fn a_closed_enum_is_stored_by_its_names() {
  use State::*;
  let of = State::ENUM.unwrap();
  assert_eq!(
    (of.name(), of.was()),
    ("state", &["status", "condition"][..])
  );
  assert_eq!(names(of), ["todo", "done", "in_review"]);
  let done = &of.values()[1];
  assert_eq!(
    (done.was(), done.number()),
    (&["closed", "finished"][..], Some(7))
  );
  assert!(!of.is_by_number() && !of.is_open());
  assert_eq!(State::LENGTH, Length::at_most(9));
  assert_eq!(
    ops_of::<State>(),
    <ops::Equal as ops::OpsOn<kind::Text>>::SET
  );
  assert_eq!(low::<State>(&InReview), text("in_review"));
  there_and_back::<State>(&[Todo, Finished, InReview]);
  // what is stored is read exactly, and an input in any case
  let unknown = Err(BadValue::Unknown(of));
  assert_eq!(State::lift(text("DONE")), unknown);
  assert_eq!(State::read(text("DONE")), Ok(Finished));
  for wrong in ["finished", "closed", "", "Finished"] {
    assert_eq!(
      [State::lift(text(wrong)), State::read(text(wrong))],
      [unknown; 2]
    );
  }
  assert!(matches!(State::lift(int(7)), Err(BadValue::Kind(_))));
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(store = number, ops = ordered)]
enum Level {
  #[cribble(number = 30)]
  High,
  #[cribble(number = 1)]
  Low,
}

#[test]
fn a_closed_enum_may_be_stored_by_its_numbers() {
  use Level::*;
  let of = Level::ENUM.unwrap();
  assert_eq!((of.name(), of.is_by_number()), ("Level", true));
  assert_eq!(names(of), ["high", "low"]);
  assert_eq!(
    (Level::LENGTH, Level::HOLDS),
    (Length::UNSTATED, Holds::unsigned(32))
  );
  assert_eq!(
    ops_of::<Level>(),
    <ops::Ordered as ops::OpsOn<kind::Number>>::SET
  );
  assert_eq!([low::<Level>(&High), low::<Level>(&Low)], [int(30), int(1)]);
  there_and_back::<Level>(&[High, Low]);
  assert_eq!(Level::lift(int(2)), Err(BadValue::Unknown(of)));
  assert_eq!(Level::read(text("HIGH")), Ok(High));
}

/// By its names, in an order.
#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(store = name, ops = ordered)]
enum Stage {
  Draft,
  Sent,
}

/// A number whose type does not say what it holds.
struct Bare;

impl Scalar for Bare {
  type Value = u8;
  type Kind = cribble::kind::Number;
  type Ops = ops::Ordered;

  fn lower(v: &u8) -> Number<'_> {
    Number::int((*v).into())
  }
}

impl<A> LiftIn<A> for Bare {
  fn lift_in(v: ValueRef<'_>, _: &A) -> Result<u8, BadValue> {
    <u8 as Lift>::lift(v)
  }
}

#[derive(cribble::Entity)]
#[cribble(unguarded)]
struct Job {
  #[cribble(key)]
  id: i64,
  level: Level,
  weight: open::Number,
  stage: Stage,
  #[cribble(as = Bare)]
  bare: u8,
}

/// The longest value of an enum is known from its type, so that a page token has room for it.
#[test]
fn a_client_sorts_by_an_enum_of_each_store() {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let by = |key: SortKey<Job>| gate.check(Request::list().order([key])).map(drop);
  assert_eq!(by(Job::LEVEL.asc()), Ok(()));
  assert_eq!(by(Job::WEIGHT.desc()), Ok(()));
  assert_eq!(by(Job::STAGE.asc()), Ok(()));
  // a number has no `max` to be given: what it lacks is in its codec
  let why = by(Job::BARE.asc()).unwrap_err();
  assert!(matches!(why, Rejection::NoLargest(_)), "{why}");
  assert_eq!(
    why.to_string(),
    "`Job.bare` states no longest value, which a page token needs: \
     state `HOLDS` in the codec of its type"
  )
}

mod open {
  use super::*;

  #[derive(Clone, Debug, PartialEq, cribble::Scalar)]
  #[cribble(store = number, ops = ordered)]
  pub enum Number {
    #[cribble(number = 1)]
    Todo,
    #[cribble(unknown)]
    Other(u32),
  }

  #[derive(Clone, Debug, PartialEq, cribble::Scalar)]
  #[cribble(store = name)]
  pub enum Name {
    #[cribble(unknown)]
    Other(String),
    Todo,
  }

  /// Its catch-all has no name for a column.
  #[derive(Clone, Debug, PartialEq, cribble::Scalar)]
  #[cribble(store = name, name = "part")]
  pub enum Part {
    Todo,
    #[cribble(unknown)]
    Other(u32),
  }
}

#[test]
fn an_open_enum_keeps_what_it_does_not_know() {
  use open::*;
  assert_eq!(low::<open::Number>(&open::Number::Other(9)), int(9));
  there_and_back::<open::Number>(&[open::Number::Todo, open::Number::Other(9)]);
  assert_eq!(open::Number::lift(int(1)), Ok(open::Number::Todo));
  assert_eq!(open::Number::lift(int(-1)), Err(BadValue::Range));
  assert!(open::Number::ENUM.unwrap().is_open());

  assert_eq!(names(Name::ENUM.unwrap()), ["todo"]);
  assert_eq!(Name::LENGTH, Length::UNSTATED);
  there_and_back::<Name>(&[
    Name::Todo,
    Name::Other(LONG.into()),
    Name::Other("\0".into()),
  ]);
  assert_eq!(Name::read(text("Todo")), Ok(Name::Other("Todo".into())));

  assert_eq!(Part::LENGTH, Length::at_most(4));
  assert_eq!(low::<Part>(&Part::Other(9)), text(NO_NAME));
  assert_eq!(
    Part::storable(&Part::Other(9)),
    Err(Unstorable::no_name("part", 9))
  );
  assert_eq!(Part::storable(&Part::Todo), Ok(()));
  assert_eq!(
    Part::lift(text("done")),
    Err(BadValue::Unknown(Part::ENUM.unwrap()))
  );
}

#[derive(Clone, cribble::Scalar)]
#[cribble(allocator = A, store = name)]
enum Sort<A: Allocator = Global> {
  Bug,
  #[cribble(unknown)]
  Other(Utf8Bytes<A>),
}

#[test]
fn an_enum_over_an_allocator_is_made_in_its_memory() {
  let memory = Metered::granting_all();
  let made = <Sort<&Metered>>::lift_in(text(LONG), &&memory).unwrap();
  assert!(memory.asked() > 0 && memory.held() > 0);
  assert_eq!(low::<Sort<&Metered>>(&made), text(LONG));
  assert!(matches!(
    <Sort<&Metered>>::lift_in(text("bug"), &&memory),
    Ok(Sort::Bug)
  ));
  let none = Metered::granting(0);
  let refused = <Sort<&Metered>>::lift_in(text(LONG), &&none);
  assert_eq!(refused.err(), Some(BadValue::OutOfMemory));
  // the names stand once, for every memory
  let of = <Sort>::ENUM.unwrap();
  assert!(std::ptr::eq(of, <Sort<&Metered>>::ENUM.unwrap()) && of.is_open());
  // one memory's value is an operand for another's
  let lent = <Sort as Borrows<Sort<&Metered>>>::lower_borrowed(&made);
  assert_eq!(lent, LONG);
}

// ---- newtypes

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct UserId(i64);

#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
#[cribble(borrows = inner)]
struct Nick {
  text: String,
}

/// A tag tells ids of two types apart, and is no part of the value.
#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(ops = equal)]
struct Id<T>(#[cribble(skip)] PhantomData<fn() -> T>, u32);

/// Over a bare parameter, which the type bounds itself.
#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
struct Tagged<T: Scalar<Value = T>>(T);

/// It is borrowed as what it holds, and not as itself.
#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
#[cribble(borrows = inner)]
struct Told<T: Scalar<Value = T>>(T);

trait Spoken {
  type By: Scalar<Value = Self::By>;
}

impl Spoken for () {
  type By = String;
}

/// So are what a trait names for a parameter, and a codec that is one.
#[derive(cribble::Scalar)]
#[cribble(borrows = inner)]
struct Named<T: Spoken>(T::By);

#[derive(cribble::Scalar)]
#[cribble(borrows = inner)]
struct Read<C: Scalar<Value = String>>(#[cribble(as = C)] String, #[cribble(skip)] PhantomData<C>);

/// Nobody can ask for it.
#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
#[cribble(ops = opaque)]
struct Secret(String);

/// An enum under another name is an enum still.
#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct Phase(State);

#[test]
fn a_newtype_is_what_it_holds() {
  assert_eq!(low::<UserId>(&UserId(-7)), int(-7));
  assert_eq!(
    (UserId::HOLDS, UserId::LENGTH),
    (Holds::signed(64), Length::UNSTATED)
  );
  assert_eq!(ops_of::<UserId>(), ops_of::<i64>());
  there_and_back::<UserId>(&[UserId(-7), UserId(i64::MAX)]);
  // an input may write what the inside takes, and no more of it is stored
  assert_eq!(UserId::read(text("7.0")), Ok(UserId(7)));
  assert!(UserId::lift(text("7.0")).is_err());

  let nick = |text: &str| Nick { text: text.into() };
  there_and_back::<Nick>(&[nick(""), nick(LONG)]);
  assert_eq!(<Nick as Borrows<str>>::lower_borrowed(LONG), LONG);
  assert_eq!(<Nick as Borrows<&str>>::storable_borrowed(&LONG), Ok(()));

  there_and_back::<Id<State>>(&[Id(PhantomData, 0), Id(PhantomData, u32::MAX)]);
  assert_eq!(
    ops_of::<Id<State>>(),
    <ops::Equal as ops::OpsOn<kind::Number>>::SET
  );
  assert_eq!(
    ops_of::<Secret>(),
    <ops::Opaque as ops::OpsOn<kind::Text>>::SET
  );
  there_and_back::<Secret>(&[Secret(LONG.into())]);
  there_and_back::<Tagged<UserId>>(&[Tagged(UserId(3))]);
  assert_eq!(Phase::ENUM.map(EnumMeta::name), Some("state"));
  there_and_back::<Phase>(&[Phase(State::Todo), Phase(State::InReview)]);
  assert_eq!(Phase::read(text("DONE")), Ok(Phase(State::Finished)));
}

/// Another crate's type, which knows nothing of cribble.
mod foreign {
  #[derive(Clone, Copy, Debug, PartialEq)]
  pub struct Stamp(pub i64);
}

/// And the type that speaks for it.
struct Seconds;

impl Scalar for Seconds {
  type Value = foreign::Stamp;
  type Kind = kind::Time;
  type Ops = ops::Ordered;

  fn lower(v: &foreign::Stamp) -> Nanos {
    Nanos::new(i128::from(v.0) * 1_000_000_000)
  }
}

impl<A> LiftIn<A> for Seconds {
  fn lift_in(v: ValueRef<'_>, _: &A) -> Result<foreign::Stamp, BadValue> {
    let ValueRef::Time(v) = v else {
      return Err(BadValue::Form("an instant"));
    };
    let v = i64::try_from(v.get() / 1_000_000_000).map_err(|_| BadValue::Range)?;
    Ok(foreign::Stamp(v))
  }
}

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct Birth(#[cribble(as = Seconds)] foreign::Stamp);

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct Digest(#[cribble(bytes)] [u8; 4]);

#[derive(Clone, Debug, PartialEq, cribble::Scalar)]
#[cribble(borrows = inner)]
struct Payload(#[cribble(bytes)] Vec<u8>);

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
struct Fixed<const N: usize>(#[cribble(bytes)] [u8; N]);

#[test]
fn a_word_says_how_the_inside_is_read() {
  there_and_back::<Birth>(&[Birth(foreign::Stamp(-5)), Birth(foreign::Stamp(1 << 40))]);
  assert_eq!(
    low::<Birth>(&Birth(foreign::Stamp(2))),
    ValueRef::Time(Nanos::new(2_000_000_000))
  );
  there_and_back::<Digest>(&[Digest([0, 1, 2, 255])]);
  assert_eq!(Digest::LENGTH, Length::exactly(4));
  assert_eq!(<Fixed<16>>::LENGTH, Length::exactly(16));
  assert_eq!(low::<Digest>(&Digest([9; 4])), ValueRef::Bytes(&[9; 4]));
  assert_eq!(Digest::lift(ValueRef::Bytes(&[9; 5])), Err(BadValue::Range));
  there_and_back::<Payload>(&[Payload(vec![]), Payload(vec![7; 100])]);
  assert_eq!(Payload::LENGTH, Length::UNSTATED);
  assert_eq!(<Payload as Borrows<[u8]>>::lower_borrowed(&[1, 2]), [1, 2]);
}

#[derive(Clone, cribble::Scalar)]
#[cribble(allocator = A, borrows = inner)]
struct AccountId<A: Allocator = Global>(Utf8Bytes<A>);

/// It is compared and no more, whatever memory it lies in.
#[derive(Clone, cribble::Scalar)]
#[cribble(allocator = A, ops = equal)]
struct Handle<A: Allocator = Global>(Utf8Bytes<A>);

/// Bounds that stand beside the parameter hold for each memory, too.
#[derive(Clone, cribble::Scalar)]
#[cribble(allocator = A)]
struct Slug<T, A = Global>(Utf8Bytes<A>, #[cribble(skip)] PhantomData<T>)
where
  A: Allocator,
  T: Of<A>;

trait Of<A> {}

impl<A> Of<A> for () {}

#[test]
fn a_newtype_over_an_allocator_is_made_in_its_memory() {
  let memory = Metered::granting_all();
  let made = <AccountId<&Metered>>::lift_in(text(LONG), &&memory).unwrap();
  assert!(memory.held() > 0);
  let none = Metered::granting(0);
  let refused = <AccountId<&Metered>>::read_in(text(LONG), &&none);
  assert_eq!(refused.err(), Some(BadValue::OutOfMemory));
  // its own values from another memory, and what a text borrows
  assert_eq!(
    <AccountId as Borrows<AccountId<&Metered>>>::lower_borrowed(&made),
    LONG
  );
  assert_eq!(
    <AccountId<&Metered> as Borrows<str>>::lower_borrowed("ada"),
    "ada"
  );
  assert_eq!(ops_of::<Handle<&Metered>>(), ops_of::<State>());
  let slug = <Slug<(), &Metered>>::lift_in(text(LONG), &&memory).unwrap();
  assert_eq!(
    <Slug<()> as Borrows<Slug<(), _>>>::lower_borrowed(&slug),
    LONG
  );
}

/// A client sends values of the type, and they are asked for where they lie.
#[test]
fn a_scalar_borrows_its_own_values() {
  fn own<K: Borrows<K> + Scalar<Value = K>>(v: &K) -> ValueRef<'_> {
    assert_eq!(K::storable_borrowed(v), K::storable(v));
    K::lower_borrowed(v).into()
  }
  assert_eq!(own(&UserId(3)), int(3));
  assert_eq!(own(&Id::<()>(PhantomData, 3)), int(3));
  assert_eq!(own(&Nick { text: LONG.into() }), text(LONG));
  assert_eq!(own(&State::Finished), text("done"));
  assert_eq!(own(&Phase(State::Todo)), text("todo"));
  assert_eq!(own(&Rights::READ), int(1));
  assert_eq!(own(&Tagged(UserId(3))), int(3));
  // a parameter lends what it does, and nobody can tell that this is not the type itself
  assert_eq!(<Told<String> as Borrows<str>>::lower_borrowed(LONG), LONG);
  assert_eq!(<Named<()> as Borrows<str>>::lower_borrowed(LONG), LONG);
  assert_eq!(<Read<String> as Borrows<str>>::lower_borrowed(LONG), LONG);
  assert_eq!(
    <Told<UserId> as Borrows<UserId>>::lower_borrowed(&UserId(3)),
    Number::int(3)
  )
}

// ---- flags

#[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
#[cribble(flags(READ = 1, WRITE = 0b10, ADMIN = 0x40))]
struct Rights(u8);

#[test]
fn a_set_of_flags_declares_its_bits() {
  assert_eq!(
    [Rights::READ, Rights::WRITE, Rights::ADMIN],
    [1, 2, 0x40].map(Rights)
  );
  assert_eq!(Rights::HOLDS, Holds::flags(0x43));
  assert_eq!(
    ops_of::<Rights>(),
    <ops::Flags as ops::OpsOn<kind::Number>>::SET
  );
  there_and_back::<Rights>(&[Rights(0), Rights(3), Rights::ADMIN]);
}

// ---- where they stand

/// What a derive writes is not what a crate's own lints are for.
mod quiet {
  #![deny(
    warnings,
    missing_docs,
    unreachable_pub,
    unused_qualifications,
    unused_results
  )]
  #![deny(
    single_use_lifetimes,
    elided_lifetimes_in_paths,
    trivial_casts,
    unsafe_code
  )]

  /// An old one.
  #[deprecated]
  #[derive(cribble::Scalar)]
  #[cribble(store = name)]
  pub(crate) enum Old {
    /// Nobody writes it.
    #[deprecated]
    Never,
    /// Anything else.
    #[cribble(unknown)]
    Other(String),
  }

  /// An old number, which is compared and no more.
  #[deprecated]
  #[derive(cribble::Scalar)]
  #[cribble(ops = equal)]
  pub(crate) struct Count(#[deprecated] i64);

  /// An old set.
  #[deprecated]
  #[derive(cribble::Scalar)]
  #[cribble(flags(ONE = 1, NOBODY_SAYS = 2))]
  pub(crate) struct Bits(#[deprecated] u64);
}

#[test]
#[allow(deprecated)]
fn an_old_type_is_a_type_still() {
  assert_eq!(low::<quiet::Old>(&quiet::Old::Never), text("never"));
  assert_eq!(low::<quiet::Bits>(&quiet::Bits::ONE), int(1));
  let count = quiet::Count::lift(int(3)).unwrap();
  assert_eq!(low::<quiet::Count>(&count), int(3));
}

mod elsewhere {
  /// cribble under another name, as a crate that hands it on has it.
  pub mod kept {
    pub use cribble as queries;
  }

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(crate = self::kept::queries)]
  #[allow(non_camel_case_types)]
  pub enum r#type {
    r#fn,
    Other,
  }
}

/// A macro of the user's, which has names of its own beside those that it is given.
macro_rules! written {
  ($id:ident($inside:ty), $set:ident($of:ty) { $flag:ident = $bits:literal }, $list:ident { $value:ident, $($other:ident($held:ty))? }) => {
    #[derive(Clone, Debug, PartialEq, cribble::Scalar)]
    #[cribble(ops = equal)]
    struct $id($inside);

    #[derive(Clone, Debug, PartialEq, cribble::Scalar)]
    #[cribble(flags($flag = $bits))]
    struct $set($of);

    #[derive(Clone, Debug, PartialEq, cribble::Scalar)]
    #[cribble(store = name)]
    enum $list {
      $value,
      $(#[cribble(unknown)] $other($held),)?
    }
  };
}

written!(Email(String), Doors(u16) { FRONT = 0x1 }, Country { De, Other(String) });
written!(Phone(String), Lights(u16) { HALL = 0x2 }, Side { Left, });

#[test]
fn a_macro_may_write_the_type() {
  there_and_back::<Email>(&[Email(LONG.into())]);
  there_and_back::<Phone>(&[Phone(LONG.into())]);
  there_and_back::<Doors>(&[Doors::FRONT]);
  there_and_back::<Lights>(&[Lights::HALL]);
  there_and_back::<Country>(&[Country::De, Country::Other("nl".into())]);
  there_and_back::<Side>(&[Side::Left]);
}

#[test]
fn a_name_that_rust_keeps_is_a_name_like_any_other() {
  let of = <elsewhere::r#type as Scalar>::ENUM.unwrap();
  assert_eq!((of.name(), names(of)), ("type", vec!["fn", "other"]));
  // and a type may stand in a function
  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  struct Inner(bool);
  there_and_back::<Inner>(&[Inner(true), Inner(false)]);
}

/// A path of such a type has the operators that its words left.
struct Row;

impl Row {
  const ID: Path<Row, UserId> = Path::new(0);
  const TAG: Path<Row, Id<State>> = Path::new(1);
  const RIGHTS: Path<Row, Rights> = Path::new(2);
  const DATA: Path<Row, Payload> = Path::new(3);
  const DIGEST: Path<Row, Blob<[u8; 4]>> = Path::new(4);
  const BYTES: Path<Row, Blob<Bytes>> = Path::new(5);
}

#[test]
fn a_path_is_asked_with_the_values_of_the_type() {
  let _ = Row::ID.lt(UserId(7)).and(Row::TAG.eq(Id(PhantomData, 7)));
  let _ = Row::RIGHTS
    .has_all(Rights::READ)
    .and(Row::DATA.borrowed().eq(&[1u8, 2]));
  let _ = Row::DIGEST
    .eq([1, 2, 3, 4])
    .and(Row::BYTES.borrowed().eq(&vec![1u8]));
}

#[test]
fn catch_all_refuses_known_variant_names_and_numbers() {
  #[derive(Clone, Debug, PartialEq, cribble::Scalar)]
  #[cribble(store = name)]
  enum OpenName {
    Done,
    #[cribble(unknown)]
    Other(String),
  }

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(store = number)]
  enum OpenNumber {
    #[cribble(number = 7)]
    High,
    #[cribble(unknown)]
    Other(u32),
  }

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Task {
    #[cribble(key)]
    id: i64,
    name_state: OpenName,
    num_state: OpenNumber,
  }

  assert_eq!(
    OpenName::storable(&OpenName::Other(String::from("done"))),
    Err(Unstorable::known("OpenName", "done"))
  );
  // Open enums stored by name are case-sensitive, so different case is distinct.
  assert_eq!(
    OpenName::storable(&OpenName::Other(String::from("DONE"))),
    Ok(())
  );
  assert_eq!(
    OpenName::storable(&OpenName::Other(String::from("future"))),
    Ok(())
  );

  assert_eq!(
    OpenNumber::storable(&OpenNumber::Other(7)),
    Err(Unstorable::known("OpenNumber", "high"))
  );
  assert_eq!(OpenNumber::storable(&OpenNumber::Other(99)), Ok(()));

  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let err_name = gate
    .check(
      Request::<Task>::list().filter(Task::NAME_STATE.eq(OpenName::Other(String::from("done")))),
    )
    .unwrap_err();
  assert!(matches!(
    err_name,
    Rejection::Unstorable(why) if why.why() == Unstorable::known("OpenName", "done")
  ));
  let err_num = gate
    .check(Request::<Task>::list().filter(Task::NUM_STATE.eq(OpenNumber::Other(7))))
    .unwrap_err();
  assert!(matches!(
    err_num,
    Rejection::Unstorable(why) if why.why() == Unstorable::known("OpenNumber", "high")
  ));
}

#[test]
fn flags_refuse_undeclared_bits_and_accept_zero() {
  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(flags(READ = 1, WRITE = 2))]
  struct SignedFlags(i32);

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(flags(READ = 1))]
  struct WideFlags(u128);

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(flags(READ = 1, WRITE = 2))]
  struct SmallFlags(u8);

  #[derive(cribble::Entity)]
  #[cribble(unguarded)]
  struct Doc {
    #[cribble(key)]
    id: i64,
    rights: Rights,
  }

  #[derive(Default)]
  struct DocFilter {
    rights: Presence<Flags<Rights>>,
  }

  impl FilterInput for DocFilter {
    type Of = Doc;

    fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Doc, A>) {
      r.member(Doc::RIGHTS, &self.rights);
    }
  }

  let undeclared = Rights(4);
  assert_eq!(
    Rights::storable(&undeclared),
    Err(Unstorable::undeclared_bits("Rights"))
  );
  assert_eq!(Rights::lift(int(4)), Err(BadValue::Range));
  assert_eq!(Rights::read(int(4)), Err(BadValue::Range));
  assert_eq!(Rights::read(text("4")), Err(BadValue::Range));

  // Zero and declared combinations pass everywhere.
  assert_eq!(Rights::storable(&Rights(0)), Ok(()));
  assert_eq!(Rights::lift(int(0)), Ok(Rights(0)));
  assert_eq!(Rights::read(int(0)), Ok(Rights(0)));
  assert_eq!(Rights::storable(&Rights(0x41)), Ok(()));
  assert_eq!(Rights::lift(int(0x41)), Ok(Rights(0x41)));

  // Signed negative, u8 octet, and u128 high bits are also checked without truncation.
  assert_eq!(
    SignedFlags::storable(&SignedFlags(-1)),
    Err(Unstorable::undeclared_bits("SignedFlags"))
  );
  assert_eq!(SignedFlags::lift(int(-1)), Err(BadValue::Range));
  assert_eq!(SignedFlags::storable(&SignedFlags(0)), Ok(()));
  assert_eq!(
    WideFlags::storable(&WideFlags(1u128 << 64)),
    Err(Unstorable::undeclared_bits("WideFlags"))
  );
  assert_eq!(
    WideFlags::lift(ValueRef::Number(Number::wide(&(1u128 << 64)))),
    Err(BadValue::Range)
  );
  assert_eq!(
    SmallFlags::storable(&SmallFlags(4)),
    Err(Unstorable::undeclared_bits("SmallFlags"))
  );
  assert_eq!(SmallFlags::lift(int(4)), Err(BadValue::Range));
  assert_eq!(SmallFlags::lift(int(0)), Ok(SmallFlags(0)));

  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  for filter in [
    Doc::RIGHTS.eq(undeclared),
    Doc::RIGHTS.ne(undeclared),
    Doc::RIGHTS.is_in([undeclared]),
    Doc::RIGHTS.not_in([undeclared]),
    Doc::RIGHTS.has_all(undeclared),
  ] {
    let err = gate
      .check(Request::<Doc>::list().filter(filter))
      .unwrap_err();
    assert!(matches!(err, Rejection::UndeclaredBits(_)), "{err:?}");
  }
  let input_eq = DocFilter {
    rights: Presence::Value(Flags::default().with_eq(undeclared)),
  };
  let err = gate.check(gate.read(&input_eq)).unwrap_err();
  assert!(matches!(err, Rejection::UndeclaredBits(_)), "{err:?}");

  // Zero works in filters and inputs alike.
  assert!(
    gate
      .check(Request::<Doc>::list().filter(Doc::RIGHTS.eq(Rights(0))))
      .is_ok()
  );
  let input_zero = DocFilter {
    rights: Presence::Value(Flags::default().with_eq(Rights(0))),
  };
  assert!(gate.check(gate.read(&input_zero)).is_ok());
}

#[test]
fn model_raw_variant_matches_derived_neutral_name() {
  use cribble_codegen::scalar_enum;
  use cribble_model::{EnumModel, EnumValue as ModelEnumValue, Options};
  use proc_macro2::TokenStream;

  let value = ModelEnumValue::new("r#type");
  assert_eq!((value.name(), value.variant()), ("type", "r#type"));
  let model = EnumModel::new("kind", "crate", vec![value]).with_rust("r#kind");
  assert_eq!(
    (model.name(), model.path()),
    ("kind", String::from("crate::r#kind"))
  );
  let emitted = TokenStream::from(scalar_enum(&model, &Options::new()).unwrap()).to_string();
  assert!(emitted.contains("\"type\""), "{emitted}");
  assert!(!emitted.contains("\"r#type\""), "{emitted}");
  assert!(emitted.contains("r#type"), "{emitted}");
  assert!(emitted.contains("r#kind"), "{emitted}");
}

#[test]
fn fn_ptr_bounds_const_self_and_unsized_allocator_work_in_scalar_derives() {
  trait Accept<T> {}
  impl<A: Allocator> Accept<fn(&A) -> &A> for i64 {}

  #[derive(cribble::Scalar)]
  #[cribble(allocator = A)]
  struct FnPtrBound<T: Scalar<Value = T> + LiftIn<A> + Accept<fn(&A) -> &A>, A: Allocator = Global>(
    T,
    #[cribble(skip)] PhantomData<A>,
  )
  where
    fn(&Self): Copy;

  let v = FnPtrBound::<i64, &Metered>(5, PhantomData);
  assert_eq!(
    <FnPtrBound<i64, Global> as Borrows<FnPtrBound<i64, &Metered>>>::lower_borrowed(&v),
    Number::int(5)
  );

  #[derive(cribble::Scalar)]
  #[cribble(store = name, allocator = A)]
  enum FnPtrEnum<A: Allocator = Global>
  where
    fn(&Self): Copy,
  {
    Ready,
    #[cribble(unknown)]
    Other(Utf8Bytes<A>),
  }

  let arena = Metered::granting(256);
  let lifted = FnPtrEnum::<&Metered>::lift_in(text("ready"), &&arena).unwrap();
  assert_eq!(
    <FnPtrEnum<Global> as Borrows<FnPtrEnum<&Metered>>>::lower_borrowed(&lifted),
    "ready"
  );

  #[derive(cribble::Scalar)]
  #[cribble(allocator = A)]
  struct UnsizedAllocNewtype<A: Allocator + ?Sized = Global>(i64, #[cribble(skip)] PhantomData<A>);

  assert!(matches!(
    UnsizedAllocNewtype::<Global>::lift(int(3)),
    Ok(UnsizedAllocNewtype(3, _))
  ));

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(ops = equal)]
  struct FixedBytes(#[cribble(bytes)] [u8; Self::WIDTH]);

  impl FixedBytes {
    const WIDTH: usize = 4;
  }

  assert_eq!(
    FixedBytes::lift(ValueRef::Bytes(&[1, 2, 3, 4])),
    Ok(FixedBytes([1, 2, 3, 4]))
  );
}

#[test]
fn generic_newtype_narrowed_ops_self_bounds_raw_attr_and_assoc_alloc() {
  // Generic newtype narrowing operators compiles without extra `OpsOn<T::Kind>` bounds.
  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  #[cribble(ops = equal)]
  struct GenericId<T: Scalar<Value = T, Ops = ops::Ordered>>(T);

  assert!(ops_of::<GenericId<i64>>().eq());
  assert!(!ops_of::<GenericId<i64>>().ord());
  assert_eq!(GenericId::<i64>::lift(int(9)), Ok(GenericId(9)));

  // `Self` in `where` clauses and parameter bounds works in enum and newtype derives.
  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  enum SelfBoundedEnum
  where
    Self: 'static,
  {
    Ready,
  }

  assert_eq!(
    SelfBoundedEnum::lift(text("ready")),
    Ok(SelfBoundedEnum::Ready)
  );

  trait WrapSelf<T> {}
  trait Marker {}
  impl WrapSelf<SelfBoundedWrap<i64>> for i64 {}
  impl Marker for SelfBoundedWrap<i64> {}

  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  struct SelfBoundedWrap<T: Scalar<Value = T> + WrapSelf<Self>>(T)
  where
    Self: Marker;

  assert_eq!(SelfBoundedWrap::<i64>::lift(int(4)), Ok(SelfBoundedWrap(4)));

  // Allocator renaming preserves associated type names matching the allocator parameter.
  trait Family {
    type Alloc;
  }

  impl Family for Global {
    type Alloc = Global;
  }

  impl<'a> Family for &'a Metered {
    type Alloc = &'a Metered;
  }

  #[derive(cribble::Scalar)]
  #[cribble(allocator = Alloc)]
  struct Boxed<Alloc: Allocator + Family<Alloc = Alloc> = Global>(Utf8Bytes<Alloc>);

  let arena = Metered::granting(1024);
  let lifted = Boxed::<&Metered>::lift_in(text(LONG), &&arena).unwrap();
  assert_eq!(
    <Boxed<Global> as Borrows<Boxed<&Metered>>>::lower_borrowed(&lifted),
    LONG
  );

  // Raw `#[r#cribble(...)]` attributes are parsed like `#[cribble(...)]`.
  #[derive(Clone, Copy, Debug, PartialEq, cribble::Scalar)]
  enum RawAttrState {
    #[r#cribble(name = "finished")]
    Done,
  }

  assert_eq!(RawAttrState::lower(&RawAttrState::Done), "finished");
  assert_eq!(RawAttrState::ENUM.unwrap().values()[0].name(), "finished");
}

// ---- what must not compile

#[cfg(case_a_value_without_a_number)]
#[derive(cribble::Scalar)]
#[cribble(store = number)]
enum Weight {
  #[cribble(number = 1)]
  Light,
  Heavy,
}

#[cfg(case_a_word_that_is_none)]
#[derive(cribble::Scalar)]
enum Weight {
  #[cribble(nmae = "light")]
  Light,
}

#[cfg(case_a_catch_all_of_no_name)]
#[derive(cribble::Scalar)]
#[cribble(store = name)]
enum Weight {
  Light,
  #[cribble(unknown)]
  Other(bool), // the catch-all
}

#[cfg(case_a_catch_all_of_no_number)]
#[derive(cribble::Scalar)]
#[cribble(store = number)]
enum Weight {
  #[cribble(number = 1)]
  Light,
  #[cribble(unknown)]
  Other(String), // the catch-all
}

#[cfg(case_a_field_that_is_no_scalar)]
#[derive(cribble::Scalar)]
struct Seen(foreign::Stamp); // the field

#[cfg(case_a_codec_of_another_type)]
#[derive(cribble::Scalar)]
struct Seen(#[cribble(as = Seconds)] i64);

#[cfg(case_bytes_of_a_text)]
#[derive(cribble::Scalar)]
struct Raw(#[cribble(bytes)] String); // no bytes

#[cfg(case_a_search_in_numbers)]
#[derive(cribble::Scalar)]
#[cribble(ops = textual)] // of a number
struct Count(i64);

#[cfg(case_a_search_in_an_enum)]
#[derive(cribble::Scalar)]
#[cribble(ops = textual)] // of an enum
struct Step(State);

#[cfg(case_an_order_over_none)]
#[derive(cribble::Scalar)]
#[cribble(ops = ordered)] // over none
struct Known(Secret);

#[cfg(case_an_order_over_a_parameter)]
mod over_a_parameter {
  use super::*;

  #[derive(cribble::Scalar)]
  #[cribble(ops = ordered)] // over a parameter
  struct Kept<T>(Secret, #[cribble(skip)] PhantomData<T>);

  // told as soon as something asks for its metadata, as every member does
  const _: Option<&EnumMeta> = <Kept<u8>>::ENUM;
}

#[cfg(case_all_bits_over_an_i64)]
#[derive(cribble::Scalar)]
#[cribble(all_bits)] // of a sign
struct Hash(i64);

#[cfg(case_all_bits_over_a_parameter)]
mod all_bits_over_a_parameter {
  use super::*;

  #[derive(cribble::Scalar)]
  #[cribble(all_bits)]
  struct Hash<T: Scalar<Value = T>>(T);

  // told as soon as something asks what it holds, as every member does
  const _: Holds = <Hash<u32>>::HOLDS;
}

#[cfg(case_a_field_without_a_default)]
#[derive(cribble::Scalar)]
struct Dated(i64, #[cribble(skip)] foreign::Stamp);

#[cfg(case_flags_of_a_text)]
#[derive(cribble::Scalar)]
#[cribble(flags(READ = 1))] // of a text
struct Roles(String);

#[cfg(case_a_flag_that_is_too_wide)]
#[derive(cribble::Scalar)]
#[cribble(flags(READ = 1, WIDE = 0x100))]
struct Roles(u8);

#[cfg(case_a_newtype_that_borrows_unasked)]
const UNASKED: fn(&str) -> &str = <Secret as Borrows<str>>::lower_borrowed;

#[cfg(case_borrowed_bytes_of_one_length)]
#[test]
fn of_one_length() {
  let _ = Row::DIGEST.borrowed().eq(&[1u8, 2]);
}

#[cfg(case_made_on_the_heap_alone)]
fn on_the_heap_alone(memory: &Metered) {
  let _ = <Nick as LiftIn<&Metered>>::lift_in(text(LONG), &memory);
}

#[cfg(case_an_operator_that_was_left_out)]
fn left_out() {
  let _ = Row::TAG.lt(Id(PhantomData, 7));
}

#[cfg(case_earlier_name_collides_after_case_folding)]
#[derive(cribble::Scalar)]
enum CaseClash {
  #[cribble(was = "OPEN")]
  Pending,
  Open,
}

#[cfg(case_text_ops_on_number)]
fn text_ops_on_number() {
  fn need<K: kind::Kind, O: ops::OpsOn<K>>() {}
  need::<kind::Number, ops::Textual>();
}

#[cfg(case_bits_ops_on_text)]
fn bits_ops_on_text() {
  fn need<K: kind::Kind, O: ops::OpsOn<K>>() {}
  need::<kind::Text, ops::Flags>();
}

#[cfg(case_suffixed_name_literal)]
#[derive(cribble::Scalar)]
enum SuffixedName {
  #[cribble(name = "done"typo)]
  Done,
}

#[cfg(case_suffixed_was_literal)]
#[derive(cribble::Scalar)]
enum SuffixedWas {
  #[cribble(was = "old"junk)]
  Done,
}

#[cfg(case_enum_non_allocator)]
#[derive(cribble::Scalar)]
#[cribble(allocator = A)] // enum non-alloc
enum BadEnumAlloc<A = Global> {
  Ready,
}

#[cfg(case_newtype_non_allocator)]
#[derive(cribble::Scalar)]
#[cribble(allocator = A)] // newtype non-alloc
struct BadNewtypeAlloc<A = Global>(i64, #[cribble(skip)] PhantomData<A>);

#[cfg(case_enum_written_raw_name)]
#[derive(cribble::Scalar)]
#[cribble(name = "r#State")]
enum RawNamedEnum {
  Ready,
}

#[cfg(case_enum_written_raw_was)]
#[derive(cribble::Scalar)]
#[cribble(was = "r#Status")]
enum RawWasEnum {
  Ready,
}

#[cfg(case_variant_written_raw_name)]
#[derive(cribble::Scalar)]
enum RawNamedVariant {
  #[cribble(name = "r#done")]
  Done,
}

#[cfg(case_variant_written_raw_was)]
#[derive(cribble::Scalar)]
enum RawWasVariant {
  #[cribble(was = "r#old")]
  Done,
}
