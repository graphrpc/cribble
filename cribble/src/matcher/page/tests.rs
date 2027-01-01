use super::*;
use crate::{
  Entity, FieldPath, Meta, RawSortKey, Request, Settings, Take, TokenFault,
  fixture::entities::*,
  path::Hop,
  plan::{
    orders::{self, Stamp, sort_key},
    world::{self, World, every, times},
  },
};
use core::cell::Cell as Changing;
use std::{format, string::String, vec};

/// A row of a world, by its type again.
struct Of<'w, E>(&'w dyn Row, PhantomData<E>);

impl<E> Row for Of<'_, E> {
  type Of = E;

  fn cell(&self, member: u16) -> Cell<'_> {
    self.0.cell(member)
  }

  fn each(&self, member: u16, f: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    self.0.each(member, f)
  }
}

fn at<'r>(row: &'r dyn Row, way: Steps) -> Option<ValueRef<'r>> {
  match Cell::Row(row).at(way) {
    Cell::Value(v) => Some(v),
    Cell::Null => None,
    _ => panic!("no key has this"),
  }
}

/// How two rows stand by the keys that were asked for, and then by the key of their entity. `first`:
/// the nulls of that key are.
fn stand(of: &'static Meta, asked: &[(RawSortKey, bool)], a: &dyn Row, b: &dyn Row) -> Ordering {
  let turned = |o: Ordering, down| if down { o.reverse() } else { o };
  for (key, first) in asked {
    let o = match (at(a, key.at()), at(b, key.at())) {
      (None, None) => Ordering::Equal,
      (None, _) => turned(Ordering::Less, !first),
      (_, None) => turned(Ordering::Greater, !first),
      (Some(a), Some(b)) => turned(a.partial_cmp(&b).unwrap(), key.is_descending()),
    };
    if o.is_ne() {
      return o;
    }
  }
  // the last key that was not said before
  let last = (0..asked.len()).rfind(|i| {
    let key = asked[*i].0.at();
    !asked[..*i].iter().any(|(before, _)| before.at() == key)
  });
  let down = last.is_some_and(|i| asked[i].0.is_descending());
  let mut parts = vec![];
  for part in of.key() {
    let m = crate::reach::member(of, *part).unwrap();
    if m.inside().is_none() {
      parts.push(*part)
    }
    if let Some(inside) = m.inside() {
      crate::meta::leaves(inside, *part, &mut |at, m| {
        if m.inside().is_none() {
          parts.push(at)
        }
        true
      });
    }
  }
  let each = parts.iter().map(|part| {
    let [a, b] = [a, b].map(|row| at(row, *part).unwrap());
    turned(a.partial_cmp(&b).unwrap(), down)
  });
  each
    .into_iter()
    .find(|o| o.is_ne())
    .unwrap_or(Ordering::Equal)
}

/// Every page of a list, from one of its ends to the other, by the tokens that each page gives.
fn pages<'r, E: Entity, R: Row<Of = E>>(
  list: &Request<E>,
  gate: &Gate<'_>,
  viewer: &Viewer,
  (last, size): (bool, usize),
  rows: &'r [R],
) -> Vec<Page<&'r R>> {
  let (mut all, mut token): (Vec<Page<&R>>, Option<String>) = (vec![], None);
  loop {
    let take: Take<'_> = match (last, &token) {
      (false, None) => Take::first(size as u32).into(),
      (false, Some(token)) => Take::first(size as u32).after(token).into(),
      (true, None) => Take::last(size as u32).into(),
      (true, Some(token)) => Take::last(size as u32).before(token).into(),
    };
    let asked = list.clone().take(take).into_asked().unwrap();
    let mut plan = Plan::check(asked, gate).unwrap().0;
    if Meta::of::<E>().is_guarded() {
      plan.guard(viewer).unwrap()
    }
    let of = Matcher::<E>::new(&plan, &Loaded::new()).unwrap();
    let page = of.page(gate, rows).unwrap();
    // the rows that are left are those that it says it matches
    let left = rows.iter().filter(|row| of.matches(*row)).count();
    let (ahead, behind) = match last {
      false => (page.after(), page.before()),
      true => (page.before(), page.after()),
    };
    assert_eq!(page.items().len(), left.min(size));
    assert_eq!(ahead, if left > size { More::Yes } else { More::No });
    let began = token.is_some();
    assert_eq!(behind, if began { More::Perhaps } else { More::No });
    let ends = [page.start(), page.end()].map(|token| token.map(PageToken::as_str));
    let want = [page.items().first(), page.items().last()]
      .map(|row| row.map(|row| of.token(gate, *row).unwrap().into_text()));
    assert_eq!(ends, want.each_ref().map(|token| token.as_deref()));
    token = ends[usize::from(!last)].map(String::from);
    let more = ahead == More::Yes;
    all.push(page);
    if !more {
      return all;
    }
    assert!(all.len() <= rows.len())
  }
}

