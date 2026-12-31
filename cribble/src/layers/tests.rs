use super::*;
use crate::{Holds, Number, ValueRef, kind, ops};
use packvec::{Bytes, LocalThinVec, Utf8Bytes};
use std::{format, rc::Rc, sync::Arc, vec};

/// What a field lends, and what is in it, as a text. A null collection is not an empty one.
fn seen(
  cell: Cell<'_>,
  each: impl FnOnce(&mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool>,
) -> String {
  fn one(cell: Cell<'_>) -> String {
    match cell {
      Cell::Null => "null".into(),
      Cell::Value(ValueRef::Text(t)) => format!("{t:?}"),
      Cell::Value(ValueRef::Bytes(b)) => format!("bytes {b:?}"),
      Cell::Value(v) => (0..99)
        .find(|n| v == Number::int(*n).into())
        .map_or("?".into(), |n| format!("{n}")),
      Cell::Row(_) => "a row".into(),
      Cell::List => "a list".into(),
    }
  }
  let mut out = one(cell);
  let mut inside = Vec::new();
  if each(&mut |c| {
    inside.push(one(c));
    false
  })
  .is_some()
  {
    out += &format!(" of {}", inside.join(", "));
  }
  out
}

/// By its type alone.
fn by_type<F: Field + Read<F::Shape, F::How> + ?Sized>(field: &F) -> String {
  seen(natural(field), |f| natural_each(field, f))
}

/// By its words. The way is found by the compiler, and there is one.
fn by_words<S, H>(field: &(impl Read<S, H> + ?Sized)) -> String {
  seen(worded(field), |f| worded_each(field, f))
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Stamp(i64);

struct UnixNanos;

impl Scalar for UnixNanos {
  type Value = Stamp;
  type Kind = kind::Number;
  type Ops = ops::Ordered;
  const HOLDS: Holds = Holds::signed(64);

  fn lower(v: &Stamp) -> Number<'_> {
    Number::int(v.0.into())
  }
}

#[test]
fn a_type_says_by_itself_how_it_is_lent() {
  assert_eq!(by_type(&7u8), "7");
  assert_eq!(by_type("ab"), "\"ab\"");
  assert_eq!(by_type(&Some("ab")), "\"ab\"");
  assert_eq!(by_type(&None::<&str>), "null");
  assert_eq!(by_type(&vec![Some(1i64), None]), "a list of 1, null");
  assert_eq!(by_type(&[1u32, 2]), "a list of 1, 2");
  assert_eq!(by_type(&BTreeSet::from([2u32, 1])), "a list of 1, 2");
  // an empty collection, and one that is not there
  assert_eq!(by_type(&Some(Vec::<i64>::new())), "a list of ");
  assert_eq!(by_type(&None::<Vec<i64>>), "null");
}

/// std's sequences of `u8` are lists of numbers, behind any pointer too, and packvec's are bytes.
/// Neither is ever the other without a word.
#[test]
fn octets_are_what_their_vector_says() {
  let bytes = Bytes::try_copy_from_slice(&[1, 2, 3]).unwrap();
  assert_eq!(by_type(&vec![1u8, 2]), "a list of 1, 2");
  assert_eq!(by_type(&[1u8, 2]), "a list of 1, 2");
  assert_eq!(by_type(&Box::<[u8]>::from([1u8, 2])), "a list of 1, 2");
  assert_eq!(by_type(&Arc::new(vec![1u8, 2])), "a list of 1, 2");
  assert_eq!(by_type(&bytes), "bytes [1, 2, 3]");
  assert_eq!(by_type(&vec![bytes.clone()]), "a list of bytes [1, 2, 3]");
  assert_eq!(
    by_type(&Arc::new(Some(Arc::new(bytes.clone())))),
    "bytes [1, 2, 3]"
  );
  // of another type they are a list, and so are nulls among them
  assert_eq!(
    by_type(&<packvec::Vec<_>>::try_copy_from_slice(&[1i64, 2]).unwrap()),
    "a list of 1, 2"
  );
  assert_eq!(
    by_type(&<packvec::Vec<_>>::try_copy_from_slice(&[Some(1u8), None]).unwrap()),
    "a list of 1, null"
  );

  type AsBytes<T> = Blob<T>;
  assert_eq!(
    by_words::<AsBytes<Vec<u8>>, _>(&vec![1u8, 2]),
    "bytes [1, 2]"
  );
  assert_eq!(by_words::<AsBytes<[u8; 2]>, _>(&[1u8, 2]), "bytes [1, 2]");
  assert_eq!(
    by_words::<AsBytes<Box<[u8]>>, _>(&Box::<[u8]>::from([1u8, 2])),
    "bytes [1, 2]"
  );
  assert_eq!(
    by_words::<AsBytes<Arc<Vec<u8>>>, _>(&Arc::new(vec![1u8, 2])),
    "bytes [1, 2]"
  );
  assert_eq!(
    by_words::<Nullable<AsBytes<Vec<u8>>>, _>(&Some(vec![1u8, 2])),
    "bytes [1, 2]"
  );
  assert_eq!(
    by_words::<List<AsBytes<Vec<u8>>>, _>(&vec![vec![1u8], vec![]]),
    "a list of bytes [1], bytes []"
  );
  assert_eq!(by_words::<List<u8>, _>(&bytes), "a list of 1, 2, 3");
}

#[test]
fn a_pointer_takes_no_word() {
  assert_eq!(by_type(&Box::<str>::from("ab")), "\"ab\"");
  assert_eq!(by_type(&Rc::<str>::from("ab")), "\"ab\"");
  assert_eq!(by_type(&Arc::new("ab")), "\"ab\"");
  #[expect(
    clippy::arc_with_non_send_sync,
    reason = "tests peeling nested Rc inside Arc on one thread"
  )]
  let nested = Some(Arc::new(vec![Rc::new(1i64)]));
  assert_eq!(by_type(&nested), "a list of 1");
  // at any depth, where words are needed
  assert_eq!(by_words::<UnixNanos, _>(&Box::new(Stamp(4))), "4");
  assert_eq!(
    by_words::<List<UnixNanos>, _>(&Rc::<[Stamp]>::from([Stamp(4)])),
    "a list of 4"
  );
  let deep = Some(Box::new(vec![Arc::new(Stamp(3))]));
  assert_eq!(
    by_words::<Nullable<List<UnixNanos>>, _>(&deep),
    "a list of 3"
  );
  let mut lent = vec![1u8];
  assert_eq!(by_words::<Blob<Vec<u8>>, _>(&&mut lent), "bytes [1]");
}

