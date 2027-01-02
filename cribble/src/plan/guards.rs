//! How each guarded entity that a plan reads gets its guard, and how the server's own code adds to a
//! query.
use super::*;
use crate::{Cost, Limit, Limits, filter::Made, meta::MadeGuard, rejection::*};

#[cfg(test)]
mod tests;

impl<A: Allocator + Clone> Plan<A> {
  /// The guards of this query are made from that value.
  pub(crate) fn guard(&mut self, by: &dyn Any) -> Result<(), Rejection> {
    self.fill(MadeFrom::Context(by))
  }

  pub(crate) fn waive(&mut self, why: &'static str) -> Result<(), Rejection> {
    self.fill(MadeFrom::Waived(why))
  }

  /// What bounds the guards, and what the server's own code asks: what nobody passes, with the factor
  /// of the gate.
  pub(super) fn limits(&self) -> Limits {
    Limits::caps().with_factor(self.factor)
  }

  /// Asks for that too. `by` is what the guards of this query are made from. No policy is asked, and
  /// what nobody passes bounds the whole scope.
  ///
  /// After an error the plan is not to be read. Its scope may be lost, and then it gives no part.
  pub(crate) fn narrow(&mut self, more: Made<A>, by: MadeFrom<&dyn Any>) -> Result<(), Rejection> {
    let (of, caps) = (self.meta, self.limits());
    let (more, said) = Tree::write(of, more, &mut self.links, None, &caps)?;
    self.beside(more, said, by)
  }

  /// Puts a finished condition beside what the server's own code has asked so far.
  pub(super) fn beside(
    &mut self,
    more: Tree<A>,
    said: Cost,
    by: MadeFrom<&dyn Any>,
  ) -> Result<(), Rejection> {
    let (of, caps) = (self.meta, self.limits());
    let none = Tree::empty_in(self.alloc());
    self.scope = core::mem::replace(&mut self.scope, none).and(more, &caps)?;
    self.scope.weigh(said, of, &self.links, None, &caps)?;
    match by {
      // the guard comes later, and with it those of what this reaches
      MadeFrom::Unsaid if of.is_guarded() => Ok(()),
      _ => self.fill(by),
    }
  }

  /// Gives each guarded entity its guard whose rows the scope, the filter or the order reads. One that
  /// has an entry keeps it, and an entry goes whose rows none of them reads any more. Rows that only a
  /// guard reads need none: it takes them as they are.
  pub(crate) fn fill(&mut self, by: MadeFrom<&dyn Any>) -> Result<(), Rejection> {
    let (alloc, caps) = (self.alloc(), self.limits());
    let mut read = Vec::new_in(alloc.clone());
    read.give(self.meta)?;
    let passed = self.scope.passed().chain(self.filter.passed());
    for link in passed.chain(self.order.passed()) {
      let far = self.links[usize::from(link)].far();
      if !read.contains(&far) {
        read.give(far)?
      }
    }
    self.guards.entries.retain(|entry| read.contains(&entry.of));
    for of in read {
      let Some(make) = of.guard_fn() else {
        continue;
      };
      if self.guards.entries.iter().any(|entry| entry.of == of) {
        continue;
      }
      let guard = match by {
        MadeFrom::Unsaid => return Err(Rejection::NoGuard(NoGuardRejection::new(of))),
        MadeFrom::Waived(why) => Err(why),
        MadeFrom::Context(by) => {
          let other = || Rejection::OtherContext(OtherContextRejection::new(of));
          let made = match make(by, &alloc).ok_or_else(other)? {
            MadeGuard::Heap(guard) => guard.into_made()?.copy_in(&alloc)?,
            MadeGuard::Memory(guard) => guard.into_made()?.copy_in(&alloc)?,
          };
          let (guard, said) = Tree::write(of, made, &mut self.links, None, &caps)?;
          guard.weigh(said, of, &self.links, None, &caps)?;
          Ok(guard)
        }
      };
      self.guards.entries.give(Entry { of, guard })?
    }
    Ok(())
  }

