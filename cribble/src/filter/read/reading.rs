//! What was read so far: a filter that grows in one place, and how much was sent of it.
use super::*;
use crate::meta::try_leaves;
use core::ops::ControlFlow;

/// A filter that is being read.
///
/// What was sent is held to the gate's own limits before anything is made of it. So a limit that is
/// passed is said whatever memory there is, and before anything else that is wrong.
pub(super) struct Reading<A: Allocator> {
  limits: Limits,
  /// The operators, and the filters inside others that say nothing.
  nodes: usize,
  operands: usize,
  bytes: usize,
  /// So many operands there are, once those have come for which a list was given room before. It may
  /// lie behind `operands`.
  awaited: usize,
  /// The groups that are open.
  groups: usize,
  /// The collections and relations that are open.
  scopes: usize,
  /// What is open and what is closed, in one list: whoever closes something knows where it began.
  made: Made<A>,
  /// Nothing more is made: what is there is refused, whatever comes behind it.
  done: bool,
  /// No memory was left. Then nothing more is measured, but all of it is still counted.
  ended: bool,
  /// The limit that was passed. Nothing more is read.
  over: Option<Rejection>,
}

impl<A: Allocator> Reading<A> {
  /// Whether a limit was passed.
  pub(super) const fn is_over(&self) -> bool {
    self.over.is_some()
  }

  /// Where the next node will stand.
  pub(super) const fn here(&self) -> usize {
    self.made.nodes.len()
  }

  /// Whether nothing more is made.
  pub(super) const fn is_done(&self) -> bool {
    self.done
  }
}

impl<A: Allocator> fmt::Debug for Reading<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.made.fmt(f)
  }
}

impl<A: Allocator + Clone> Reading<A> {
  pub(super) fn new(limits: Limits, alloc: A) -> Self {
    Self {
      limits,
      nodes: 0,
      operands: 0,
      bytes: 0,
      awaited: 0,
      groups: 0,
      scopes: 0,
      made: Made::nothing(alloc),
      done: false,
      ended: false,
      over: None,
    }
  }

  /// All of it. What says nothing is every row.
  pub(super) fn into_request<E: Entity>(mut self) -> Request<E, A> {
    self.go(|r| r.close(|made| made.one(0)));
    match self.over {
      Some(why) => Request::refused(why),
      None if self.ended => Request::refused(Rejection::OutOfMemory),
      None => Filter::from(RawFilter(Ok(self.made))).into(),
    }
  }

  /// Reads on, unless a limit was passed.
  pub(super) fn go(&mut self, read: impl FnOnce(&mut Self) -> Result<(), Rejection>) {
    if self.over.is_none()
      && let Err(why) = read(self)
    {
      self.over = Some(why)
    }
  }

  fn node(&mut self) -> Result<(), Rejection> {
    self.nodes += 1;
    self.limits.hold(Limit::Nodes, self.nodes)
  }

  /// Counts a filter that is absent: no condition, and still held against the node limit.
  pub(super) fn absent(&mut self) -> Option<()> {
    self.go(|r| r.node());
    (!self.is_over()).then_some(())
  }

  /// Counts an absent filter inside an `or`, leaving it out of the disjunction.
  pub(super) fn skip(&mut self, or: &mut Either<A>) -> Option<()> {
    or.empty = false;
    self.absent()
  }

  /// Whether one more collection or relation may be open.
  fn scope(&self) -> Result<(), Rejection> {
    self.limits.hold(Limit::Scopes, self.scopes + 1)
  }

  /// Whether one more group may be open.
  pub(super) fn deeper(&self) -> Result<(), Rejection> {
    self.limits.hold(Limit::Depth, self.groups + 1)
  }

  /// The way to a member that lies beyond another. `None`: a limit was passed.
  pub(super) fn way(&mut self, at: Steps, to: Steps) -> Option<Steps> {
    let way = at.join(to);
    match way {
      Some(way) => self.go(|r| r.limits.hold(Limit::Steps, way.len())),
      None => self.go(|r| Err(r.limits.over(Limit::Steps))),
    }
    way.filter(|_| !self.is_over())
  }

  /// Adds to what is made, unless nothing more is.
  fn make(&mut self, add: impl FnOnce(&mut Made<A>) -> Result<(), Over>) -> Result<(), Rejection> {
    if self.done { Ok(()) } else { self.close(add) }
  }