#[test]
fn each_layer_of_a_foreign_type_takes_its_word() {
  assert_eq!(by_words::<Nullable<UnixNanos>, _>(&Some(Stamp(1))), "1");
  assert_eq!(by_words::<Nullable<UnixNanos>, _>(&None::<Stamp>), "null");
  let tags = Some(vec![Some(Stamp(2)), None]);
  assert_eq!(
    by_words::<Nullable<List<Nullable<UnixNanos>>>, _>(&tags),
    "a list of 2, null"
  );
  let none: Option<Vec<Option<Stamp>>> = None;
  assert_eq!(
    by_words::<Nullable<List<Nullable<UnixNanos>>>, _>(&none),
    "null"
  );
  let set = BTreeSet::from([Box::new(Stamp(6)), Box::new(Stamp(5))]);
  assert_eq!(by_words::<Set<UnixNanos>, _>(&set), "a list of 5, 6");
  // packvec's other vectors have a layer, and no reading of their own
  let thin: LocalThinVec<i64> = [7i64, 8].into_iter().collect();
  assert_eq!(by_words::<List<i64>, _>(&thin), "a list of 7, 8");
}

/// The path that a field of a type gets: what is asked, and whether a null may stand there.
#[test]
fn a_path_says_what_its_field_is() {
  struct Page;
  use crate::path::Maybe;
  let _: PathTo<Page, Option<i64>> = Path::<Page, i64, Maybe>::new(0);
  let _: PathTo<Page, Option<Vec<Option<i64>>>> = Path::<Page, List<Nullable<i64>>, Maybe>::new(0);
  let _: PathTo<Page, Arc<Vec<u8>>> = Path::<Page, List<u8>>::new(0);
  let _: PathTo<Page, Bytes> = Path::<Page, Blob>::new(0);
  let _: PathTo<Page, Vec<Bytes>> = Path::<Page, List<Blob>>::new(0);
  let _: PathTo<Page, Box<str>> = Path::<Page, String>::new(0);
  let _: PathTo<Page, Option<Utf8Bytes>> = Path::<Page, Utf8Bytes, Maybe>::new(0);
  let _: PathTo<Page, BTreeSet<char>> = Path::<Page, Set<char>>::new(0);
}

/// Where the type is a parameter nothing is left to be inferred, so a row over one can be written.
#[test]
fn a_row_over_a_parameter_reads_by_its_bounds() {
  struct Page<T> {
    one: T,
    many: Vec<T>,
    packed: packvec::Vec<T>,
  }

  fn page<T: Field<Shape: NoCollection> + Read<T::Shape, T::How>>(p: &Page<T>) -> [String; 3]
  where
    packvec::Vec<T>: Field,
    packvec::Vec<T>: Read<<packvec::Vec<T> as Field>::Shape, <packvec::Vec<T> as Field>::How>,
  {
    [by_type(&p.one), by_type(&p.many), by_type(&p.packed)]
  }
  let of_octets = Page {
    one: 1u8,
    many: vec![2],
    packed: packvec::Vec::try_copy_from_slice(&[3]).unwrap(),
  };
  assert_eq!(page(&of_octets), ["1", "a list of 2", "bytes [3]"]);
  let of_texts = Page {
    one: Some("a"),
    many: vec![None],
    packed: packvec::Vec::try_copy_from_slice(&[Some("b")]).unwrap(),
  };
  assert_eq!(
    page(&of_texts),
    ["\"a\"", "a list of null", "a list of \"b\""]
  );
}
