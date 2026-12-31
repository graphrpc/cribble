//! How each guarded entity that a plan reads gets its guard, and how the server's own code adds to a
//! query.
use super::*;
use crate::{Limit, Limits, filter::Made, meta::MadeGuard, rejection::*};

#[cfg(test)]
mod tests;

impl<A: Allocator + Clone> Plan<A> {
  /// The guards of this query are made from that value, of which it keeps a copy.
  pub(crate) fn guard<T: Clone + Send + Sync + 'static>(
    &mut self,
    by: &T,
  ) -> Result<(), Rejection> {
    self.by = By::Context(Context::new_in(by.clone(), self.alloc())?);
    self.fill()
  }

  pub(crate) fn waive(&mut self, why: &'static str) -> Result<(), Rejection> {
    self.by = By::Waived(why);
    self.fill()
  }

  /// What bounds the guards, and what the server's own code asks: what nobody passes, with the factor
  /// of the gate.
  fn limits(&self) -> Limits {
    Limits::caps().with_factor(self.factor)
  }

  /// Asks for that too. No policy is asked, and what nobody passes bounds the whole scope.
  ///
  /// After an error the plan is not to be read. Its scope may be lost, and then it gives no part.
  pub(crate) fn narrow(&mut self, more: Made<A>) -> Result<(), Rejection> {
    let (of, caps) = (self.meta, self.limits());
    let (more, said) = Tree::write(of, more, &mut self.links, None, &caps)?;
    let none = Tree::empty_in(self.alloc());
    self.scope = core::mem::replace(&mut self.scope, none).and(more, &caps)?;
    self.scope.weigh(said, of, &self.links, None, &caps)?;
    match self.by {
      // the guard comes later, and with it those of what this reaches
      By::Unsaid if of.is_guarded() => Ok(()),
      _ => self.fill(),
    }
  }

  /// Gives each guarded entity its guard whose rows the scope or the filter reads. One that has an
  /// entry keeps it, and an entry goes whose rows neither reads any more. Rows that only a guard reads
  /// need none: it takes them as they are.
  pub(super) fn fill(&mut self) -> Result<(), Rejection> {
    let (alloc, caps) = (self.alloc(), self.limits());
    let mut read = Vec::new_in(alloc.clone());
    read.give(self.meta)?;
    for node in self.scope.nodes.iter().chain(&self.filter.nodes) {
      if let Node::Related(related) = node {
        let far = self.links[usize::from(related.link)].far();
        if !read.contains(&far) {
          read.give(far)?
        }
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
      let guard = match &self.by {
        By::Unsaid => return Err(Rejection::NoGuard(NoGuardRejection::new(of))),
        By::Waived(why) => Err(*why),
        By::Context(by) => {
          let other = || Rejection::OtherContext(OtherContextRejection::new(of));
          let made = match make(by.get(), &alloc).ok_or_else(other)? {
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

  /// Whether a node leads to rows of that entity. A link may be left of a condition that is gone.
  fn reads(&self, of: &'static Meta) -> bool {
    let guards = self.guards.entries.iter();
    let guards = guards.filter_map(|entry| entry.guard.as_ref().ok());
    let mut trees = [&self.scope, &self.filter].into_iter().chain(guards);
    trees.any(|tree| {
      tree.nodes.iter().any(
        |node| matches!(node, Node::Related(to) if self.links[usize::from(to.link)].far() == of),
      )
    })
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

impl<A: Allocator + Clone> Tree<A> {
  /// This and that, held to these limits before it grows. It stays flat however often more is asked
  /// for: what reads a tree calls itself for each group in another.
  fn and(mut self, mut more: Self, limits: &Limits) -> Result<Self, Rejection> {
    match (&self.nodes[..], &more.nodes[..]) {
      ([Node::Always], _) | (_, [Node::Never]) => return Ok(more),
      (_, [Node::Always]) | ([Node::Never], _) => return Ok(self),
      _ => {}
    }
    let is_group = matches!(self.nodes[0], Node::And(_));
    let nodes = self.nodes.len() + more.nodes.len() + usize::from(!is_group);
    limits.hold(Limit::TreeNodes, nodes)?;
    limits.hold(Limit::Operands, self.operands.len() + more.operands.len())?;
    let all = self.operands.iter().chain(&more.operands);
    limits.hold(Limit::Bytes, all.map(|v| Operand::len_of(v.get())).sum())?;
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
    if !is_group {
      self.nodes.room(1)?;
      self.nodes.insert(0, Node::And(Group { len: 0 }))
    }
    self.nodes.join(more.nodes)?;
    self.members.join(more.members)?;
    self.operands.join(more.operands)?;
    self.fill(0);
    Ok(self)
  }
}