fn law<E: Entity>(world: &World, dice: &mut Dice, n: usize, seen: &mut [usize; 3]) {
  let of = Meta::of::<E>();
  let rows: Vec<Of<'_, E>> = world.of(of).map(|row| Of(row, PhantomData)).collect();
  let is_far = |way: Steps| way.iter().any(|hop| matches!(hop, Hop::Relation(_)));
  for _ in 0..n / 4 {
    let setting = orders::SETTINGS[dice.roll(5) as usize];
    let settings = Settings::new().with_null_order(setting);
    let (asked, case) = (
      world::Case::new(of, dice),
      orders::Case::new(of, setting, dice),
    );
    // the rows of a relation are not at hand
    let own = |(key, first): &(RawSortKey, bool)| (!is_far(key.at())).then_some((*key, *first));
    let keys: Vec<_> = case.asked.iter().filter_map(own).collect();
    let by = keys.iter().map(|(key, _)| sort_key::<E>(*key));
    let list = Request::from(asked.filter::<E>()).order(by);
    let gate = Gate::trusted(&settings);
    let plan = Plan::check(list.clone().into_asked().unwrap(), &gate);
    let Ok((mut plan, _)) = plan else {
      continue;
    };
    if of.is_guarded() {
      plan.guard(&world.viewer).unwrap()
    }
    let by = match Matcher::<E>::new(&plan, &Loaded::new()) {
      Ok(by) => by,
      Err(Rejection::NeedsRows(_)) => {
        seen[2] += 1;
        continue;
      }
      Err(why) => panic!("{why:?}"),
    };
    let is = |row: &&Of<'_, E>| world.sees(of, row.0) && asked.says(world, of, row.0) == Some(true);
    let mut want: Vec<_> = rows.iter().filter(is).collect();
    want.sort_by(|a, b| stand(of, &keys, a.0, b.0));
    for pair in want.windows(2) {
      assert_eq!(by.compare(pair[0], pair[1]), Ordering::Less, "{case:?}")
    }
    let size = 1 + dice.roll(want.len() as u64 + 2) as usize;
    for last in [false, true] {
      let mut all = pages(&list, &gate, &world.viewer, (last, size), &rows);
      if last {
        all.reverse()
      }
      let all: Vec<_> = all.iter().flat_map(Page::items).collect();
      let same =
        all.len() == want.len() && all.iter().zip(&want).all(|(a, b)| core::ptr::eq(**a, *b));
      assert!(same, "{case:?}");
      seen[0] += 1;
      seen[1] += usize::from(want.len() > size)
    }
  }
}

/// Whatever is asked, page after page is the sorted list of what meets it and may be seen, from either
/// end.
#[test]
fn pages_join_into_the_sorted_list() {
  let (mut dice, mut seen) = (Dice(0x9A6E), [0; 3]);
  for _ in 0..times() {
    let world = World::new(&mut dice, 5);
    every!(law(&world, &mut dice, &mut seen))
  }
  assert!(seen.iter().all(|seen| *seen > 500), "{seen:?}")
}

