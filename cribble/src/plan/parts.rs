//! The rows under a parent, and the conditions on relations: each by itself as a query, or with
//! another in its place.
use super::*;
use crate::{
  Cost, Limit, Limits, NullOrder, Row, filter::Made, memory::copied, reach::member,
  rejection::NotYetRejection,
};
use write::Spot;

#[cfg(test)]
mod tests;

impl<A: Allocator + Clone> Plan<A> {
  /// Asks only for the rows to which a relation leads from that one. No policy is asked, and whether
  /// that row may be seen is not either.
  ///
  /// After an error the plan is not to be read, as after [`narrow`](Self::narrow).
  pub(crate) fn under(
    &mut self,
    from: &'static Meta,
    relation: Steps,
    parent: &dyn Row,
    by: MadeFrom<&dyn Any>,
  ) -> Result<(), Rejection> {
    let reach = Reach::new(from, relation)?;
    reach.leads_to(self.meta)?;
    let keys = KeyList::behind(&reach, core::iter::once(parent), self.alloc())?;
    let list = reach.sides().1.list();
    let more = Tree::keyed(self.meta, keys, list, &self.limits())?;
    self.beside(more, Cost::default(), by)
  }

  /// The conditions on relations that the filter asks of the row itself, by the places of their nodes.
  pub(crate) fn relations(&self) -> impl Iterator<Item = (usize, &Related)> {
    let (nodes, mut next) = (&self.filter.nodes, 0);
    core::iter::from_fn(move || {
      loop {
        let (at, node) = (next, nodes.get(next)?);
        next += 1;
        match node {
          Node::Related(related) => {
            next += related.len as usize;
            return Some((at, related));
          }
          // what is in it is asked of an element
          Node::Each(each) => next += each.len as usize,
          _ => {}
        }
      }
    })
  }

  fn related(&self, at: usize) -> Result<&Related, Rejection> {
    match self.filter.nodes.get(at) {
      Some(Node::Related(related)) => Ok(related),
      _ => Err(Rejection::OtherQuery),
    }
  }

  /// What the condition at that place asks of the rows of its relation, as a query of its own, and
  /// what that costs. It has nothing of this one but what stands inside and the guards.
  pub(crate) fn nested(
    &self,
    at: usize,
    by: MadeFrom<&dyn Any>,
  ) -> Result<(Self, Cost), Rejection> {
    let related = self.related(at)?;
    if related.by == Quant::Count {
      let what = "a query for the rows that a relation counts";
      return Err(Rejection::NotYet(NotYetRejection::new(what)));
    }
    let (alloc, of) = (self.alloc(), self.links[usize::from(related.link)].far());
    let mut links = copied(&self.links, |link| Ok(*link), &alloc)?;
    let filter = self.filter.part(at + 1..at + 1 + related.len as usize)?;
    let cost = filter.weigh(filter.said()?, of, &links, None, &self.limits())?;
    let (order, rows) = (
      Order::resolve(of, [], NullOrder::default(), &mut links)?,
      Limit::PageSize.cap(),
    );
    let mut plan = Self {
      meta: of,
      links,
      factor: self.factor,
      sealing: self.sealing,
      guards: self.guards.copy_in(&alloc)?,
      scope: Tree::always_in(alloc.clone())?,
      filter,
      keys: None,
      order,
      seek: None,
      take: Take::first(rows).into(),
      with: Vec::new_in(alloc),
    };
    plan.fill(by)?;
    Ok((plan, cost.with_rows(rows)))
  }

  /// The same query, but that the condition at that place is this one: with the sign of the old one,
  /// and written as the server's own. The filter and the guards change, and nothing else.
  pub(crate) fn replace(
    &self,
    at: usize,
    with: Made<A>,
    by: MadeFrom<&dyn Any>,
  ) -> Result<Self, Rejection> {
    let (related, alloc, caps) = (self.related(at)?, self.alloc(), self.limits());
    let spot = Spot {
      negated: related.negated,
      groups: self.filter.around(at).count(),
    };
    let mut plan = self.copy_with(Tree::empty_in(alloc.clone()), &alloc)?;
    let (new, _) = Tree::write_at(spot, self.meta, with, &mut plan.links, None, &caps)?;
    let end = at + 1 + related.len as usize;
    plan.filter = self.filter.with_part(at..end, new, &caps)?;
    let said = Cost::default();
    plan
      .filter
      .weigh(said, self.meta, &plan.links, None, &caps)?;
    plan.fill(by)?;
    Ok(plan)
  }
}

impl<A: Allocator + Clone> Tree<A> {
  /// The rows with one of these keys, of whose type that is. `list`: the collection that has the
  /// members, of which one element meets all of a key.
  fn keyed(
    of: &'static Meta,
    keys: KeyList<A>,
    list: Option<Steps>,
    limits: &Limits,
  ) -> Result<Self, Rejection> {
    let (len, mut tree) = (keys.len() as u32, Self::empty_in(keys.alloc()));
    if len == 0 {
      // none of them, and never every row
      tree.nodes.give(Node::Never)?;
      return Ok(tree);
    }
    let (mut members, operands) = keys.into_parts();
    limits.hold(Limit::Operands, operands.len())?;
    let can_be_null = |at: &Steps| {
      let mut way = (1..=at.len()).map(|n| member(of, at.first(n)));
      way.any(|m| m.is_none_or(MemberMeta::is_nullable))
    };
    // a set of keys has no member that can be null
    let apart = len == 1 || members.iter().any(can_be_null);
    if let Some(at) = list {
      tree.nodes.give(Node::Each(Each {
        at,
        by: Quant::Any,
        negated: false,
        len: 0,
      }))?;
      for member in &mut members {
        *member = member.skip(at.len())
      }
    }
    let (parts, all) = (members.len() as u32, operands.len() as u32);
    let test = |at: Steps, operands| {
      Node::Test(Test {
        subject: Subject::Member(at),
        op: Op::In,
        negated: false,
        folded: false,
        ends: (Bound::Unbounded, Bound::Unbounded),
        operands,
      })
    };
    if let [one] = members[..] {
      tree.nodes.give(test(one, 0..all))?
    } else if apart {
      limits.hold(Limit::TreeNodes, (all + len) as usize + 1)?;
      if len > 1 {
        tree.nodes.give(Node::Or(Group { len: all + len }))?
      }
      for key in 0..len {
        tree.nodes.give(Node::And(Group { len: parts }))?;
        for (at, i) in members.iter().zip(key * parts..) {
          tree.nodes.give(test(*at, i..i + 1))?
        }
      }
    } else {
      tree.nodes.give(Node::Keys(Keys {
        members: 0..parts,
        negated: false,
        operands: 0..all,
      }))?;
      tree.members = members
    }
    tree.operands = operands;
    if list.is_some() {
      tree.fill(0)
    }
    Ok(tree)
  }

