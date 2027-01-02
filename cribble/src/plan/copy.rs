//! A plan in another memory.
use super::*;
use crate::memory::copied;

impl<A: Allocator + Clone> Plan<A> {
  /// The same in another memory.
  pub(crate) fn copy_in<B: Allocator + Clone>(&self, alloc: &B) -> Result<Plan<B>, OutOfMemory> {
    self.copy_with(self.filter.copy_in(alloc)?, alloc)
  }

  /// The same in another memory, but with that filter.
  pub(super) fn copy_with<B: Allocator + Clone>(
    &self,
    filter: Tree<B>,
    alloc: &B,
  ) -> Result<Plan<B>, OutOfMemory> {
    // each field by its name: one that comes later is not left out in silence
    let Self {
      meta,
      links,
      factor,
      sealing,
      guards,
      scope,
      filter: _,
      keys,
      order,
      seek,
      take,
      with,
    } = self;
    Ok(Plan {
      meta,
      links: copied(links, |link| Ok(*link), alloc)?,
      factor: *factor,
      sealing: *sealing,
      guards: guards.copy_in(alloc)?,
      scope: scope.copy_in(alloc)?,
      filter,
      keys: keys.as_ref().map(|keys| keys.copy_in(alloc)).transpose()?,
      order: Order {
        keys: copied(&order.keys, |key| Ok(*key), alloc)?,
      },
      seek: seek.as_ref().map(|seek| seek.copy_in(alloc)).transpose()?,
      take: *take,
      with: copied(with, |member| Ok(*member), alloc)?,
    })
  }
}

impl<A: Allocator> Tree<A> {
  fn copy_in<B: Allocator + Clone>(&self, alloc: &B) -> Result<Tree<B>, OutOfMemory> {
    Ok(Tree {
      nodes: copied(&self.nodes, |node| Ok(node.clone()), alloc)?,
      members: copied(&self.members, |at| Ok(*at), alloc)?,
      operands: copied(&self.operands, |v| v.copy_in(alloc), alloc)?,
    })
  }
}

impl<A: Allocator> Guards<A> {
  pub(super) fn copy_in<B: Allocator + Clone>(&self, alloc: &B) -> Result<Guards<B>, OutOfMemory> {
    Ok(Guards {
      entries: copied(&self.entries, |entry| entry.copy_in(alloc), alloc)?,
    })
  }
}

impl<A: Allocator> Entry<A> {
  fn copy_in<B: Allocator + Clone>(&self, alloc: &B) -> Result<Entry<B>, OutOfMemory> {
    Ok(Entry {
      of: self.of,
      guard: match &self.guard {
        Ok(by) => Ok(by.copy_in(alloc)?),
        Err(why) => Err(*why),
      },
    })
  }
}

impl<A: Allocator> Seek<A> {
  fn copy_in<B: Allocator + Clone>(&self, alloc: &B) -> Result<Seek<B>, OutOfMemory> {
    let value = |v: &Option<Operand<A>>| v.as_ref().map(|v| v.copy_in(alloc)).transpose();
    Ok(Seek {
      from: Position {
        values: copied(&self.from.values, value, alloc)?,
      },
      tests: self.tests.copy_in(alloc)?,
    })
  }
}
