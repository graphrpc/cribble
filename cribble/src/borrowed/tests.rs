use super::*;
use crate::{ValueRef, fixture::entities::*, kind, ops};
use packvec::Bytes;
use std::{alloc::Global, format, string::String, vec::Vec};

/// What is kept of `v`, borrowed for `K`, is `want`.
#[track_caller]
fn stands<K: Borrows<V>, V: ?Sized>(v: &V, want: ValueRef<'_>) {
  assert_eq!(K::storable_borrowed(v), Ok(()));
  let kept: ValueRef<'_> = K::lower_borrowed(v).into();
  assert!(kept == want)
}

/// Where nothing can be shared, packvec's own hold no more than what lies in the handle.
#[test]
fn a_text_and_bytes_stand_for_themselves() {
  fn texts<K>(text: &str)
  where
    K: Borrows<str> + Borrows<String> + Borrows<Utf8Bytes<Global>> + for<'v> Borrows<&'v &'v str>,
  {
    let want = ValueRef::Text(text);
    stands::<K, str>(text, want);
    stands::<K, _>(&String::from(text), want);
    stands::<K, _>(&Utf8Bytes::try_copy_from_str(text).unwrap(), want);
    stands::<K, _>(&&text, want)
  }
  for text in ["", "a", "A", "\u{10FFFF}"] {
    texts::<String>(text);
    texts::<Utf8Bytes>(text);
    texts::<&str>(text)
  }
  let bytes = *b"\0by\xFFtes";
  let (own, want) = (Vec::from(bytes), ValueRef::Bytes(&bytes));
  stands::<Blob, [u8]>(&bytes, want);
  stands::<Blob, _>(&bytes, want);
  stands::<Blob, _>(&own, want);
  stands::<Blob, _>(&Bytes::try_copy_from_slice(&bytes).unwrap(), want);
  stands::<Blob, _>(&&own, want);
  stands::<Blob, _>(&own.into_boxed_slice(), want);
  stands::<Blob<Rc<[u8]>>, _>(&Rc::<[u8]>::from(&bytes[..]), want);
  stands::<Blob, _>(&Rc::<[u8]>::from(&bytes[..]), want);
  #[cfg(target_has_atomic = "ptr")]
  {
    stands::<Blob<std::sync::Arc<[u8]>>, _>(&std::sync::Arc::<[u8]>::from(&bytes[..]), want);
    stands::<Blob, _>(&std::sync::Arc::<[u8]>::from(&bytes[..]), want);
  }
  // of one length, by an array of that length
  stands::<Blob<[u8; 7]>, _>(&bytes, want)
}

/// Its constructor states the length, and every text of that length is one.
struct Code;

impl Scalar for Code {
  type Value = String;
  type Kind = kind::Text;
  type Ops = ops::Textual;
  const LENGTH: Length = Length::exactly(8);

  fn lower(v: &String) -> &str {
    v
  }
}

impl<V: ?Sized> Borrows<V> for Code
where
  String: Borrows<V>,
{
  fn lower_borrowed(v: &V) -> &str {
    <String as Borrows<V>>::lower_borrowed(v)
  }

  fn storable_borrowed(v: &V) -> Result<(), Unstorable> {
    <String as Borrows<V>>::storable_borrowed(v)
  }
}

/// The operands are others, and all else that is known of the member stays.
#[test]
fn a_borrowed_path_leads_to_the_same_member() {
  let same = |a: Facts, b: Facts| assert_eq!(format!("{a:?}"), format!("{b:?}"));
  same(Code::FACTS, Borrowed::<Code, str>::FACTS);
  same(State::FACTS, Borrowed::<State, State>::FACTS);
  same(i64::FACTS, Borrowed::<i64, i64>::FACTS);
  same(
    Whole::<Place>::FACTS,
    Borrowed::<Whole<Place>, Place>::FACTS,
  );
  let (tags, state) = (Issue::TAGS, Issue::STATE);
  assert_eq!(tags.borrowed::<str>().at(), tags.at());
  assert_eq!(state.borrowed::<State>().at(), state.at())
}