  /// Every entity whose rows are read, each once, the one that is asked for first. Once the guard is
  /// given, those that only a guard reads are among them, and [`Guards::of`] knows all the others.
  pub(crate) fn entities(&self) -> impl Iterator<Item = &'static Meta> {
    let links = self.links.iter().enumerate();
    let far = links.filter_map(|(i, link)| {
      let far = link.far();
      let before = self.links[..i].iter().any(|link| link.far() == far);
      (!before && far != self.meta && self.reads(far)).then_some(far)
    });
    core::iter::once(self.meta).chain(far)
  }

  /// Whether a node or a sort key leads to rows of that entity. A link may be left of a condition that
  /// is gone.
  fn reads(&self, of: &'static Meta) -> bool {
    let guards = self.guards.entries.iter();
    let guards = guards.filter_map(|entry| entry.guard.as_ref().ok());
    let trees = [&self.scope, &self.filter].into_iter().chain(guards);
    let mut passed = trees.flat_map(Tree::passed).chain(self.order.passed());
    passed.any(|link| self.links[usize::from(link)].far() == of)
  }

  /// Whether no row can be in the answer.
  pub(crate) fn is_never(&self) -> bool {
    let none = |tree: &Tree<A>| matches!(tree.nodes[..], [Node::Never]);
    let guard = self.guards.of(self.meta);
    none(&self.scope)
      || none(&self.filter)
      || self.keys.as_ref().is_some_and(KeyList::is_empty)
      || matches!(guard, Ok(Guard::By(tree)) if none(tree))
  }
}

impl<A: Allocator> Order<A> {
  /// The relations that lead to its keys, by their places among the links.
  pub(crate) fn passed(&self) -> impl Iterator<Item = u16> {
    let routes = self.keys.iter().map(|key| key.member.route());
    routes.flatten().copied()
  }
}

impl<A: Allocator> Tree<A> {
  /// How many bytes its operands have.
  pub(super) fn bytes(&self) -> usize {
    self.operands.iter().map(|v| Operand::len_of(v.get())).sum()
  }

  /// The relations whose rows it reads, by their places among the links.
  pub(crate) fn passed(&self) -> impl Iterator<Item = u16> {
    self.nodes.iter().filter_map(|node| match node {
      Node::Related(related) => Some(related.link),
      _ => None,
    })
  }
}

impl<A: Allocator + Clone> Tree<A> {
  /// This and that, held to these limits before it grows. It stays flat however often more is asked
  /// for: what reads a tree calls itself for each group in another.
  fn and(mut self, more: Self, limits: &Limits) -> Result<Self, Rejection> {
    match (&self.nodes[..], &more.nodes[..]) {
      ([Node::Always], _) | (_, [Node::Never]) => return Ok(more),
      (_, [Node::Always]) | ([Node::Never], _) => return Ok(self),
      _ => {}
    }
    let is_group = matches!(self.nodes[0], Node::And(_));
    let nodes = self.nodes.len() + more.nodes.len() + usize::from(!is_group);
    limits.hold(Limit::TreeNodes, nodes)?;
    limits.hold(Limit::Operands, self.operands.len() + more.operands.len())?;
    limits.hold(Limit::Bytes, self.bytes() + more.bytes())?;
    if !is_group {
      self.nodes.room(1)?;
      self.nodes.insert(0, Node::And(Group { len: 0 }))
    }
    self.join(more)?;
    self.fill(0);
    Ok(self)
  }

  /// Puts those nodes behind these, with what they compare. Nothing says yet that they are inside one.
  pub(super) fn join(&mut self, mut more: Self) -> Result<(), OutOfMemory> {
    let (members, operands) = (self.members.len() as u32, self.operands.len() as u32);
    let behind = |of: &mut Range<u32>, n: u32| *of = of.start + n..of.end + n;
    for node in &mut more.nodes {
      match node {
        Node::Test(test) => {
          behind(&mut test.operands, operands);
          test.ends = (
            test.ends.0.map(|end| end + operands),
            test.ends.1.map(|end| end + operands),
          )
        }
        Node::Keys(keys) => {
          behind(&mut keys.operands, operands);
          behind(&mut keys.members, members)
        }
        Node::Always | Node::Never | Node::And(_) | Node::Or(_) => {}
        Node::Each(_) | Node::Related(_) => {}
      }
    }
    self.nodes.join(more.nodes)?;
    self.members.join(more.members)?;
    self.operands.join(more.operands)
  }
}
