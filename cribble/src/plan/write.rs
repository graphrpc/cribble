//! Writes a filter as a tree of a plan: without `not`, each node held against the metadata, and each
//! name put to the policy before anything is said of its own operands.
//!
//! It calls itself for each group and each scope, and holds both to their limits as it opens them. So
//! no filter reaches the end of the stack. A whole composite that is compared becomes up to three
//! groups more inside each other, which `Depth` does not count: it is about what was said.
use super::*;
use crate::{
  Ask, BadValue, Cost, FieldPath, HoldsForm, KindName, Limit, Limits, ListKind, OpSet, Policy, Use,
  filter::{Fault, Given, Made, Said, TestSaid, ThroughSaid, WrongSaid},
  kind,
  meta::leaves,
  number::Limbs,
  ops::{OpsOn, Ordered},
  path::Hop,
  policy::{InsideUse, TestUse},
  rejection::*,
  value::BadKind,
};
use core::mem;

mod names;
#[cfg(test)]
mod tests;
mod whole;

use names::Names;
pub(super) use names::{ask_keys, ask_ways};

/// Where a condition stands in the filter that gets it.
#[derive(Clone, Copy, Default)]
pub(super) struct Spot {
  /// Whether it is turned round there. Then a row for which it says nothing would be lost.
  pub(super) negated: bool,
  /// How many groups are around it.
  pub(super) groups: usize,
}

/// What a condition can name: the members of a row or of an element, the element itself, or how
/// many there are.
#[derive(Clone, Copy)]
struct Here {
  /// The type whose members and relations it names, if there is one.
  of: Option<&'static Meta>,
  /// Of an element: the collection that has it.
  item: Option<Field>,
  /// Whether nothing can be named but how many there are.
  counts: bool,
  /// How whoever asked is told of what stands here itself.
  whole: FieldPath,
  /// Whether it lies beneath something restricted.
  restricted: bool,
  /// Whether an element may be null, and so every member of it.
  nullable: bool,
}

/// A member at the end of a way that passes no relation.
#[derive(Clone, Copy)]
struct Field {
  path: FieldPath,
  /// The type that has it.
  of: &'static Meta,
  meta: &'static MemberMeta,
  /// Whether a composite above it is restricted.
  above: bool,
  /// Whether it can be null, or a composite above it can.
  nullable: bool,
}

impl Field {
  /// Whether it is restricted, or lies beneath something that is.
  fn is_restricted(&self) -> bool {
    self.above || self.of.restricts(self.meta.policy())
  }
}

impl Here {
  fn row(of: &'static Meta) -> Self {
    Self {
      of: Some(of),
      item: None,
      counts: false,
      whole: FieldPath::new(of, Steps::NONE),
      restricted: false,
      nullable: false,
    }
  }

  fn element(of: Field) -> Self {
    let nullable = match of.meta.list() {
      ListKind::List(list) => list.is_nullable(),
      ListKind::Set(set) => set.is_nullable(),
      ListKind::No => false,
    };
    Self {
      of: of.meta.inside(),
      item: Some(Field { nullable, ..of }),
      counts: false,
      whole: of.path,
      restricted: of.is_restricted(),
      nullable,
    }
  }

  fn count(whole: FieldPath) -> Self {
    Self {
      of: None,
      item: None,
      counts: true,
      whole,
      restricted: false,
      nullable: false,
    }
  }

  fn path(&self, at: Steps) -> FieldPath {
    match self.of {
      Some(of) if !at.is_empty() => FieldPath::new(of, at),
      _ => self.whole,
    }
  }

  fn unknown(&self, at: Steps) -> Rejection {
    Rejection::Unknown(UnknownRejection::new(self.path(at)))
  }

  /// The member at the end of a way. No step: the element itself.
  fn field(&self, at: Steps) -> Result<Field, Rejection> {
    let unknown = || self.unknown(at);
    if at.is_empty() {
      return self.item.ok_or_else(unknown);
    }
    let mut of = self.of.ok_or_else(unknown)?;
    let (mut above, mut nullable) = (self.restricted, self.nullable);
    let mut hops = at.iter().peekable();
    while let Some(Hop::Member(n)) = hops.next() {
      let meta = of.members().get(usize::from(n)).ok_or_else(unknown)?;
      nullable |= meta.is_nullable();
      if hops.peek().is_none() {
        return Ok(Field {
          path: self.path(at),
          of,
          meta,
          above,
          nullable,
        });
      }
      if !matches!(meta.list(), ListKind::No) {
        return Err(Rejection::NotOne(NotOneRejection::new(self.path(at))));
      }
      above |= of.restricts(meta.policy());
      of = meta.inside().ok_or_else(unknown)?
    }
    Err(unknown())
  }

