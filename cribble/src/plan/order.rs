//! How an order is completed, how two rows stand in it, and what comes beyond a place in it.
use super::*;
use crate::{
  FieldPath, Limit, ListKind, NullOrder, RawSortKey,
  meta::leaves,
  path::Hop,
  reach::member,
  rejection::{
    NotOneRejection, NullPlaceRejection, NullRejection, UnknownRejection, UnsaidNullsRejection,
  },
  request::Sent,
};
use core::cmp::Ordering;

#[cfg(test)]
mod tests;

impl<A: Allocator + Clone> Order<A> {
  /// The order that these keys ask for, with what the entity's key adds to them.
  ///
  /// Each of them is held against the metadata. A member that is named twice is left out then, and
  /// so is whatever follows once no two rows can be level. The parts of the entity's key that are
  /// still missing come last, in the direction of the last key that was kept. `links` gets the
  /// references that the kept keys pass.
  ///
  /// The caller has held to the limits how many keys and references these are, as they were said.
  pub(crate) fn resolve(
    of: &'static Meta,
    asked: impl IntoIterator<Item = RawSortKey>,
    nulls: NullOrder,
    links: &mut Vec<Reach, A>,
  ) -> Result<Self, Rejection> {
    let mut order = Self {
      keys: Vec::new_in(links.allocator().clone()),
    };
    let mut whole = false;
    for key in asked {
      let known = links.len();
      let key = OrderKey::find(of, key, nulls, links)?;
      if whole || order.has(&key.member) {
        links.truncate(known)
      } else {
        order.give(key)?;
        whole = order.is_whole(of)
      }
    }
    if whole {
      return Ok(order);
    }
    let descending = order.keys.last().is_some_and(OrderKey::is_descending);
    for part in of.key() {
      let mut given = Ok(());
      let fits = scalars(of, *part, &mut |at, meta| {
        let member = Reached::own(at);
        if given.is_ok() && !order.has(&member) {
          given = order.give(OrderKey {
            member,
            meta,
            descending,
            nulls: NullPlace::First,
          })
        }
      });
      given?;
      if !fits {
        return Err(Rejection::over(Limit::Steps));
      }
    }
    Ok(order)
  }

  /// A test names a key of the order by a number of eight bits.
  fn give(&mut self, key: OrderKey) -> Result<(), Rejection> {
    if self.keys.len() > usize::from(u8::MAX) {
      return Err(Rejection::over(Limit::SortKeys));
    }
    Ok(self.keys.give(key)?)
  }

  fn has(&self, member: &Reached) -> bool {
    self.keys.iter().any(|key| key.member == *member)
  }

  /// Whether no two rows are level by these keys: the entity's own are among them, or a `unique`
  /// without a member that can be null. Many rows may have a null there. A part that is not compared
  /// as a whole completes nothing: its members do not say all of it.
  fn is_whole(&self, of: &'static Meta) -> bool {
    let has = |set: &[Steps]| {
      set.iter().all(|part| {
        let mut all = member(of, *part).is_some_and(|m| m.ops().eq());
        scalars(of, *part, &mut |at, _| all &= self.has(&Reached::own(at))) && all
      })
    };
    has(of.key()) || of.unique().iter().any(|set| has(set))
  }

  /// The page that starts behind that place.
  pub(crate) fn after(&self, from: Position<A>) -> Result<Seek<A>, OutOfMemory> {
    self.seek(from, false)
  }

  /// The page that ends before that place, read from its end.
  pub(crate) fn before(&self, from: Position<A>) -> Result<Seek<A>, OutOfMemory> {
    self.seek(from, true)
  }

