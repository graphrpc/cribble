use super::*;
use cribble_testkit::memory::Metered;
use std::fmt::Write;

#[test]
fn a_text_is_whole_or_the_word_for_it() {
  let all = Metered::granting_all();
  let mut text = Text::new_in(&all);
  (0..500).try_for_each(|i| write!(text, "{i} ")).unwrap();
  assert_eq!(text.as_str().unwrap().split(' ').count(), 501);
  for n in 0..all.asked() {
    let some = Metered::without(n);
    let mut text = Text::new_in(&some);
    // whoever goes on after a refusal gets no text either
    for i in 0..500 {
      let _ = write!(text, "{i} ");
    }
    assert_eq!(
      (text.as_str(), some.refused()),
      (Err(OutOfMemory), 1),
      "{n}"
    );
  }
}