/// Two keys that may be null, in each of their sixteen orders: from places that no row has too, a page,
/// `matches`, and the condition that a data source gets say the same.
#[test]
fn a_page_begins_where_its_token_says() {
  let some = [None, Some(0), Some(1), Some(2)];
  let row = |(one, two, no): (Option<i64>, Option<i64>, i64)| Issue {
    parent_no: one,
    shift: two.map(|start| Shift { start, end: 9 }),
    no,
    ..Issue::default()
  };
  let places = |few: usize, ids: i64| {
    let mut all = vec![];
    for (a, b) in some[..few]
      .iter()
      .flat_map(|a| some[..few].iter().map(move |b| (*a, *b)))
    {
      all.extend((0..ids).map(|id| row((a, b, id))))
    }
    all
  };
  let (rows, places, settings) = (places(3, 2), places(4, 3), Settings::new());
  let gate = Gate::trusted(&settings);
  let start = Issue::SHIFT.then(Shift::START);
  let ways = [(false, true), (false, false), (true, true), (true, false)];
  let key = |path: crate::Path<Issue, i64, crate::path::Maybe>, (down, first): (bool, bool)| {
    let key = if down { path.desc() } else { path.asc() };
    let key = if first {
      key.nulls_first()
    } else {
      key.nulls_last()
    };
    (key.raw(), first)
  };
  let mut met = 0;
  for (one, two) in ways.iter().flat_map(|a| ways.iter().map(move |b| (*a, *b))) {
    let asked = [key(Issue::PARENT_NO, one), key(start, two)];
    let of = Meta::of::<Issue>();
    let list = || Request::list().order(asked.map(|(key, _)| sort_key::<Issue>(key)));
    let query = |request: Request<Issue>| {
      let mut plan = Plan::check(request.into_asked().unwrap(), &gate).unwrap().0;
      plan.waive("a test").unwrap();
      plan
    };
    let plan = query(list());
    let first = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
    let mut sorted: Vec<_> = rows.iter().collect();
    sorted.sort_by(|a, b| stand(of, &asked, *a, *b));
    for (place, last) in places
      .iter()
      .flat_map(|place| [(place, false), (place, true)])
    {
      let token = first.token(&gate, place).unwrap();
      let take: Take<'_> = match last {
        false => Take::first(4).after(token.as_str()).into(),
        true => Take::last(4).before(token.as_str()).into(),
      };
      let plan = query(list().take(take));
      let by = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
      let side = if last {
        Ordering::Less
      } else {
        Ordering::Greater
      };
      let beyond = |row: &&Issue| stand(of, &asked, *row, place) == side;
      let mut want: Vec<_> = sorted.iter().copied().filter(beyond).collect();
      let tree = plan.parts().unwrap().find_map(|part| match part {
        Part::Seek(seek) => Some(seek.tests()),
        _ => None,
      });
      for row in &rows {
        let values: Vec<_> = by.values(row).collect();
        assert_eq!(by.matches(row), beyond(&row));
        assert_eq!(orders::holds(tree.unwrap(), 0, &values), beyond(&row));
        met += 1
      }
      match last {
        false => want.truncate(4),
        true => drop(want.drain(..want.len().saturating_sub(4))),
      }
      let page = by.page(&gate, &rows).unwrap();
      assert!(
        page
          .items()
          .iter()
          .map(|row| *row as *const _)
          .eq(want.iter().map(|row| *row as *const Issue))
      )
    }
  }
  assert_eq!(met, 16 * 48 * 2 * 18)
}

/// What the gate lets a client begin with, it lets the client go on with.
#[test]
fn a_token_that_a_clients_page_gives_comes_back() {
  let (mut dice, settings) = (Dice(0x3E7), Settings::new());
  let stamp = Stamp {
    hides: true,
    overhead: 8,
  };
  let mut longest = 0;
  for n in 0..5 * times() {
    let gate = match n % 2 {
      0 => Gate::untrusted(&settings),
      _ => Gate::untrusted(&settings).with_seal(&stamp, b"tenant 1"),
    };
    let list = || {
      let keys = [Issue::PARENT_NO.desc(), Issue::SHIFT.then(Shift::END).asc()];
      Request::<Issue>::list().order(keys)
    };
    let mut plan = Plan::check(list().into_asked().unwrap(), &gate).unwrap().0;
    plan.waive("a test").unwrap();
    let of = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
    let most = of.tokens(&gate).unwrap().largest().unwrap() as usize;
    let mut row: Issue = Held::some(&mut dice);
    if n % 3 == 0 {
      // a number that needs all of its bytes, and the byte of its sign
      (row.no, row.project_id, row.parent_no) = (i64::MIN, i64::MIN, Some(i64::MAX));
      row.shift = Some(Shift {
        start: 0,
        end: i64::MIN,
      })
    }
    let token = of.token(&gate, &row).unwrap();
    assert!(token.as_str().len() <= most);
    longest = longest.max(token.as_str().len() * usize::from(token.as_str().len() == most));
    let next = list().take(Take::first(1).after(token.as_str()));
    assert!(Plan::check(next.into_asked().unwrap(), &gate).is_ok())
  }
  // and it says no more than there can be
  assert!(longest > 0)
}

