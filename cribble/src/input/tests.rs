//! The inputs as they stand here, held against `cribble_model::inputs`, which generators read.
use super::{Span, *};
use crate::{
  Borrows, FilterInput, Nullable, Scalar, Set, Unstorable, Whole, fixture::entities::*, kind, ops,
  read::Reader,
};
use cribble_model::{Of, WORDS, inputs};
use std::{format, rc::Rc, string::String};

/// The fields of an input, their wire names, and their types, as they are written.
pub(super) trait Listed {
  const FIELDS: &'static [(&'static str, &'static str, &'static str)];
}

/// Nothing is known of it.
struct Opaque;

/// The type of a field, as the facts have it.
fn written(of: Of, params: &[&str]) -> String {
  match of {
    Of::Param(n) => params[usize::from(n)].into(),
    Of::List(n) => format!("Vec<{}, A>", params[usize::from(n)]),
    Of::Text => "Utf8Bytes<A>".into(),
    Of::Flag => "bool".into(),
    Of::Int => "i32".into(),
    Of::Shared(of) => {
      let mut args: Vec<_> = of.args().iter().map(|of| written(*of, params)).collect();
      if of.name() == "Ordered" {
        args.push("A".into())
      }
      format!("{}<{}>", of.name(), args.join(", "))
    }
    of => panic!("{of:?}"),
  }
}

#[test]
fn the_structs_are_the_facts() {
  macro_rules! listed {
    ($($n:ident<$($p:ident),+>)+) => {
      [$((stringify!($n), &[$(stringify!($p)),+][..], <$n<$(listed!(@ $p)),+>>::FIELDS)),+]
    };
    (@ $p:ident) => { Opaque };
  }
  let here = listed! {
    Each<F> EachOrNull<F> Equal<T> EqualOrNull<T> Flags<T> FlagsOrNull<T> Items<T, F>
    ItemsOrNull<T, F> Matching<T> MatchingOrNull<T> Ordered<T> OrderedOrNull<T> Span<T> Stretch<T>
    StretchOrNull<T> Textual<T> TextualOrNull<T> To<F>
  };
  let mut facts = inputs().iter();
  for (name, params, fields) in here {
    let input = facts.next().unwrap();
    assert_eq!((input.name(), input.params()), (name, params));
    let fields: Vec<_> = fields
      .iter()
      .map(|(name, wire, of)| (*name, *wire, of.replace(' ', "")))
      .collect();
    let facts: Vec<_> = input
      .fields()
      .map(|field| {
        (
          field.rust(),
          field.wire(),
          written(field.of(), params).replace(' ', ""),
        )
      })
      .collect();
    assert_eq!(fields, facts, "{name}")
  }
  assert!(facts.next().is_none());
  let words = [
    format!("{:?}", [Direction::Asc, Direction::Desc]),
    format!("{:?}", [Nulls::First, Nulls::Last]),
  ];
  for (here, facts) in words.iter().zip(WORDS) {
    let there: Vec<_> = facts.values().iter().map(|(rust, _)| *rust).collect();
    assert_eq!(*here, format!("[{}]", there.join(", ")))
  }
}

#[test]
fn an_input_asks_nothing_of_its_operands() {
  // what is in it is neither `Clone` nor `Debug`, and the text does not tell that it is there
  let mut input = EqualOrNull::<Opaque>::default();
  assert_eq!(format!("{input:?}"), "EqualOrNull");
  assert!(input.eq().is_absent() && input.is_in().is_absent());
  input = input.with_eq(Opaque).with_ne(Presence::Null);
  input
    .set_is_null(false)
    .set_not_in(std::vec![Opaque, Opaque]);
  assert_eq!(
    format!("{input:?}"),
    "EqualOrNull { is_null: .., eq: .., ne: null, not_in: .. }"
  );
  input.set_eq(Presence::Absent).set_not_in(Presence::Null);
  assert_eq!(
    format!("{input:?}"),
    "EqualOrNull { is_null: .., ne: null, not_in: null }"
  );
  // the ends of a range are operands like any other, and nothing is said of them at first
  assert_eq!(format!("{:?}", Span::<Opaque>::default()), "Span");
  assert_eq!(
    format!("{:?}", Span::new(1, 2)),
    "Span { start: .., end: .. }"
  );
  assert_eq!(Span::default().with_end(2).with_start(1), Span::new(1, 2))
}

#[test]
fn two_inputs_are_equal_by_every_operator() {
  let one = || Ordered::default().with_lt(3).with_is_in(std::vec![1, 2]);
  assert_eq!(one(), one());
  assert_eq!(one(), one().clone());
  for other in [
    one().with_lt(4),
    one().with_lt(Presence::Null),
    one().with_is_in(std::vec![2, 1]),
    one().with_ge(3),
  ] {
    assert_ne!(one(), other)
  }
}

/// Whoever keeps orders may key a map by them.
const _: () = {
  const fn keys<T: Copy + Ord + core::hash::Hash>() {}
  keys::<(Direction, Nulls)>()
};

/// A codec for a text, so that its shape is not that of its value.
struct Upper;

impl Scalar for Upper {
  type Value = String;
  type Kind = kind::Text;
  type Ops = ops::Ops<true, true, true, false, true>;

  fn lower(v: &String) -> &str {
    v
  }
}

impl Borrows<String> for Upper {
  fn lower_borrowed(v: &String) -> &str {
    v
  }

  fn storable_borrowed(_: &String) -> Result<(), Unstorable> {
    Ok(())
  }
}

/// What a client may ask of a place.
#[derive(Default)]
pub(crate) struct PlaceFilter;

impl FilterInput for PlaceFilter {
  type Of = Place;

  fn read<A: Allocator + Clone>(&self, _: &mut Reader<'_, Place, A>) {}
}

impl<A: Allocator> Filterable<A> for Place {
  type Filter = PlaceFilter;
}

/// Compiles where both are one type.
trait Same<T> {}

impl<T> Same<T> for T {}

const fn same<X: Same<Y>, Y>() {}

const _: () = {
  same::<InputFor<bool>, Ordered<bool>>();
  same::<InputFor<i64>, Ordered<i64>>();
  same::<InputFor<Option<i64>>, OrderedOrNull<i64>>();
  same::<InputFor<String>, Textual<String>>();
  same::<InputFor<Option<Rc<String>>>, TextualOrNull<String>>();
  same::<InputFor<Vec<String>>, Items<String, Textual<String>>>();
  same::<InputFor<Vec<Option<String>>>, Items<String, TextualOrNull<String>>>();
  same::<InputFor<Option<Vec<i64>>>, ItemsOrNull<i64, Ordered<i64>>>();
  // a member with words has a shape and no type that says it
  same::<<Upper as asked::Asked<Global>>::Input, Matching<String>>();
  same::<<Nullable<Upper> as asked::Asked<Global>>::Input, MatchingOrNull<String>>();
  same::<<Set<Upper> as asked::Asked<Global>>::Input, Items<String, Matching<String>>>();
  same::<<Rights as asked::Asked<Global>>::Input, Flags<Rights>>();
  same::<<State as asked::Asked<Global>>::Input, Equal<State>>();
  same::<<Nullable<Whole<Place>> as asked::Asked<Global>>::Input, PlaceFilter>();
};

/// In whatever memory.
#[allow(dead_code)]
fn in_that_memory<A: Allocator>() {
  same::<InputFor<Option<String>, A>, TextualOrNull<String, A>>();
  same::<InputFor<Vec<String>, A>, Items<String, Textual<String, A>, A>>();
}
