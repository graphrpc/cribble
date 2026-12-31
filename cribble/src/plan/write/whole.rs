//! A whole composite against a list of them. It is equal to one of them if each part is, and differs
//! from each if some part does. A null part is equal to a null part.
use super::*;

/// What is done with a part of a value: its way, its metadata, and the place of its operand.
type Part<'f, W> =
  &'f mut dyn FnMut(&mut W, Steps, &'static MemberMeta, usize) -> Result<(), Rejection>;

impl<A: Allocator + Clone> Walk<'_, A> {
  /// `nullable`: whether the composite itself can be null.
  pub(super) fn whole(
    &mut self,
    at: Steps,
    here: &Here,
    (of, nullable): (&'static Meta, bool),
    said: &TestSaid,
    neg: bool,
  ) -> Result<Option<bool>, Rejection> {
    let (from, end) = (
      said.first() as usize,
      (said.first() + said.count()) as usize,
    );
    // each part of each value is put to the policy, before anything is said of one. One that is null
    // is asked for by a test for null
    let (mut next, mut values) = (from, 0);
    while next < end {
      next = self.parts(of, at, next..end, &mut |walk, at, _, i| {
        let op = match walk.given[i] {
          Given::Null => Op::Null,
          _ => Op::In,
        };
        let usage = Use::Test(TestUse::new(op, neg, false));
        walk.names.ask(at, here, usage)
      })?;
      values += 1
    }
    if values != said.items() {
      return Err(here.unknown(at));
    }
    let ask = asked(said);
    let mut plain = !nullable;
    let fits = leaves(of, at, &mut |_, m| {
      plain &= !m.is_nullable();
      plain
    });
    if plain && fits {
      return self.keys(at, here, of, from..end, neg, ask);
    }
    let mut all = self.open(true)?;
    if nullable {
      let there = self.null(Subject::Member(at), true)?;
      all.meets(there)
    }
    let (mut some, mut next) = (self.open(neg)?, from);
    while next < end {
      let one = self.open(!neg)?;
      next = self.parts(of, at, next..end, &mut |walk, at, m, i| {
        walk.part(at, here.path(at), m, i, neg, ask)
      })?;
      let one = self.close(one);
      some.meets(one)
    }
    let some = self.close(some);
    all.meets(some);
    Ok(self.close(all))
  }

  /// Goes through the parts of the first value there, the way of whoever wrote them, and says where
  /// the next one begins.
  fn parts(
    &mut self,
    of: &'static Meta,
    at: Steps,
    operands: Range<usize>,
    f: Part<'_, Self>,
  ) -> Result<usize, Rejection> {
    let cut = || Rejection::Unknown(UnknownRejection::new(FieldPath::new(of, Steps::NONE)));
    let (mut next, mut done) = (operands.start, Ok(()));
    let fits = leaves(of, at, &mut |at, m| {
      let i = next;
      if done.is_ok() {
        done = if i < operands.end {
          f(self, at, m, i)
        } else {
          Err(cut())
        };
        next += 1
      }
      done.is_ok() && matches!(self.given[i], Given::Inside)
    });
    done?;
    if !fits {
      return Err(self.limits.over(Limit::Steps));
    }
    if next == operands.start {
      Err(cut())
    } else {
      Ok(next)
    }
  }

  /// One part: it is equal, or, turned round, it differs. There a null differs from every value.
  fn part(
    &mut self,
    at: Steps,
    field: FieldPath,
    m: &'static MemberMeta,
    i: usize,
    neg: bool,
    ask: Option<Ask>,
  ) -> Result<(), Rejection> {
    let on = Subject::Member(at);
    match (&self.given[i], m.kind()) {
      (Given::Null, _) if m.is_nullable() => {
        self.null(on, neg)?;
      }
      (Given::Inside, None) => {
        if m.is_nullable() {
          self.null(on, !neg)?;
        }
      }
      (_, Some(kind)) => {
        let from = self.out.operands.len() as u32;
        let v = self.operand(i, kind, field, ask)?;
        self.out.operands.give(v)?;
        self.is_in(on, from..from + 1, neg)?;
        if neg && m.is_nullable() {
          self.null(on, false)?;
        }
      }
      _ => return Err(Rejection::Null(NullRejection::new(field, ask))),
    }
    Ok(())
  }

  /// The same where nothing can be null: a set of keys, in one node.
  fn keys(
    &mut self,
    at: Steps,
    here: &Here,
    of: &'static Meta,
    operands: Range<usize>,
    neg: bool,
    ask: Option<Ask>,
  ) -> Result<Option<bool>, Rejection> {
    let (members, from) = (self.out.members.len(), self.out.operands.len() as u32);
    let mut room = Ok(());
    leaves(of, at, &mut |at, m| {
      if m.kind().is_some() && room.is_ok() {
        room = self.out.members.give(at)
      }
      true
    });
    room?;
    let mut next = operands.start;
    while next < operands.end {
      next = self.parts(of, at, next..operands.end, &mut |walk, at, m, i| match (
        &walk.given[i],
        m.kind(),
      ) {
        (Given::Inside, None) => Ok(()),
        (_, Some(kind)) => {
          let v = walk.operand(i, kind, here.path(at), ask)?;
          Ok(walk.out.operands.give(v)?)
        }
        _ => Err(Rejection::Null(NullRejection::new(here.path(at), ask))),
      })?
    }
    let operands = from..self.out.operands.len() as u32;
    if let [one] = self.out.members[members..] {
      self.out.members.truncate(members);
      return self.is_in(Subject::Member(one), operands, neg);
    }
    self.out.nodes.give(Node::Keys(Keys {
      members: members as u32..self.out.members.len() as u32,
      negated: neg,
      operands,
    }))?;
    Ok(None)
  }
}