/// Who seals otherwise than the gate of the query gets no page, and one that seals for another gets a
/// token that does not open.
#[test]
fn a_page_is_sealed_as_its_query_was_checked() {
  let settings = Settings::new();
  let stamp = |hides| Stamp { hides, overhead: 8 };
  let (hiding, signing) = (stamp(true), stamp(false));
  let plain = Gate::untrusted(&settings);
  let gates = [
    plain,
    plain.with_seal(&signing, b"1"),
    plain.with_seal(&hiding, b"1"),
  ];
  let rows = [Issue::default()];
  let check = |gate: &Gate<'_>, token: Option<&str>| {
    let list = Request::<Issue>::list();
    let list = match token {
      Some(token) => list.take(Take::last(1).before(token)),
      None => list,
    };
    Plan::check(list.into_asked().unwrap(), gate).map(|(mut plan, _)| {
      plan.waive("a test").unwrap();
      plan
    })
  };
  let mut tokens = vec![];
  for (i, one) in gates.iter().enumerate() {
    let plan = check(one, None).unwrap();
    let plan = plan.copy_in(&Global).unwrap();
    let of = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
    for (j, other) in gates.iter().enumerate() {
      // also where no row is met, and so no token is made
      let none = of.page(other, &rows[..0]).map(drop);
      let page = of.page(other, &rows);
      if i == j {
        assert_eq!(none, Ok(()));
        let page = page.unwrap();
        tokens.push(format!("{}", page.end().unwrap()));
        assert!(!format!("{page:?}").contains(&tokens[i]))
      } else {
        assert_eq!(none, Err(Rejection::OtherSeal));
        assert_eq!(page.map(drop), Err(Rejection::OtherSeal))
      }
    }
  }
  for (i, token) in tokens.iter().enumerate() {
    for (j, gate) in gates.iter().enumerate() {
      let back = check(gate, Some(token)).map(drop);
      assert_eq!(back.is_ok(), i == j, "{back:?}")
    }
  }
  let other = plain.with_seal(&hiding, b"2");
  let fault = Rejection::Token(TokenFault::Seal);
  assert_eq!(check(&other, Some(&tokens[2])).map(drop), Err(fault))
}

/// It is another one each time that somebody looks.
struct Restless(Changing<u64>);

impl Row for Restless {
  type Of = Issue;

  fn cell(&self, member: u16) -> Cell<'_> {
    let mut dice = Dice(self.0.get());
    let v = dice.roll(100) as i128;
    self.0.set(dice.0);
    match member {
      0 | 1 | 5 if v < 90 => Cell::Value(Number::int(v).into()),
      _ if v < 95 => Cell::Value(ValueRef::Text("a")),
      _ => Cell::Null,
    }
  }

  fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
    None
  }
}

/// It gets some page, or none for want of a token, and nothing panics.
#[test]
fn rows_that_change_are_sorted_somehow() {
  let settings = Settings::new();
  let gate = Gate::trusted(&settings);
  let mut met = [0; 2];
  for n in 1..200_u64 {
    let list = Request::<Issue>::list().order([Issue::PARENT_NO.asc()]);
    let list = list.take(Take::first(n as u32 % 40 + 1));
    let mut plan = Plan::check(list.into_asked().unwrap(), &gate).unwrap().0;
    plan.waive("a test").unwrap();
    let of = Matcher::<Issue>::new(&plan, &Loaded::new()).unwrap();
    let rows: Vec<_> = (1..=n)
      .map(|i| Restless(Changing::new(i * 977 + n)))
      .collect();
    match of.page(&gate, &rows) {
      Ok(page) => {
        assert_eq!(page.items().len(), rows.len().min(n as usize % 40 + 1));
        met[0] += 1
      }
      Err(Rejection::Token(_)) => met[1] += 1,
      Err(why) => panic!("{why:?}"),
    }
  }
  assert!(met.iter().all(|met| *met > 5), "{met:?}")
}

/// Its value there is another entity's to give, under that one's guard.
#[test]
fn an_order_beyond_a_reference_needs_its_rows() {
  let settings = Settings::new();
  let name = Issue::PROJECT.then(Project::LEAD.then(User::NAME));
  let list = Request::<Issue>::list().order([Issue::NO.asc(), name.asc()]);
  let gate = Gate::trusted(&settings);
  let mut plan = Plan::check(list.into_asked().unwrap(), &gate).unwrap().0;
  plan.guard(&Viewer { tenant: 1 }).unwrap();
  let field = FieldPath::new(Meta::of::<Issue>(), Issue::PROJECT.at());
  let needs = Rejection::NeedsRows(NeedsRowsRejection::new(field));
  assert_eq!(
    Matcher::<Issue>::new(&plan, &Loaded::new()).map(drop),
    Err(needs)
  )
}

mod laws;
