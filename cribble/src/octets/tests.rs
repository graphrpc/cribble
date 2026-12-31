use super::*;

#[test]
fn an_array_has_one_length() {
  const DIGEST: Length = <[u8; 4] as Octets>::LENGTH;
  assert_eq!(DIGEST, Length::exactly(4));
  assert_eq!([1, 2, 3, 4].octets(), [1, 2, 3, 4]);
  let made = |v: &[u8]| <[u8; 4]>::from_octets_in(v, &());
  assert_eq!(made(&[1, 2, 3, 4]), Ok([1, 2, 3, 4]));
  for wrong in [&[][..], &[1, 2, 3], &[1, 2, 3, 4, 5]] {
    assert_eq!(made(wrong), Err(BadValue::Range));
  }
}

#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_list_on_the_heap_is_as_long_as_it_is() {
  use packvec::Bytes;
  use std::{alloc::Global, vec};
  fn both<T: OctetsIn<Global>>(longest: usize) {
    assert_eq!(T::LENGTH, Length::UNSTATED);
    for n in [0, 1, longest] {
      let v = vec![7; n];
      assert_eq!(T::from_octets_in(&v, &Global).unwrap().octets(), v);
    }
  }
  both::<Vec<u8>>(100);
  both::<Box<[u8]>>(100);
  // packvec shares what is longer than its handle, and not every target can
  let shares = Bytes::try_copy_from_slice(&[0; 100]).is_ok();
  let longest = |handle| if shares { 100 } else { handle };
  both::<Bytes>(longest(Bytes::INLINE_CAPACITY));
  both::<packvec::VecN<u8, 64>>(longest(<packvec::VecN<u8, 64>>::INLINE_CAPACITY));
  // one word has no room for a pointer, and holds what lies in it
  type Word = packvec::VecN<u8, { size_of::<usize>() }>;
  both::<Word>(Word::INLINE_CAPACITY);
  let more = Word::from_octets_in(&[7; 100], &Global);
  assert_eq!(more, Err(BadValue::Range));
}

/// A pointer lends what is behind it, and is as long.
#[cfg(any(feature = "std", feature = "alloc"))]
#[test]
fn a_pointer_lends_what_is_behind_it() {
  assert_eq!(Rc::new(std::vec![1, 2]).octets(), [1, 2]);
  assert_eq!(Box::new([1, 2]).octets(), [1, 2]);
  assert_eq!((&&[1u8, 2][..]).octets(), [1, 2]);
  assert_eq!(<Box<[u8; 2]> as Octets>::LENGTH, Length::exactly(2));
  assert_eq!(<&[u8] as Octets>::LENGTH, Length::UNSTATED);
}