  /// The relation at the end of a way that passes no other.
  fn reach(&self, at: Steps) -> Result<Reach, Rejection> {
    Reach::new(self.of.ok_or_else(|| self.unknown(at))?, at)
  }
}

/// A way that goes on after a relation: up to the first one, and what is left.
fn beyond(at: Steps) -> Option<(Steps, Steps)> {
  let n = at.iter().position(|hop| matches!(hop, Hop::Relation(_)))? + 1;
  (n < at.len()).then(|| (at.first(n), at.skip(n)))
}

/// A filter that is being written.
struct Walk<'a, A: Allocator> {
  said: Vec<Said, A>,
  given: Vec<Given<A>, A>,
  names: Names<'a, A>,
  limits: &'a Limits,
  links: &'a mut Vec<Reach, A>,
  out: Tree<A>,
  /// The nodes still to be visited, the next one last.
  next: Vec<u32, A>,
  /// The groups that are open.
  groups: usize,
  /// Whether nothing that is written here may be null. Inside a collection or a relation it may:
  /// those have two answers.
  whole: bool,
  // the most of both so far
  depth: usize,
  scopes: usize,
}

/// A group that is being written, and where everything stood before it.
struct Open {
  and: bool,
  decided: bool,
  nodes: usize,
  members: usize,
  operands: usize,
  links: usize,
}

impl Open {
  /// A node that has one answer for every row is not written: it changes nothing here, or it decides
  /// the group.
  fn meets(&mut self, one: Option<bool>) {
    self.decided |= one.is_some_and(|holds| holds != self.and)
  }
}

impl<A: Allocator + Clone> Tree<A> {
  /// What a filter says of the rows of that type. Nothing else turns a filter into a part of a plan.
  ///
  /// `policy`: who is asked of each name in it, if anybody is.
  pub(super) fn write(
    of: &'static Meta,
    filter: Made<A>,
    links: &mut Vec<Reach, A>,
    policy: Option<&dyn Policy>,
    limits: &Limits,
  ) -> Result<(Self, Cost), Rejection> {
    Self::write_at(Spot::default(), of, filter, links, policy, limits)
  }

  /// The same for one that gets a place in another.
  pub(super) fn write_at(
    spot: Spot,
    of: &'static Meta,
    filter: Made<A>,
    links: &mut Vec<Reach, A>,
    policy: Option<&dyn Policy>,
    limits: &Limits,
  ) -> Result<(Self, Cost), Rejection> {
    let alloc = links.allocator().clone();
    let (said, given, bytes) = filter.into_parts();
    limits.hold(Limit::Nodes, said.len())?;
    limits.hold(Limit::Operands, given.len())?;
    limits.hold(Limit::Bytes, bytes)?;
    for node in &said {
      if let Said::Test(test) = node {
        limits.hold(Limit::Items, test.items() as usize)?
      }
    }
    for v in &given {
      if let Given::Value(v) = v {
        limits.hold_operand(v.get())?
      }
    }
    // no node is never every row
    let lost = || Rejection::NoGuard(NoGuardRejection::new(of));
    let last = said.len().checked_sub(1).ok_or_else(lost)?;
    let cost = Cost::default()
      .with_nodes(said.len() as u32)
      .with_operands(given.len() as u32)
      .with_bytes(bytes as u32);
    let mut walk = Walk {
      said,
      given,
      names: Names::new(policy, limits, alloc.clone()),
      limits,
      links,
      out: Self::empty_in(alloc.clone()),
      next: Vec::new_in(alloc),
      groups: spot.groups,
      whole: spot.negated,
      depth: 0,
      scopes: 0,
    };
    let one = walk.node(last, &Here::row(of), spot.negated)?;
    walk.settle(one)?;
    let cost = cost
      .with_depth(walk.depth as u32)
      .with_scopes(walk.scopes as u32);
    if walk.out.nodes.is_empty() {
      return Err(lost());
    }
    Ok((walk.out, cost))
  }
}