  /// Closes what was open before nothing more was made: what is refused stands in it.
  fn close(&mut self, add: impl FnOnce(&mut Made<A>) -> Result<(), Over>) -> Result<(), Rejection> {
    if self.ended {
      return Ok(());
    }
    match add(&mut self.made) {
      Err(Over::Limit(which)) => return Err(self.limits.over(which)),
      Err(Over::Memory) => (self.done, self.ended) = (true, true),
      Ok(()) => {}
    }
    Ok(())
  }

  /// One operator.
  pub(super) fn operator(
    &mut self,
    add: impl FnOnce(&mut Made<A>) -> Result<(), Over>,
  ) -> Result<(), Rejection> {
    self.node()?;
    self.make(add)
  }

  /// One operator on what a collection or a relation has: a scope that is open for it alone.
  pub(super) fn opened(
    &mut self,
    add: impl FnOnce(&mut Made<A>) -> Result<(), Over>,
  ) -> Result<(), Rejection> {
    self.scope()?;
    self.operator(add)
  }

  /// One test on a member, or on how many there are.
  pub(super) fn test(
    &mut self,
    on: On,
    add: impl FnOnce(&mut Made<A>, Subject) -> Result<(), Over>,
  ) -> Result<(), Rejection> {
    if on.sort.is_count() {
      self.opened(|made| made.counted(on.at, add))
    } else {
      self.operator(|made| add(made, Subject::Member(on.at)))
    }
  }

  /// What may not be said. It is the last node that is made, but for those that close.
  pub(super) fn wrong(&mut self, wrong: WrongSaid) -> Result<(), Rejection> {
    self.operator(|made| made.node(Said::Wrong(wrong)))?;
    self.done = true;
    Ok(())
  }

  /// Refuses what stands at that node, and drops what stands behind it.
  pub(super) fn refuse(&mut self, node: usize, wrong: WrongSaid) {
    if !self.ended {
      self.made.nodes.truncate(node + 1);
      self.made.nodes[node] = Said::Wrong(wrong);
      self.done = true
    }
  }

  /// Reads the texts of one member without their case, from that node on.
  pub(super) fn fold(&mut self, from: usize) {
    if !self.ended {
      self.made.fold(from)
    }
  }
}

