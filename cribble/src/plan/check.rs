//! How a request becomes a plan.
use super::*;
use crate::{
  Cost, Entity, Gate, Limit, Limits,
  meta::leaves,
  reach::{collection, member},
  rejection::*,
  request::Asked,
};

#[cfg(test)]
mod tests;

impl<A: Allocator + Clone> Plan<A> {
  /// The memory in which it lies.
  pub(crate) fn alloc(&self) -> A {
    self.links.allocator().clone()
  }

  /// What a request asks, if the gate lets it pass. A guarded entity has no guard in it yet, and is
  /// an error to whoever reads it.
  pub(crate) fn check<E: Entity>(
    asked: Asked<E, A>,
    gate: &Gate<'_>,
  ) -> Result<(Self, Cost), Rejection> {
    let (of, limits, policy) = (Meta::of::<E>(), gate.limits(), gate.policy());
    if let Some(what) = asked.unanswered() {
      return Err(Rejection::NotYet(NotYetRejection::new(what)));
    }
    // the condition may lie in another memory of the same type: the query stays in the request's
    let alloc = asked.alloc();
    let (filter, keys, order, take, token) = asked.into_parts();
    // how much was said comes before any name, and before any memory. `Tree::write` begins with that
    // of the condition, so the names of the keys wait: one in a collection opens a scope
    if let Some(keys) = &keys {
      hold_keys(keys, limits)?
    }
    let (sort_keys, joins) = paged::hold_order(&order, limits)?;
    let rows = rows(of, &keys, &take, gate)?;
    let mut links = Vec::new_in(alloc.clone());
    let (filter, mut said) = Tree::write(of, filter, &mut links, policy, limits)?;
    if let Some(keys) = &keys {
      let scopes = write::ask_keys(of, keys, policy, gate.profile(), limits)? as u32;
      said = said.with_scopes(scopes.max(said.scopes()))
    }
    let cost = filter.weigh(said, of, &links, gate.profile(), limits)?;
    let order = Order::check(of, &order, gate, &mut links)?;
    // the policy has seen every key before anything is said of the token
    let seek = token.map(|token| order.seek_from(&token, take.is_last(), of, &links, gate));
    let seek = seek.transpose()?;
    let cost = cost
      .with_key_bytes(keys.as_ref().map_or(0, |keys| keys.bytes() as u32))
      .with_sort_keys(sort_keys)
      .with_joins(joins)
      .with_unindexed(cost.unindexed() + order.unindexed())
      .with_rows(rows);
    let mut plan = Self {
      meta: of,
      links,
      factor: limits.factor(),
      sealing: Sealing::of(gate),
      guards: Guards {
        entries: Vec::new_in(alloc.clone()),
      },
      scope: Tree::always_in(alloc.clone())?,
      filter,
      keys,
      order,
      seek,
      take: take.with_size(rows),
      with: Vec::new_in(alloc),
    };
    if !of.is_guarded() {
      // nobody gives it a guard later, so nothing that it reads may need one
      plan.fill(MadeFrom::Unsaid)?
    }
    Ok((plan, cost))
  }
}

impl<A: Allocator + Clone> Tree<A> {
  /// It says nothing, and is no condition yet.
  pub(super) fn empty_in(alloc: A) -> Self {
    Self {
      nodes: Vec::new_in(alloc.clone()),
      members: Vec::new_in(alloc.clone()),
      operands: Vec::new_in(alloc),
    }
  }

  /// A condition that holds for every row.
  pub(super) fn always_in(alloc: A) -> Result<Self, OutOfMemory> {
    let mut tree = Self::empty_in(alloc);
    tree.nodes.give(Node::Always)?;
    Ok(tree)
  }

  /// Says of the node at that place that all after it are inside.
  pub(super) fn fill(&mut self, at: usize) {
    let all = (self.nodes.len() - at - 1) as u32;
    if let Node::And(Group { len })
    | Node::Or(Group { len })
    | Node::Each(Each { len, .. })
    | Node::Related(Related { len, .. }) = &mut self.nodes[at]
    {
      *len = all
    }
  }
}

/// How many keys there are, and how long each part of one is. Their sum too.
fn hold_keys<A: Allocator>(keys: &KeyList<A>, limits: &Limits) -> Result<(), Rejection> {
  limits.hold(Limit::Items, keys.len())?;
  limits.hold(Limit::KeyBytes, keys.bytes())?;
  let mut parts = keys.values().iter();
  parts.try_for_each(|part| limits.hold_operand(part.get()))
}

/// How many rows the answer has at most: as many as were asked for, or as the service says; and one
/// for each key that is named, where a key names no more.
fn rows<A: Allocator>(
  of: &'static Meta,
  keys: &Option<KeyList<A>>,
  take: &Take<'_>,
  gate: &Gate<'_>,
) -> Result<u32, Rejection> {
  let limits = gate.limits();
  let named = keys.as_ref().filter(|keys| names_one(of, keys));
  let named = named.map(|keys| keys.len() as u32);
  let size = match (take.size(), named) {
    (Some(n), _) => n,
    (None, Some(named)) => return Ok(named),
    (None, None) => {
      let most = limits.get(Limit::PageSize);
      gate.settings().page_size().min(most)
    }
  };
  limits.hold_page(size)?;
  Ok(named.map_or(size, |named| named.min(size)))
}

/// Whether no two rows have one of these keys: the entity's own, or a `unique` of it, is among the
/// members that are compared, and they are the row's own.
fn names_one<A: Allocator>(of: &'static Meta, keys: &KeyList<A>) -> bool {
  let has = |set: &[Steps]| {
    set.iter().all(|at| {
      let mut all = true;
      let mut part = |at: Steps, m: &'static MemberMeta| {
        all &= m.inside().is_some() || keys.members().contains(&at);
        true
      };
      member(of, *at).is_some_and(|m| {
        part(*at, m);
        m.inside().is_none_or(|of| leaves(of, *at, &mut part))
      }) && all
    })
  };
  let first = keys.members().first();
  first.is_some_and(|at| collection(of, *at).is_none())
    && (has(of.key()) || of.unique().iter().any(|set| has(set)))
}