  /// What comes beyond a place: of the first key what comes beyond its value, or what is level with
  /// that and comes beyond the rest. So every group reaches to the end of the tree.
  fn seek(&self, from: Position<A>, backward: bool) -> Result<Seek<A>, OutOfMemory> {
    let alloc = self.keys.allocator();
    let mut tests = Tree {
      nodes: Vec::new_in(alloc.clone()),
      members: Vec::new_in(alloc.clone()),
      operands: Vec::new_in(alloc.clone()),
    };
    tests.nodes.room(5 * self.keys.len() + 2)?;
    tests.operands.room(self.keys.len())?;
    let nodes = &mut tests.nodes;
    let keys = self.keys.iter().zip(&from.values);
    let mut keys = keys.zip(0..=u8::MAX).peekable();
    while let Some(((key, value), n)) = keys.next() {
      let more = keys.peek().is_some();
      let at = tests.operands.len() as u32;
      let test = |op, negated, ends, operands| {
        Node::Test(Test {
          subject: Subject::Key(n),
          op,
          negated,
          folded: false,
          ends,
          operands,
        })
      };
      let null = |negated| test(Op::Null, negated, FREE, 0..0);
      let beyond = |end| match key.descending != backward {
        false => test(Op::Range, false, (end, Bound::Unbounded), at..at + 1),
        true => test(Op::Range, false, (Bound::Unbounded, end), at..at + 1),
      };
      // the nulls lie behind every value, as this page is read
      let last = key.member.nullable && (key.nulls == NullPlace::Last) != backward;
      let (beyond, level) = match value {
        Some(v) => {
          tests.operands.push(v.copy_in(alloc)?);
          if n == 0 && more && !last {
            // it changes nothing, and an index can begin there
            nodes.push(Node::And(Group { len: 0 }));
            nodes.push(beyond(Bound::Included(at)))
          }
          let nulls = last.then(|| null(false));
          (
            [Some(beyond(Bound::Excluded(at))), nulls],
            test(Op::In, false, FREE, at..at + 1),
          )
        }
        None => ([(!last).then(|| null(true)), None], null(false)),
      };
      let several = beyond.iter().flatten().count() + usize::from(more);
      match several {
        0 => nodes.push(Node::Never),
        1 => {}
        _ => nodes.push(Node::Or(Group { len: 0 })),
      }
      nodes.extend(beyond.into_iter().flatten());
      if more {
        nodes.push(Node::And(Group { len: 0 }));
        nodes.push(level)
      }
    }
    let all = nodes.len() as u32;
    for (at, node) in (1..).zip(nodes) {
      if let Node::And(group) | Node::Or(group) = node {
        group.len = all - at
      }
    }
    Ok(Seek { from, tests })
  }
}

/// The ends of a test that is no range.
const FREE: (Bound<u32>, Bound<u32>) = (Bound::Unbounded, Bound::Unbounded);

impl<A: Allocator> Order<A> {
  /// How one row stands to another, each by its value for every key. A backward page has the order
  /// turned round.
  ///
  /// It asks for no memory, and looks no further than the first key that tells the two apart.
  pub(crate) fn compare<'a, 'b>(
    &self,
    a: impl IntoIterator<Item = Option<ValueRef<'a>>>,
    b: impl IntoIterator<Item = Option<ValueRef<'b>>>,
  ) -> Ordering {
    let values = self.keys.iter().zip(a.into_iter().zip(b));
    let mut each = values.map(|(key, (a, b))| key.compare(a, b));
    each.find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
  }
}