/// Levels: one member, one filter of a group, one condition on what a collection or a relation has.
impl<A: Allocator + Clone> Reading<A> {
  /// Lets `read` read what is said there, and closes the reader behind it.
  pub(super) fn level<At, T>(
    &mut self,
    on: On,
    read: impl FnOnce(&mut Reader<'_, At, A>) -> T,
  ) -> T {
    let mut level = Reader::over(self, on);
    let out = read(&mut level);
    level.end();
    out
  }

  /// What `read` reads, as one filter inside the others. `close` closes it, from its first node on.
  /// One that says nothing is counted too, or a list of them had no end.
  fn inside<At, T>(
    &mut self,
    on: On,
    read: impl FnOnce(&mut Reader<'_, At, A>) -> T,
    close: impl FnOnce(&mut Made<A>, usize) -> Result<(), Over>,
  ) -> T {
    let (idle, nodes, from) = (self.done, self.nodes, self.here());
    let out = self.level(on, read);
    self.go(|r| {
      if r.nodes == nodes {
        r.node()?
      }
      if idle {
        return Ok(());
      }
      r.close(|made| close(made, from))
    });
    out
  }

  /// One filter of a group. `None`: a limit was passed, and nothing was read.
  pub(super) fn entry<At, T>(
    &mut self,
    on: On,
    read: impl FnOnce(&mut Reader<'_, At, A>) -> T,
    close: impl FnOnce(&mut Made<A>, usize) -> Result<(), Over>,
  ) -> Option<T> {
    self.go(|r| r.deeper());
    if self.is_over() {
      return None;
    }
    self.groups += 1;
    let out = self.inside(on, read, close);
    self.groups -= 1;
    Some(out)
  }

  /// The filter of a `not`.
  pub(super) fn not<At, T>(
    &mut self,
    on: On,
    read: impl FnOnce(&mut Reader<'_, At, A>) -> T,
  ) -> Option<T> {
    self.entry(on.under(Ask::Not), read, |made, from| {
      made.one(from)?;
      made.not(from)?;
      // denied twice it is itself, and several conditions are the conditions
      made.nodes.pop_if(|last| matches!(last, Said::All(_)));
      Ok(())
    })
  }

  /// One filter of an `or`.
  pub(super) fn either<At, T>(
    &mut self,
    or: &mut Either<A>,
    on: On,
    read: impl FnOnce(&mut Reader<'_, At, A>) -> T,
  ) -> Option<T> {
    mem::swap(&mut self.made.nodes, &mut or.nodes);
    or.empty = false;
    let n = &mut or.filters;
    let out = self.entry(on.under(Ask::Or), read, |made, from| {
      *n += 1;
      made.either(from, *n)
    });
    mem::swap(&mut self.made.nodes, &mut or.nodes);
    out
  }

  /// An `or` that is there from now on, be it empty.
  pub(super) fn or(&self) -> Either<A> {
    Either {
      nodes: Vec::new_in(self.made.alloc()),
      filters: 0,
      empty: true,
      idle: self.done,
    }
  }

  /// Puts an `or` behind what is made, as one node.
  pub(super) fn end_or(&mut self, or: Either<A>) -> Result<(), Rejection> {
    if or.empty {
      self.node()?
    }
    if or.idle {
      return Ok(());
    }
    self.close(|made| {
      let from = made.nodes.len();
      made.nodes.join(or.nodes)?;
      if or.filters == 1 {
        // one with several conditions is these conditions
        made.nodes.pop_if(|last| matches!(last, Said::All(_)));
        return Ok(());
      }
      made.group(from, true)
    })
  }

  /// A condition on what a collection or a relation has. `None`: a limit was passed, and nothing was
  /// read.
  pub(super) fn each<At, T>(
    &mut self,
    at: Steps,
    (by, negated): (Quant, bool),
    one: On,
    read: impl FnOnce(&mut Reader<'_, At, A>) -> T,
  ) -> Option<T> {
    self.go(|r| r.node().and_then(|()| r.scope()));
    if self.is_over() {
      return None;
    }
    self.scopes += 1;
    let out = self.inside(one, read, |made, from| {
      made.one(from)?;
      made.through(from, at, by)?;
      if negated { made.not(from) } else { Ok(()) }
    });
    self.scopes -= 1;
    Some(out)
  }
}

/// The filters of an `or`, each a node by itself. They lie apart, since others may come between.
pub(super) struct Either<A: Allocator> {
  nodes: Vec<Said, A>,
  /// So many of them were made.
  filters: usize,
  /// None was read yet.
  empty: bool,
  /// Nothing more was made when it was opened.
  idle: bool,
}

/// Operands.
impl<A: Allocator + Clone> Reading<A> {
  /// Counts an operand of so many bytes.
  fn weighed(&mut self, bytes: usize) -> Result<(), Rejection> {
    self.operands += 1;
    self.limits.hold(Limit::Operands, self.operands)?;
    self.bytes += bytes;
    self.limits.hold(Limit::Bytes, self.bytes)
  }

  /// Counts an operand, and measures it as long as there is memory.
  fn weigh(&mut self, v: ValueRef<'_>) -> Result<(), Rejection> {
    if self.ended {
      return self.weighed(0);
    }
    self.limits.hold_operand(v)?;
    self.weighed(Operand::len_of(v))
  }

  /// Counts the operand of one operator, or an item of one. Of a composite it counts the members.
  pub(super) fn value<S: Compared>(&mut self, v: &S::Operand) -> Result<(), Rejection> {
    match (S::as_cell(v), S::FACTS.inside()) {
      (Cell::Value(v), _) => self.weigh(v),
      (Cell::Row(whole), Some(of)) => match try_leaves(of(), Steps::NONE, &mut |at, _| {
        let v = Cell::Row(whole).at(at);
        let res = match v {
          Cell::Value(v) => self.weigh(v),
          _ => self.weighed(0),
        };
        match res {
          Ok(()) => ControlFlow::Continue(matches!(v, Cell::Row(_))),
          Err(why) => ControlFlow::Break(why),
        }
      }) {
        ControlFlow::Continue(()) => Ok(()),
        ControlFlow::Break(None) => Err(self.limits.over(Limit::Steps)),
        ControlFlow::Break(Some(why)) => Err(why),
      },
      _ => self.weighed(0),
    }
  }

  /// Counts a text that is searched for. A prefix is a range, and has the first text behind all that
  /// begin with it for its other end.
  pub(super) fn needle(&mut self, op: Op, needle: &str) -> Result<(), Rejection> {
    if matches!(op, Op::Matches) && !self.ended {
      self.limits.hold(Limit::Pattern, needle.len())?
    }
    self.text(needle.len())?;
    match op {
      Op::Range => after(needle, false).map_or(Ok(()), |(same, next)| {
        self.text(same.len() + next.len_utf8())
      }),
      _ => Ok(()),
    }
  }

  /// Counts one text of so many bytes.
  fn text(&mut self, bytes: usize) -> Result<(), Rejection> {
    if self.ended {
      return self.weighed(0);
    }
    self.limits.hold(Limit::OperandBytes, bytes)?;
    self.weighed(bytes)
  }

  /// Counts the ends of a range, each as often as the tests take it that are made of it.
  pub(super) fn ends<P: Scalar>(
    &mut self,
    ask: Ask,
    of: &Range<P::Value>,
  ) -> Result<(), Rejection> {
    let ends: [ValueRef<'_>; 2] = [&of.start, &of.end].map(|v| P::lower(v).into());
    if !self.ended {
      // before they are compared: that is work which grows with them
      ends.iter().try_for_each(|v| self.limits.hold_operand(*v))?
    }
    let times = taken(ask, ends[0].partial_cmp(&ends[1]));
    let mut each = ends.into_iter().zip(times);
    each.try_for_each(|(v, n)| (0..n).try_for_each(|_| self.weigh(v)))
  }

  /// Whether one operator may have so many items.
  pub(super) fn fits(&self, items: usize) -> Result<(), Rejection> {
    self.limits.hold(Limit::Items, items)
  }

  /// Counts the items of one operator.
  pub(super) fn items<S: Compared>(
    &mut self,
    mut of: impl ExactSizeIterator<Item = S::Operand>,
  ) -> Result<(), Rejection> {
    self.fits(of.len())?;
    of.try_for_each(|v| self.value::<S>(&v))
  }

  /// An element, or each of them, is one of those values.
  pub(super) fn among<S: Compared>(
    &mut self,
    at: Steps,
    of: impl ExactSizeIterator<Item = S::Operand> + Clone,
    by: Quant,
  ) -> Result<(), Rejection> {
    self.items::<S>(of.clone())?;
    self.opened(|made| {
      let from = made.nodes.len();
      made.list::<S>(Subject::Member(Steps::NONE), of, false, false)?;
      made.through(from, at, by)
    })
  }
}

/// The operators that take a list.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Takes {
  In,
  NotIn,
  HasAny,
  WithinSet,
  /// Each value of `hasAll` is a condition by itself, so nothing is gathered.
  HasAll,
}

impl Takes {
  /// Its place in a [`Reader`]. No member has two operators of one place.
  pub(super) const fn place(self) -> usize {
    match self {
      Self::In | Self::HasAny => 0,
      Self::NotIn | Self::WithinSet => 1,
      Self::HasAll => 2,
    }
  }
}

/// A list of operands that is open. It lies apart until it is closed, since what a test compares
/// with stands in one piece, and other operands may come between.
pub(super) struct Open<A: Allocator> {
  takes: Takes,
  items: usize,
  /// Its operands, and no node.
  of: Made<A>,
}

#[cfg(test)]
impl<A: Allocator> Open<A> {
  /// How many operands have room in it.
  pub(super) fn room(&self) -> usize {
    self.of.operands.capacity()
  }
}

impl<A: Allocator + Clone> Reading<A> {
  /// A list that is there from now on, be it empty.
  pub(super) fn open(&mut self, takes: Takes, on: On) -> Open<A> {
    self.go(|r| match takes {
      Takes::HasAll => Ok(()),
      Takes::In | Takes::NotIn if !on.sort.is_count() => r.node(),
      _ => r.scope().and_then(|()| r.node()),
    });
    Open {
      takes,
      items: 0,
      of: Made::nothing(self.made.alloc()),
    }
  }

  /// Room for so many more, as far as the limits let them come, beside those that other lists still
  /// wait for: an arena takes no room back. Whoever says how many come may be wrong, so it is no fault
  /// if there is no such room.
  pub(super) fn reserve(&mut self, list: &mut Open<A>, more: usize) {
    if self.done || self.is_over() || matches!(list.takes, Takes::HasAll) {
      return;
    }
    let left = |limit, n| (self.limits.get(limit) as usize).saturating_sub(n);
    let come = self.operands.max(self.awaited);
    let most = left(Limit::Items, list.items).min(left(Limit::Operands, come));
    let more = more.min(most);
    if list.of.operands.try_reserve(more).is_ok() {
      self.awaited = come + more
    }
  }

  /// One value more.
  pub(super) fn push<'t, S, T>(
    &mut self,
    list: &mut Open<A>,
    v: &'t T,
    at: Steps,
  ) -> Result<(), Rejection>
  where
    S: Compared<Operand = &'t T>,
    T: ?Sized + 't,
  {
    list.items += 1;
    self.fits(list.items)?;
    if matches!(list.takes, Takes::HasAll) {
      return self.among::<S>(at, iter::once(v), Quant::Any);
    }
    self.value::<S>(&v)?;
    self.make(|_| list.of.give::<S>(&v, false))
  }

  /// Puts a list behind what is made.
  pub(super) fn shut(&mut self, list: Open<A>, on: On) -> Result<(), Rejection> {
    let Open { takes, items, of } = list;
    let negated = matches!(takes, Takes::NotIn);
    let by = match takes {
      Takes::In | Takes::NotIn if on.sort.is_count() => {
        return self.make(|made| {
          made.counted(on.at, |made, count| {
            made.gathered(count, of, items, negated)
          })
        });
      }
      Takes::In | Takes::NotIn => {
        return self.make(|made| made.gathered(Subject::Member(on.at), of, items, negated));
      }
      Takes::HasAny => Quant::Any,
      Takes::WithinSet => Quant::All,
      Takes::HasAll => return Ok(()),
    };
    self.make(|made| {
      let from = made.nodes.len();
      made.gathered(Subject::Member(Steps::NONE), of, items, false)?;
      made.through(from, on.at, by)
    })
  }
}

/// What a reader makes and no hand does: a filter that is put together out of order.
impl<A: Allocator + Clone> Made<A> {
  /// Closes what stands there, from a node on, to one node. Nothing is every row.
  pub(super) fn one(&mut self, from: usize) -> Result<(), Over> {
    let n = self.nodes.len() - from;
    match self.nodes.last() {
      Some(last) if n > 0 && last.len() as usize + 1 == n => Ok(()),
      _ => self.group(from, false),
    }
  }

  /// Closes the `n`th filter of an `or`. One that is an `or` itself is a part of this one, once
  /// there is another beside it.
  fn either(&mut self, from: usize, n: usize) -> Result<(), Over> {
    self.one(from)?;
    if n > 1 {
      self.nodes.pop_if(|last| matches!(last, Said::Any(_)));
    }
    if n == 2 && matches!(self.nodes[from - 1], Said::Any(_)) {
      self.nodes.remove(from - 1);
    }
    Ok(())
  }

  /// A test on how many a collection or a relation has.
  fn counted(
    &mut self,
    at: Steps,
    test: impl FnOnce(&mut Self, Subject) -> Result<(), Over>,
  ) -> Result<(), Over> {
    let from = self.nodes.len();
    test(self, Subject::Count)?;
    self.through(from, at, Quant::Count)
  }

  /// A test on a list whose operands were gathered apart.
  fn gathered(&mut self, on: Subject, of: Self, items: usize, negated: bool) -> Result<(), Over> {
    let bytes = self.bytes + of.bytes;
    cap(self.operands.len() + of.operands.len(), Limit::Operands)?;
    cap(bytes, Limit::Bytes)?;
    self.bytes = bytes;
    let test = TestSaid {
      negated,
      items: items as u32,
      ..TestSaid::new(on, Op::In)
    };
    self.test(test, |out| Ok(out.operands.join(of.operands)?))
  }

  /// Has the tests of one text member read their texts without their case, from that node on. No
  /// order is among them, so a range is a prefix.
  fn fold(&mut self, from: usize) {
    for node in &mut self.nodes[from..] {
      match node {
        Said::Wrong(wrong) if wrong.fault.folds() => wrong.usage = wrong.usage.map(Use::folded),
        Said::Test(test) if !matches!(test.op, Op::Null) => {
          test.folded = true;
          let given = &mut self.operands[test.first as usize..][..test.count as usize];
          for v in &mut *given {
            if let Given::Value(Operand::Text(v)) = v {
              v.as_mut_str().make_ascii_lowercase()
            }
          }
          if matches!(test.op, Op::Range)
            && let [
              Given::Value(Operand::Text(p)),
              Given::Value(Operand::Text(end)),
            ] = given
            && let Some((same, next)) = after(p.as_str(), false)
          {
            // it stays as long as it was: a letter became another
            end.truncate(same.len());
            end.push(next)
          }
        }
        _ => {}
      }
    }
  }
}
