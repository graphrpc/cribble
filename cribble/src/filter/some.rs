//! Some condition on a type: any that its metadata allow, whoever may ask it.
use super::*;
use crate::{
  HoldsForm, KindName, ListKind, MemberMeta,
  fixture::entities::{Dice, TEXTS, Wide},
  path::Hop,
};
use std::vec;

/// What stands at the end of a way.
#[derive(Clone, Copy)]
pub(crate) enum Stands {
  /// A value, or a whole composite, which may be an element.
  One(&'static MemberMeta),
  /// A collection.
  Many(&'static MemberMeta),
  /// A relation, and the type to which it leads.
  Rows(&'static Meta),
}

pub(crate) struct Some_<'d> {
  dice: &'d mut Dice,
  out: Made,
}

/// Some filter on the rows of that type, with at most so many groups and scopes inside each other.
pub(crate) fn some(of: &'static Meta, dice: &mut Dice, deep: u32) -> RawFilter {
  let mut me = Some_ {
    dice,
    out: Made {
      nodes: vec![],
      operands: vec![],
      bytes: 0,
    },
  };
  me.node(Some(of), None, deep);
  RawFilter(Ok(me.out))
}

impl Some_<'_> {
  fn roll(&mut self, n: usize) -> usize {
    self.dice.roll(n as u64) as usize
  }

  /// Everything since that place becomes the inside of one more node.
  fn close(&mut self, from: usize, head: impl FnOnce(u32) -> Said) {
    let len = (self.out.nodes.len() - from) as u32;
    self.out.nodes.push(head(len))
  }

  fn node(&mut self, of: Option<&'static Meta>, item: Option<&'static MemberMeta>, deep: u32) {
    let from = self.out.nodes.len();
    match self.roll(10) {
      0 | 1 if deep > 0 => {
        for _ in 0..self.roll(4) {
          self.node(of, item, deep - 1)
        }
        let any = self.roll(2) == 0;
        self.close(from, |len| {
          if any {
            Said::Any(AnySaid { len })
          } else {
            Said::All(AllSaid { len })
          }
        })
      }
      2 => {
        self.node(of, item, deep);
        self.close(from, |len| Said::Not(NotSaid { len }))
      }
      _ => self.leaf(of, item, deep),
    }
  }

  fn leaf(&mut self, of: Option<&'static Meta>, item: Option<&'static MemberMeta>, deep: u32) {
    for _ in 0..40 {
      let (at, stands) = match (of, item) {
        (None, Some(m)) => (Steps::NONE, Stands::One(m)),
        (Some(_), Some(m)) if self.roll(3) == 0 => (Steps::NONE, Stands::One(m)),
        (Some(of), _) => self.way(of),
        (None, None) => unreachable!(),
      };
      let done = match stands {
        Stands::One(m) => self.test(at, m, item.is_some() && at.is_empty()),
        Stands::Many(m) if self.roll(8) == 0 && m.is_nullable() => {
          self.null(at);
          true
        }
        Stands::Many(m) if deep > 0 => {
          let by = [Quant::Any, Quant::All, Quant::Count][self.roll(3)];
          self.through(at, by, m.inside(), Some(m), deep - 1);
          true
        }
        Stands::Rows(far) if deep > 0 => {
          let to_one = self.is_one(of.unwrap(), at);
          let by = match (to_one, self.roll(3)) {
            (true, 0) => Quant::Found,
            (true, _) => Quant::Is,
            (_, 0) => Quant::Any,
            (_, 1) => Quant::All,
            _ => Quant::Count,
          };
          self.through(at, by, Some(far), None, deep - 1);
          true
        }
        _ => false,
      };
      if done {
        return;
      }
    }
    // nothing of this type can be asked so deep
    let len = 0;
    self.out.nodes.push(Said::All(AllSaid { len }))
  }

  /// A way of a few steps: through composites and over references.
  fn way(&mut self, mut of: &'static Meta) -> (Steps, Stands) {
    let mut at = Steps::NONE;
    loop {
      let n = self.roll(of.members().len() + of.relations().len());
      let last = at.len() >= 3 || self.roll(3) == 0;
      if let Some(m) = of.members().get(n) {
        at = at.then(Steps::one(Hop::Member(n as u16)));
        if !matches!(m.list(), ListKind::No) {
          return (at, Stands::Many(m));
        }
        match m.inside() {
          Some(inside) if !last && !inside.members().is_empty() => of = inside,
          _ => return (at, Stands::One(m)),
        }
      } else {
        let n = n - of.members().len();
        let far = of.relations()[n].far();
        let one = self.is_one(of, Steps::one(Hop::Relation(n as u16)));
        at = at.then(Steps::one(Hop::Relation(n as u16)));
        if last || !one {
          return (at, Stands::Rows(far));
        }
        of = far
      }
    }
  }

  /// Whether the relation at the end of that way leads to at most one row.
  fn is_one(&self, mut of: &'static Meta, at: Steps) -> bool {
    let mut one = false;
    for hop in at.iter() {
      match hop {
        Hop::Member(n) => of = of.members()[usize::from(n)].inside().unwrap(),
        Hop::Relation(n) => {
          let raw = &of.relations()[usize::from(n)];
          // a reference that an element holds leads from the row to many
          let listed = !raw.is_back() && raw.way().iter().count() > 0;
          one = raw.is_one() && !(listed && self.passes_list(of, raw.way()));
          of = raw.far()
        }
      }
    }
    one
  }

  fn passes_list(&self, mut of: &'static Meta, way: Steps) -> bool {
    way.iter().any(|hop| {
      let Hop::Member(n) = hop else { unreachable!() };
      let m = &of.members()[usize::from(n)];
      of = m.inside().unwrap_or(of);
      !matches!(m.list(), ListKind::No)
    })
  }

  fn through(
    &mut self,
    at: Steps,
    by: Quant,
    of: Option<&'static Meta>,
    item: Option<&'static MemberMeta>,
    deep: u32,
  ) {
    let from = self.out.nodes.len();
    match by {
      Quant::Found => {}
      Quant::Count => {
        let negated = self.roll(2) == 0;
        let op = [Op::In, Op::Range][self.roll(2)];
        self.value(Subject::Count, op, negated, false, KindName::Number, None);
        if self.roll(4) == 0 {
          self.close(from, |len| Said::Not(NotSaid { len }))
        }
      }
      _ => self.node(of, item, deep),
    }
    self.close(from, |len| Said::Through(ThroughSaid { at, by, len }))
  }

  fn null(&mut self, at: Steps) {
    let negated = self.roll(2) == 0;
    self.out.nodes.push(Said::Test(TestSaid {
      negated,
      first: self.out.operands.len() as u32,
      ..TestSaid::new(Subject::Member(at), Op::Null)
    }))
  }

  /// `false`: nothing can be asked of it.
  fn test(&mut self, at: Steps, m: &'static MemberMeta, item: bool) -> bool {
    if self.roll(5) == 0 && (item || m.is_nullable() || at.iter().any(is_relation)) {
      self.null(at);
      return true;
    }
    let (on, ops, negated) = (Subject::Member(at), m.ops(), self.roll(2) == 0);
    if let Some(of) = m.inside() {
      if !ops.eq() {
        return false;
      }
      let (first, items) = (self.out.operands.len() as u32, self.roll(3) as u32);
      for _ in 0..items {
        self.whole(of)
      }
      let count = self.out.operands.len() as u32 - first;
      self.out.nodes.push(Said::Test(TestSaid {
        negated,
        first,
        count,
        items,
        ..TestSaid::new(on, Op::In)
      }));
      return true;
    }
    let mut can = vec![];
    if ops.eq() {
      can.push(Op::In)
    }
    if ops.ord() || ops.text() {
      can.push(Op::Range)
    }
    if ops.text() {
      can.extend([Op::Infix, Op::Suffix])
    }
    if ops.bits() {
      can.extend([Op::HasAll, Op::HasAny])
    }
    if can.is_empty() {
      return false;
    }
    let op = can[self.roll(can.len())];
    let kind = m.kind().unwrap();
    let folded = kind == KindName::Text && ops.text() && self.roll(2) == 0;
    self.value(on, op, negated, folded, kind, Some(m));
    true
  }

  fn value(
    &mut self,
    on: Subject,
    op: Op,
    negated: bool,
    folded: bool,
    kind: KindName,
    m: Option<&'static MemberMeta>,
  ) {
    let first = self.out.operands.len();
    let mut edges = (Bound::Unbounded, Bound::Unbounded);
    let end = |n| [Bound::Unbounded, Bound::Included(()), Bound::Excluded(())][n];
    match op {
      Op::In => (0..self.roll(4)).for_each(|_| self.operand(kind, folded, m)),
      Op::Range => {
        edges = (end(self.roll(3)), end(self.roll(3)));
        for one in [edges.0, edges.1] {
          if !matches!(one, Bound::Unbounded) {
            self.operand(kind, folded, m)
          }
        }
        // one that ends before it starts is refused
        if let [Given::Value(a), Given::Value(b)] = &self.out.operands[first..]
          && a > b
        {
          self.out.operands.swap(first, first + 1)
        }
      }
      _ => self.operand(kind, folded, m),
    }
    let count = (self.out.operands.len() - first) as u32;
    self.out.nodes.push(Said::Test(TestSaid {
      on,
      op,
      negated,
      folded,
      edges,
      first: first as u32,
      count,
      items: if op == Op::In { count } else { 0 },
    }))
  }

  fn operand(&mut self, kind: KindName, folded: bool, m: Option<&'static MemberMeta>) {
    use crate::{Number, Scalar, ValueRef, fixture::entities::Held};
    let wide;
    let v = match kind {
      KindName::Number if m.and_then(|m| m.holds().bits()) == Some(129) => {
        wide = Wide::some(self.dice);
        ValueRef::Number(Wide::lower(&wide))
      }
      KindName::Number => {
        let most = match m.map(|m| m.holds().form()) {
          Some(HoldsForm::Flags(_)) => 8,
          _ => 5,
        };
        ValueRef::Number(Number::int(self.roll(most) as i128))
      }
      KindName::Float => ValueRef::Float(self.roll(5) as f64 / 2.0),
      KindName::Bool => ValueRef::Bool(self.roll(2) == 0),
      KindName::Text => match m.and_then(|m| m.values()) {
        Some(of) => ValueRef::Text(of.values()[self.roll(of.values().len())].name()),
        None => ValueRef::Text(TEXTS[self.roll(TEXTS.len())]),
      },
      kind => panic!("no {kind} here"),
    };
    self.out.keep(v, folded).unwrap()
  }

  fn whole(&mut self, of: &'static Meta) {
    assert!(leaves(of, Steps::NONE, &mut |at, m| {
      if m.is_nullable() && (at.len() > 2 || self.roll(3) == 0) {
        self.out.operands.push(Given::Null);
        return false;
      }
      if m.inside().is_some() {
        self.out.operands.push(Given::Inside);
        return true;
      }
      self.operand(m.kind().unwrap(), false, Some(m));
      false
    }))
  }
}

fn is_relation(hop: Hop) -> bool {
  matches!(hop, Hop::Relation(_))
}

/// A condition on what stands at the end of a way, or one without a condition, whether or not an
/// operator would make it.
pub(crate) fn through(at: Steps, by: Quant, inside: Option<RawFilter>) -> RawFilter {
  match inside {
    Some(inside) => inside.through(at, by),
    None => RawFilter::by(Global, |out| out.through(0, at, by)),
  }
}

/// The same, whose lists say that they have so many items.
pub(crate) fn of_items(filter: RawFilter, items: u32) -> Made {
  let mut made = filter.0.unwrap();
  for node in &mut made.nodes {
    if let Said::Test(test) = node {
      test.items = items
    }
  }
  made
}

/// A filter that lost its nodes, as no function of cribble's makes one.
pub(crate) fn lost() -> Made {
  Made {
    nodes: Vec::new_in(Global),
    operands: Vec::new_in(Global),
    bytes: 0,
  }
}
