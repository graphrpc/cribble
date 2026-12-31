use super::*;
use crate::Settings;
use std::{format, string::String};

/// What a page is, its token too.
type Said<'t> = (bool, Option<u32>, Option<&'t str>);

fn said<'t>(page: impl Into<Take<'t>>) -> Said<'t> {
  let page = page.into();
  (page.is_last(), page.size(), page.token())
}

#[test]
fn a_page_lies_beyond_its_token_in_its_own_way() {
  assert_eq!(said(Take::default()), (false, None, None));
  assert_eq!(said(Take::first(3)), (false, Some(3), None));
  assert_eq!(said(Take::last(3)), (true, Some(3), None));
  assert_eq!(said(Take::first(3).after("t")), (false, Some(3), Some("t")));
  assert_eq!(said(Take::last(3).before("t")), (true, Some(3), Some("t")));
  // as many as the service says
  assert_eq!(
    said(TakeFirst::default().after("t")),
    (false, None, Some("t"))
  );
  assert_eq!(
    said(TakeLast::default().before("t")),
    (true, None, Some("t"))
  );
}

#[test]
fn a_page_is_filled_by_the_names_of_its_fields() {
  let mut page = Paging::default();
  assert_eq!(
    (page.first(), page.after(), page.last(), page.before()),
    (None, None, None, None)
  );
  page
    .set_first(Some(1))
    .set_after(Some("a"))
    .set_last(Some(2))
    .set_before(Some("b"));
  assert_eq!(
    (page.first(), page.after(), page.last(), page.before()),
    (Some(1), Some(&"a"), Some(2), Some(&"b"))
  )
}

#[test]
fn a_page_prints_no_token() {
  let first = Take::first(3).after("s3cret");
  let last = Take::last(3).before("s3cret");
  let paging = Paging::new().with_first(Some(3)).with_after(Some("s3cret"));
  let words = [
    format!("{first:?}"),
    format!("{:?}", Take::from(first)),
    format!("{last:?}"),
    format!("{paging:?}"),
  ];
  let want = [
    "Take { last: false, size: Some(3), token: true }",
    "Take { last: false, size: Some(3), token: true }",
    "Take { last: true, size: Some(3), token: true }",
    "Paging { first: Some(3), after: true, last: None, before: false }",
  ];
  assert_eq!(words, want);
}

/// All that a client can say of a page, against a second reading of the rule: it goes one way, and
/// what it says is all of that way.
#[test]
fn what_a_client_says_is_a_page_or_is_refused_by_name() {
  let settings = Settings::new();
  let own = Settings::new().with_limits(Limits::untrusted().with(Limit::PageSize, 7));
  let mut pages = 0;
  for (gate, rows, bytes) in [
    (Gate::untrusted(&settings), 100, 1 << 10),
    (Gate::untrusted(&own), 7, 1 << 10),
    (Gate::trusted(&settings), 10_000, 64 << 10),
  ] {
    let most = rows as i32;
    let sizes = [i32::MIN, -1, 0, 1, most, most + 1, i32::MAX].map(Some);
    let sizes = || [None].into_iter().chain(sizes);
    let (fits, long) = ("é".repeat(bytes / 2), "t".repeat(bytes + 1));
    let texts = [None, Some(""), Some("t"), Some(&*fits), Some(&*long)];
    let all = sizes().flat_map(|first| sizes().map(move |last| (first, last)));
    for (first, last) in all {
      for (after, before) in texts.iter().flat_map(|a| texts.map(|b| (*a, b))) {
        let paging = Paging::new()
          .with_first(first)
          .with_after(after)
          .with_last(last)
          .with_before(before);
        let got = gate.read_page(&paging).map(said);
        let say = |why| Err(Rejection::Paging(PagingRejection::new(why)));
        let over = |limit, most| Err(Rejection::Limit(crate::LimitRejection::new(limit, most)));
        let there = [
          first.is_some(),
          after.is_some(),
          last.is_some(),
          before.is_some(),
        ];
        let (size, token) = (first.or(last), after.or(before));
        let want = match there {
          [true, _, true, _] => say("`first` and `last` go opposite ways"),
          [_, true, _, true] => say("`after` and `before` go opposite ways"),
          [true, _, _, true] => say("`first` goes with `after`"),
          [_, true, true, _] => say("`last` goes with `before`"),
          _ if token.is_some_and(|t| t.len() > bytes) => over(Limit::Token, bytes as u32),
          _ if size.is_some_and(|n| n < 1) => say("it has room for no row"),
          _ if size.is_some_and(|n| n > most) => over(Limit::PageSize, rows),
          [_, _, last, before] => {
            pages += 1;
            Ok((last || before, size.map(|n| n as u32), token))
          }
        };
        assert_eq!(got, want, "{paging:?}")
      }
    }
  }
  // two sizes or none, three tokens or none, two ways; and nothing at all is one page
  assert_eq!(pages, 3 * (2 * 3 * 4 - 1));
}

/// A `String` that a client sent is lent, not copied.
#[test]
fn a_page_lends_the_token_that_was_sent() {
  let settings = Settings::new();
  let page = Paging::new().with_before(Some(String::from("t")));
  let read = Gate::untrusted(&settings).read_page(&page).unwrap();
  let sent = page.before().unwrap().as_str();
  assert!(core::ptr::eq(read.token().unwrap(), sent));
}
