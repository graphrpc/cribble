use super::*;
use std::{alloc::Global, vec::Vec};

const fn member(n: u16) -> Steps {
  Steps::one(Hop::Member(n))
}

const fn relation(n: u16) -> Steps {
  Steps::one(Hop::Relation(n))
}

fn words(all: &[(Steps, Said)]) -> Words<Global> {
  let mut words = Words::new_in(Global);
  all.iter().for_each(|(at, said)| words.say(*at, *said));
  words.sort();
  words
}

#[test]
fn a_member_stands_before_what_is_in_it_and_before_relations() {
  let all = [
    Steps::NONE,
    member(0),
    member(1),
    member(1).then(member(0)),
    member(1).then(member(2)),
    member(1).then(relation(0)),
    member(2),
    relation(0),
    relation(1),
  ];
  for (i, a) in all.iter().enumerate() {
    for (j, b) in all.iter().enumerate() {
      assert_eq!(order(a, b), i.cmp(&j), "{a:?} {b:?}");
    }
  }
}

#[test]
fn a_way_has_eight_steps_at_most() {
  let mut way = Steps::NONE;
  while let Some(next) = join(way, member(way.len() as u16)) {
    way = next
  }
  assert_eq!(way.len(), 8);
  let parts: Vec<Steps> = begins(way).collect();
  assert_eq!(parts.len(), 8);
  assert!(parts.iter().all(|part| way.starts_with(part)));
  assert_eq!((parts[0], parts[7]), (member(0), way));
  assert_eq!(begins(Steps::NONE).count(), 0);
}

#[test]
fn a_way_leads_into_the_elements_of_one_collection() {
  let (list, rest) = (member(1).then(member(2)), member(3).then(relation(0)));
  assert_eq!(behind(list, list.then(rest)), Some(rest));
  assert_eq!(behind(list, list), Some(Steps::NONE));
  let others = [
    Steps::NONE,
    member(1),
    member(2).then(rest),
    member(1).then(relation(2)).then(rest),
  ];
  assert!(others.iter().all(|way| behind(list, *way).is_none()));
}

#[test]
fn what_answers_one_question_stands_together() {
  let all = [
    (member(1), Said::Column("b")),
    (member(0), Said::NullWhenEmpty),
    (member(1), Said::Stored(Storage::I64)),
    (member(0), Said::Presence("p")),
    (member(1), Said::Column("c")),
    (relation(0), Said::Lacks),
  ];
  let words = words(&all);
  let runs: Vec<_> = words.runs().map(|(at, run)| (at, run.len())).collect();
  assert_eq!(
    runs,
    [
      (member(0), 2),
      (member(1), 2),
      (member(1), 1),
      (relation(0), 1)
    ]
  );
  let stored = words.find(member(1), Word::Stored);
  assert_eq!(stored, Some(Said::Stored(Storage::I64)));
  let is_there = |word| words.find(member(0), word).is_some();
  assert!(is_there(Word::Presence) && is_there(Word::NullWhenEmpty) && !is_there(Word::Column));
  assert_eq!(words.iter().count(), all.len());
}

#[test]
fn what_is_in_a_lacked_member_is_lacked() {
  let words = words(&[(member(1), Said::Lacks), (relation(2), Said::Lacks)]);
  let is_lacked = [member(1), member(1).then(member(0)), relation(2)];
  assert!(is_lacked.iter().all(|at| words.lack(*at)));
  let is_there = [
    Steps::NONE,
    member(0),
    member(2),
    member(0).then(member(1)),
    relation(1),
  ];
  assert!(!is_there.iter().any(|at| words.lack(*at)));
}

#[test]
fn a_word_is_the_name_of_its_method() {
  assert_eq!(Word::NullWhenEmpty.as_str(), "null_when_empty");
  assert_eq!(Word::WithInstants.as_str(), "with_instants");
  assert_eq!(Word::WithU64s.as_str(), "with_u64s");
}