impl<A: Allocator + Clone> Walk<'_, A> {
  /// Writes the node at that place, turned round if `neg` says so. `Some`: every row has this one
  /// answer, and nothing was written.
  fn node(&mut self, mut at: usize, here: &Here, mut neg: bool) -> Result<Option<bool>, Rejection> {
    loop {
      return match self.said[at] {
        Said::Not(_) => {
          (at, neg) = (at - 1, !neg);
          continue;
        }
        Said::All(all) => self.group(at, all.len(), here, neg, !neg),
        Said::Any(any) => self.group(at, any.len(), here, neg, neg),
        Said::Test(test) => self.test(&test, here, neg),
        Said::Through(through) => self.through(at, &through, here, neg),
        Said::Wrong(wrong) => Err(self.wrong(&wrong, here, neg)?),
      };
    }
  }

  /// Why what a client wrote there is refused, if the policy lets the member or the relation be asked
  /// at all: of one that it does not, nothing else is said.
  fn wrong(&mut self, said: &WrongSaid, here: &Here, neg: bool) -> Result<Rejection, Rejection> {
    if let Some(usage) = said.usage() {
      self.names.ask(said.at(), here, usage.turned(neg))?
    }
    let field = here.path(said.at());
    Ok(match said.fault() {
      Fault::Null(ask) => Rejection::Null(NullRejection::new(field, ask)),
      Fault::Unfolded(ask) => Rejection::Unfolded(UnfoldedRejection::new(field, ask)),
      Fault::Unknown => Rejection::Unknown(UnknownRejection::new(field)),
    })
  }

  /// Refuses what can be null, where a row would be lost by it. It is asked of what was said, before
  /// an operand decides it: what folds away says nothing of its nulls.
  fn hold_null(&self, can_be: bool, field: FieldPath) -> Result<(), Rejection> {
    match self.whole && can_be {
      true => Err(Rejection::NullUnderNot(NullUnderNotRejection::new(field))),
      false => Ok(()),
    }
  }

  /// Writes the one answer that every row has, where something has to stand.
  fn settle(&mut self, one: Option<bool>) -> Result<(), OutOfMemory> {
    match one {
      Some(true) => self.out.nodes.give(Node::Always),
      Some(false) => self.out.nodes.give(Node::Never),
      None => Ok(()),
    }
  }

  fn group(
    &mut self,
    at: usize,
    len: u32,
    here: &Here,
    neg: bool,
    and: bool,
  ) -> Result<Option<bool>, Rejection> {
    self.groups += 1;
    self.limits.hold(Limit::Depth, self.groups)?;
    self.depth = self.depth.max(self.groups);
    // the nodes right inside are found from the last to the first, and visited from the first
    let (from, first) = (self.next.len(), at - len as usize);
    let mut end = at;
    while end > first {
      self.next.give(end as u32 - 1)?;
      end -= 1 + self.said[end - 1].len() as usize
    }
    let mut group = self.open(and)?;
    while self.next.len() > from
      && let Some(one) = self.next.pop()
    {
      let one = self.node(one as usize, here, neg)?;
      group.meets(one)
    }
    self.groups -= 1;
    Ok(self.close(group))
  }

  fn open(&mut self, and: bool) -> Result<Open, OutOfMemory> {
    let open = Open {
      and,
      decided: false,
      nodes: self.out.nodes.len(),
      members: self.out.members.len(),
      operands: self.out.operands.len(),
      links: self.links.len(),
    };
    let head = Group { len: 0 };
    self.out.nodes.give(match and {
      true => Node::And(head),
      false => Node::Or(head),
    })?;
    Ok(open)
  }

  /// A group that is decided, or has nothing in it, goes with all that it brought.
  fn close(&mut self, open: Open) -> Option<bool> {
    let (at, inside) = (open.nodes, self.out.nodes.len() - open.nodes - 1);
    if open.decided || inside == 0 {
      self.out.nodes.truncate(at);
      self.out.members.truncate(open.members);
      self.out.operands.truncate(open.operands);
      self.links.truncate(open.links);
      return Some(open.and != open.decided);
    }
    if self.out.nodes[at + 1].len() as usize + 1 == inside {
      // one of one is that one
      self.out.nodes.remove(at);
    } else {
      self.out.fill(at)
    }
    None
  }

  /// Writes a collection or a relation, and the condition inside it. None stands without one.
  fn scope(
    &mut self,
    head: Node,
    field: FieldPath,
    inside: impl FnOnce(&mut Self) -> Result<Option<bool>, Rejection>,
  ) -> Result<Option<bool>, Rejection> {
    let (at, open) = (self.out.nodes.len(), self.names.deeper()?);
    self.scopes = self.scopes.max(open);
    self.out.nodes.give(head)?;
    self.names.enter(field)?;
    let whole = mem::replace(&mut self.whole, false);
    let one = inside(self)?;
    self.whole = whole;
    self.settle(one)?;
    self.names.leave();
    self.out.fill(at);
    Ok(None)
  }

  /// Writes a relation, and the condition on its rows. `one`: at most one row may be behind it.
  fn related(
    &mut self,
    at: Steps,
    here: &Here,
    (by, negated, one): (Quant, bool, bool),
    inside: impl FnOnce(&mut Self, &Here) -> Result<Option<bool>, Rejection>,
  ) -> Result<Option<bool>, Rejection> {
    let (field, reach) = (here.path(at), here.reach(at)?);
    if one && !reach.is_one() {
      return Err(Rejection::NotOne(NotOneRejection::new(field)));
    }
    let link = match self.links.iter().position(|link| *link == reach) {
      Some(link) => link,
      None => {
        self.links.give(reach)?;
        self.links.len() - 1
      }
    };
    let link = u16::try_from(link).map_err(|_| self.limits.over(Limit::TreeNodes))?;
    let there = match by {
      Quant::Count => Here::count(field),
      _ => Here::row(reach.far()),
    };
    let head = Related {
      link,
      by,
      negated,
      len: 0,
    };
    self.scope(Node::Related(head), field, |walk| inside(walk, &there))
  }

  fn through(
    &mut self,
    at: usize,
    said: &ThroughSaid,
    here: &Here,
    neg: bool,
  ) -> Result<Option<bool>, Rejection> {
    let by = said.by();
    let usage = Use::Inside(InsideUse::new(by, neg && by != Quant::Is));
    self.names.ask(said.at(), here, usage)?;
    let inside = (said.len() > 0).then(|| at - 1);
    self.reached(said.at(), here, by, neg, inside)
  }

  /// `inside` is the place of the condition.
  fn reached(
    &mut self,
    at: Steps,
    here: &Here,
    by: Quant,
    neg: bool,
    inside: Option<usize>,
  ) -> Result<Option<bool>, Rejection> {
    let further = beyond(at);
    let can_be = by == Quant::Is || (by != Quant::Found && further.is_some());
    self.hold_null(can_be, here.path(at))?;
    if let Some((head, rest)) = further {
      // whether a row is there has two answers, and the first reference has the sign
      let (hop, neg) = match by {
        Quant::Found => ((Quant::Any, neg, true), false),
        _ => ((Quant::Is, false, true), neg),
      };
      return self.related(head, here, hop, |walk, there| {
        walk.reached(rest, there, by, neg, inside)
      });
    }
    // the sign of `is` goes inside: where no row is, neither it nor its `not` holds
    let (negated, within) = match by {
      Quant::Is => (false, neg),
      _ => (neg, false),
    };
    let condition = |walk: &mut Self, there: &Here| match inside {
      None if by == Quant::Found => Ok(Some(true)),
      Some(inside) if by != Quant::Found => walk.node(inside, there, within),
      // a condition that is missing, or one that nobody would read
      _ => Err(here.unknown(at)),
    };
    if at.iter().any(|hop| matches!(hop, Hop::Relation(_))) {
      let one = matches!(by, Quant::Is | Quant::Found);
      return self.related(at, here, (by, negated, one), condition);
    }
    let field = here.field(at)?;
    let is_list = !at.is_empty() && !matches!(field.meta.list(), ListKind::No);
    if !is_list || matches!(by, Quant::Is | Quant::Found) {
      return Err(here.unknown(at));
    }
    self.hold_null(field.nullable, field.path)?;
    let there = match by {
      Quant::Count => Here::count(field.path),
      _ => Here::element(field),
    };
    let head = Each {
      at,
      by,
      negated,
      len: 0,
    };
    self.scope(Node::Each(head), field.path, |walk| condition(walk, &there))
  }

  fn test(&mut self, said: &TestSaid, here: &Here, neg: bool) -> Result<Option<bool>, Rejection> {
    let neg = neg != said.negated();
    let at = match said.on() {
      Subject::Member(at) if !here.counts => Some(at),
      Subject::Count if here.counts => None,
      _ => return Err(here.unknown(Steps::NONE)),
    };
    if let Some(at) = at {
      let usage = Use::Test(TestUse::new(said.op(), neg, said.folded()));
      self.names.ask(at, here, usage)?
    }
    if said.op() == Op::In && (said.items(), said.count()) == (0, 0) {
      // no row decides this, and none that is missing either
      return Ok(Some(neg));
    }
    match at {
      Some(at) => self.member(at, here, said, neg),
      None => {
        let ops = <Ordered as OpsOn<kind::Number>>::SET;
        let about = (KindName::Number, ops, None);
        self.value(Subject::Count, here.whole, about, said, neg)
      }
    }
  }

  fn member(
    &mut self,
    at: Steps,
    here: &Here,
    said: &TestSaid,
    neg: bool,
  ) -> Result<Option<bool>, Rejection> {
    if let Some((head, rest)) = beyond(at) {
      self.hold_null(said.op() != Op::Null, here.path(at))?;
      // whether a null is there has two answers: a visible row has a value there, or none has
      let (hop, neg) = match said.op() {
        Op::Null => ((Quant::Any, !neg, true), true),
        _ => ((Quant::Is, false, true), neg),
      };
      return self.related(head, here, hop, |walk, there| {
        walk.member(rest, there, said, neg)
      });
    }
    let (on, field) = (Subject::Member(at), here.field(at)?);
    if said.op() == Op::Null {
      return self.null(on, neg);
    }
    if !at.is_empty() && !matches!(field.meta.list(), ListKind::No) {
      return Err(Rejection::NotOne(NotOneRejection::new(field.path)));
    }
    self.hold_null(field.nullable, field.path)?;
    match (field.meta.kind(), field.meta.inside()) {
      (Some(kind), None) => {
        let declared = match field.meta.holds().form() {
          HoldsForm::Flags(flags) => Some(flags.mask()),
          _ => None,
        };
        let about = (kind, field.meta.ops(), declared);
        self.value(on, field.path, about, said, neg)
      }
      (_, Some(of)) if said.op() == Op::In && field.meta.ops().eq() && !said.folded() => {
        self.whole(at, here, (of, field.nullable), said, neg)
      }
      _ => Err(here.unknown(at)),
    }
  }

  /// A test on one value: of a member, of an element, or how many there are.
  fn value(
    &mut self,
    on: Subject,
    field: FieldPath,
    (kind, ops, declared): (KindName, OpSet, Option<u64>),
    said: &TestSaid,
    neg: bool,
  ) -> Result<Option<bool>, Rejection> {
    let (op, (low, high)) = (said.op(), said.edges());
    let edges = [low, high].map(|edge| !matches!(edge, Bound::Unbounded));
    let (has, takes) = match op {
      Op::In => (ops.eq(), said.items()),
      // `starts_with` is one too
      Op::Range => (ops.ord() || ops.text(), edges.map(u32::from).iter().sum()),
      Op::Infix | Op::Suffix => (ops.text(), 1),
      Op::HasAll | Op::HasAny => (ops.bits(), 1),
      Op::Matches => {
        let what = "a regular expression";
        return Err(Rejection::NotYet(NotYetRejection::new(what)));
      }
      Op::Null => (false, 0),
    };
    if !has || takes != said.count() || (said.folded() && kind != KindName::Text) {
      return Err(Rejection::Unknown(UnknownRejection::new(field)));
    }
    let (from, ask) = (self.out.operands.len(), asked(said));
    for i in said.first()..said.first() + takes {
      let v = self.operand(i as usize, kind, field, ask)?;
      self.out.operands.give(v)?
    }
    // whether every value passes it, or none does
    let passes = match (op, &self.out.operands[from..]) {
      (Op::In, operands) => {
        if let Some(bits) = declared
          && operands
            .iter()
            .any(|v| matches!(v, Operand::Number(mask) if !is_within(&mask.as_number(), bits)))
        {
          let why = UndeclaredBitsRejection::new(field);
          return Err(Rejection::UndeclaredBits(why));
        }
        None
      }
      (Op::Range, [low, high]) if low > high => {
        return Err(Rejection::ReversedRange(ReversedRangeRejection::new(field)));
      }
      (Op::Range, []) => Some(true),
      (Op::Infix | Op::Suffix, [Operand::Text(needle)]) => needle.is_empty().then_some(true),
      (Op::HasAll | Op::HasAny, [Operand::Number(mask)]) => {
        let mask = mask.as_number();
        if declared.is_some_and(|bits| !is_within(&mask, bits)) {
          let why = UndeclaredBitsRejection::new(field);
          return Err(Rejection::UndeclaredBits(why));
        }
        is_within(&mask, 0).then_some(op == Op::HasAll)
      }
      _ => None,
    };
    if let Some(passes) = passes {
      // and a null does neither
      self.out.operands.truncate(from);
      return if passes == neg {
        Ok(Some(false))
      } else {
        self.null(on, true)
      };
    }
    let (from, end) = (from as u32, self.out.operands.len() as u32);
    self.put(Test {
      subject: on,
      op,
      negated: neg,
      folded: said.folded(),
      ends: (low.map(|()| from), high.map(|()| end - 1)),
      operands: from..end,
    })
  }

  /// The operand at that place, if it is a value of that kind. It is moved, and nothing is copied.
  fn operand(
    &mut self,
    i: usize,
    kind: KindName,
    field: FieldPath,
    ask: Option<Ask>,
  ) -> Result<Operand<A>, Rejection> {
    match mem::replace(&mut self.given[i], Given::Null) {
      Given::Value(v) if v.get().kind() == kind => Ok(v),
      Given::Value(v) => {
        let why = BadValue::Kind(BadKind::new(kind, v.get().kind()));
        Err(Rejection::operand(field, ask, why))
      }
      Given::Unstorable(crate::Unstorable::UndeclaredBits(_)) => Err(Rejection::UndeclaredBits(
        UndeclaredBitsRejection::new(field),
      )),
      Given::Unstorable(why) => Err(Rejection::Unstorable(UnstorableRejection::new(field, why))),
      Given::Null | Given::Inside => Err(Rejection::Null(NullRejection::new(field, ask))),
    }
  }

  /// Whether something is one of these operands, the last that were written, or is none of them.
  fn is_in(
    &mut self,
    on: Subject,
    operands: Range<u32>,
    negated: bool,
  ) -> Result<Option<bool>, Rejection> {
    self.put(Test {
      subject: on,
      op: Op::In,
      negated,
      folded: false,
      ends: (Bound::Unbounded, Bound::Unbounded),
      operands,
    })
  }

  /// Whether something is null, or, if it is negated, is there.
  fn null(&mut self, on: Subject, negated: bool) -> Result<Option<bool>, Rejection> {
    self.put(Test {
      subject: on,
      op: Op::Null,
      negated,
      folded: false,
      ends: (Bound::Unbounded, Bound::Unbounded),
      operands: 0..0,
    })
  }

  fn put(&mut self, test: Test) -> Result<Option<bool>, Rejection> {
    self.out.nodes.give(Node::Test(test))?;
    Ok(None)
  }
}

/// How whoever asked wrote it, where an operand of it is refused.
fn asked(said: &TestSaid) -> Option<Ask> {
  let ask = match (said.negated(), said.items()) {
    (false, 1) => Ask::Eq,
    (true, 1) => Ask::Ne,
    (false, _) => Ask::In,
    (true, _) => Ask::NotIn,
  };
  matches!(said.op(), Op::In).then_some(ask)
}

/// Whether a mask has no other bits than these.
fn is_within(mask: &crate::Number<'_>, bits: u64) -> bool {
  let bits = |i| if i == 0 { bits } else { 0 };
  !mask.negative() && (0..mask.limbs()).all(|i| mask.limb(i) & !bits(i) == 0)
}