  /// A copy of these nodes, with what they compare and nothing else. A group that goes on behind them
  /// still says so.
  fn part(&self, nodes: Range<usize>) -> Result<Self, OutOfMemory> {
    let alloc = self.nodes.allocator().clone();
    let mut out = Self::empty_in(alloc.clone());
    out.nodes.room(nodes.len())?;
    for node in &self.nodes[nodes] {
      let mut node = node.clone();
      let from = out.operands.len() as u32;
      let operands = match &mut node {
        Node::Test(test) => {
          let behind = |end: u32| end - test.operands.start + from;
          test.ends = (test.ends.0.map(behind), test.ends.1.map(behind));
          Some(&mut test.operands)
        }
        Node::Keys(keys) => {
          let start = out.members.len() as u32;
          for at in self.members(keys) {
            out.members.give(*at)?
          }
          keys.members = start..out.members.len() as u32;
          Some(&mut keys.operands)
        }
        _ => None,
      };
      if let Some(operands) = operands {
        for v in self.some(operands) {
          out.operands.give(v.copy_in(&alloc)?)?
        }
        *operands = from..out.operands.len() as u32
      }
      out.nodes.give(node)?
    }
    Ok(out)
  }

  /// The same with other nodes in that place, which no collection and no relation has inside. What a
  /// constant among them decides folds away, as it does where a filter is written.
  fn with_part(
    &self,
    mut place: Range<usize>,
    mut new: Self,
    limits: &Limits,
  ) -> Result<Self, Rejection> {
    let constant = match new.nodes[..] {
      [Node::Always] => Some(true),
      [Node::Never] => Some(false),
      _ => None,
    };
    while let Some(holds) = constant
      && let Some(group) = self.around(place.start).last()
    {
      let all = self.whole(group);
      if holds != matches!(self.nodes[group], Node::And(_)) {
        // it decides the group, and is what that says
        place = all;
        continue;
      }
      // it changes nothing there. A group of one is that one
      let mut others = self.inside(group).filter(|at| *at != place.start);
      new = match (others.next(), others.next()) {
        (Some(one), None) => {
          place = all;
          self.part(self.whole(one))?
        }
        _ => Self::empty_in(self.nodes.allocator().clone()),
      };
      break;
    }
    let (put, gone) = (new.nodes.len(), place.len());
    limits.hold(Limit::TreeNodes, self.nodes.len() - gone + put)?;
    let mut out = self.part(0..place.start)?;
    out.join(new)?;
    out.join(self.part(place.end..self.nodes.len())?)?;
    for group in self.around(place.start) {
      if let Node::And(Group { len }) | Node::Or(Group { len }) = &mut out.nodes[group] {
        *len = *len - gone as u32 + put as u32
      }
    }
    limits.hold(Limit::Operands, out.operands.len())?;
    limits.hold(Limit::Bytes, out.bytes())?;
    Ok(out)
  }

  /// What it says, as a cost: nobody counted it, since it was a part of another.
  fn said(&self) -> Result<Cost, OutOfMemory> {
    let mut open = Vec::new_in(self.nodes.allocator().clone());
    let (mut depth, mut scopes) = (0, 0);
    for (at, node) in self.nodes.iter().enumerate() {
      while open.last().is_some_and(|(end, _)| *end <= at) {
        open.pop();
      }
      if !node.is_empty() {
        let is_group = matches!(node, Node::And(_) | Node::Or(_));
        open.give((self.whole(at).end, is_group))?;
        let groups = open.iter().filter(|(_, is_group)| *is_group).count();
        depth = depth.max(groups);
        scopes = scopes.max(open.len() - groups)
      }
    }
    Ok(
      Cost::default()
        .with_nodes(self.nodes.len() as u32)
        .with_operands(self.operands.len() as u32)
        .with_bytes(self.bytes() as u32)
        .with_depth(depth as u32)
        .with_scopes(scopes as u32),
    )
  }
}

impl<A: Allocator> Tree<A> {
  /// The place of a node, and those of all that is inside it.
  fn whole(&self, at: usize) -> Range<usize> {
    at..at + 1 + self.nodes[at].len() as usize
  }

  /// The nodes around that one, the outermost first.
  fn around(&self, at: usize) -> impl Iterator<Item = usize> {
    (0..at).filter(move |one| self.whole(*one).end > at)
  }

  /// The nodes right inside that one.
  fn inside(&self, at: usize) -> impl Iterator<Item = usize> {
    let all = self.whole(at);
    let first = Some(at + 1).filter(|one| *one < all.end);
    core::iter::successors(first, move |one| {
      Some(self.whole(*one).end).filter(|next| *next < all.end)
    })
  }
}