impl OrderKey {
  /// The key that is asked for, if one value with an order stands there.
  fn find<A: Allocator>(
    of: &'static Meta,
    asked: RawSortKey,
    order: NullOrder,
    links: &mut Vec<Reach, A>,
  ) -> Result<Self, Rejection> {
    let field = FieldPath::new(of, asked.at());
    let unknown = || Rejection::Unknown(UnknownRejection::new(field));
    let many = || Rejection::NotOne(NotOneRejection::new(field));
    // the last row on the way, the way on from there, what stands at its end so far, and the last
    // word on it that says where nulls go
    let (mut row, mut member, mut found) = (of, Reached::own(Steps::NONE), None);
    let (mut here, mut said) = (Some(of), None);
    for hop in asked.at().iter() {
      let has = here.ok_or_else(unknown)?;
      member.at = member.at.and(hop).ok_or_else(unknown)?;
      match hop {
        Hop::Member(n) => {
          let m = has.members().get(usize::from(n)).ok_or_else(unknown)?;
          if !matches!(m.list(), ListKind::No) {
            return Err(many());
          }
          member.nullable |= m.is_nullable();
          said = m.nulls().or(said);
          (here, found) = (m.inside(), Some(m))
        }
        Hop::Relation(n) => {
          has.relations().get(usize::from(n)).ok_or_else(unknown)?;
          let reach = Reach::new(row, member.at).ok().filter(Reach::is_one);
          let reach = reach.ok_or_else(many)?;
          member.route.push(place(links, reach)?);
          (row, here, found) = (reach.far(), Some(reach.far()), None);
          (member.at, member.nullable, said) = (Steps::NONE, true, None)
        }
      }
    }
    let meta = found.filter(|m| m.kind().is_some() && m.ops().ord());
    let meta = meta.ok_or_else(unknown)?;
    match asked.sent() {
      Some(Sent::Null) => return Err(Rejection::Null(NullRejection::new(field, None))),
      Some(Sent::Place) if !meta.has_client_nulls() => {
        return Err(Rejection::NullPlace(NullPlaceRejection::new(field)));
      }
      _ => {}
    }
    let descending = asked.is_descending();
    let nulls = match (asked.nulls().or(said), order) {
      _ if !member.nullable => NullPlace::First,
      (Some(place), _) => place,
      (None, NullOrder::First) => NullPlace::First,
      (None, NullOrder::Last) => NullPlace::Last,
      (None, NullOrder::Smallest) if descending => NullPlace::Last,
      (None, NullOrder::Smallest) => NullPlace::First,
      (None, NullOrder::Largest) if descending => NullPlace::First,
      (None, NullOrder::Largest) => NullPlace::Last,
      (None, NullOrder::Explicit) => {
        return Err(Rejection::UnsaidNulls(UnsaidNullsRejection::new(field)));
      }
    };
    Ok(Self {
      member,
      meta,
      descending,
      nulls,
    })
  }

  fn compare(&self, a: Option<ValueRef<'_>>, b: Option<ValueRef<'_>>) -> Ordering {
    let first = self.nulls == NullPlace::First;
    match (a, b) {
      (None, None) => Ordering::Equal,
      (None, Some(_)) if first => Ordering::Less,
      (Some(_), None) if !first => Ordering::Less,
      (None, _) | (_, None) => Ordering::Greater,
      (Some(a), Some(b)) => {
        // values of two kinds stand by their kinds: a sort may panic where an order is none
        let kinds = || (a.kind() as u8).cmp(&(b.kind() as u8));
        let o = a.partial_cmp(&b).unwrap_or_else(kinds);
        if self.descending { o.reverse() } else { o }
      }
    }
  }
}

impl Reached {
  /// A member of the row itself that is never null.
  fn own(at: Steps) -> Self {
    Self {
      route: Route::default(),
      at,
      nullable: false,
    }
  }

  /// The whole way to it, as whoever asks is told of it. `links` are those of its plan.
  pub(crate) fn way(&self, links: &[Reach]) -> Steps {
    let route = self.route().iter().map(|n| links[usize::from(*n)].path());
    let row = route.fold(Steps::NONE, |way, link| way.then(link.at()));
    row.then(self.at)
  }
}

impl Route {
  /// One reference more. A way has no more steps than there is room for here.
  fn push(&mut self, link: u16) {
    self.at[usize::from(self.len)] = link;
    self.len += 1
  }
}

/// The place of a relation among those that a plan passes, each of which stands there once.
fn place<A: Allocator>(links: &mut Vec<Reach, A>, reach: Reach) -> Result<u16, Rejection> {
  let known = links.iter().position(|link| *link == reach);
  let at = known.unwrap_or(links.len());
  if known.is_none() {
    links.give(reach)?
  }
  u16::try_from(at).map_err(|_| Rejection::over(Limit::Joins))
}

/// Goes through what a part of a key consists of: itself, or the members of a composite, one inside
/// another too. `false`: no such member, or a path would have more than eight steps.
fn scalars(of: &'static Meta, part: Steps, f: &mut dyn FnMut(Steps, &'static MemberMeta)) -> bool {
  let mut one = |at: Steps, m: &'static MemberMeta| {
    if m.inside().is_none() {
      f(at, m)
    }
    true
  };
  let Some(m) = member(of, part) else {
    return false;
  };
  one(part, m);
  m.inside().is_none_or(|of| leaves(of, part, &mut one))
}
