//! What a finished tree costs, and whether a data source answers all of it.
use super::*;
use crate::{
  Answer, Cost, FieldPath, Limit, Limits, Profile, Use,
  policy::{InsideUse, TestUse},
  rejection::*,
};

#[cfg(test)]
mod tests;

/// A scope that is open: where it ends, what a node in it counts, and the type at hand.
#[derive(Clone, Copy)]
struct Scope {
  end: usize,
  one: u64,
  of: Option<&'static Meta>,
}

const MOST: usize = Limit::Scopes.cap() as usize;

impl<A: Allocator> Tree<A> {
  /// Goes once over the nodes, as whoever answers the query will. `said` is what the walk that wrote
  /// them counted.
  pub(super) fn weigh(
    &self,
    said: Cost,
    of: &'static Meta,
    links: &[Reach],
    profile: Option<&dyn Profile>,
    limits: &Limits,
  ) -> Result<Cost, Rejection> {
    // not while it is written: a group that is decided goes with all that it brought
    limits.hold(Limit::TreeNodes, self.nodes.len())?;
    let row = Scope {
      end: usize::MAX,
      one: 1,
      of: Some(of),
    };
    let (mut open, mut via) = ([row; MOST + 1], [FieldPath::new(of, Steps::NONE); MOST]);
    let (mut deep, mut work, mut unindexed) = (0, 0u64, 0);
    for (at, node) in self.nodes.iter().enumerate() {
      while open[deep].end <= at {
        deep -= 1
      }
      let Scope { one, of, .. } = open[deep];
      work = work.saturating_add(one);
      let path = |at: Steps| match of {
        Some(of) if !at.is_empty() => (deep, FieldPath::new(of, at)),
        // an element is asked for as its collection's member
        _ => (deep.saturating_sub(1), via[deep.saturating_sub(1)]),
      };
      let answers =
        |(way, field): (usize, FieldPath), usage: Use| answered(profile, &via[..way], field, usage);
      let (many, field, of) = match node {
        Node::Always | Node::Never | Node::And(_) | Node::Or(_) => continue,
        Node::Test(test) => {
          if let Subject::Member(at) = test.subject {
            let usage = TestUse::new(test.op, test.negated, test.folded);
            answers(path(at), Use::Test(usage))?
          }
          unindexed += u32::from(test.folded || is_slow(test.op));
          continue;
        }
        Node::Keys(keys) => {
          for at in self.members(keys) {
            let usage = TestUse::new(Op::In, keys.negated, false);
            answers(path(*at), Use::Test(usage))?
          }
          continue;
        }
        Node::Each(each) => {
          let (way, field) = path(each.at);
          answers(
            (way, field),
            Use::Inside(InsideUse::new(each.by, each.negated)),
          )?;
          let inside = of.and_then(|of| crate::reach::member(of, each.at));
          (true, field, inside.and_then(MemberMeta::inside))
        }
        Node::Related(related) => {
          let reach = &links[usize::from(related.link)];
          let field = reach.path();
          answers(
            (deep, field),
            Use::Inside(InsideUse::new(related.by, related.negated)),
          )?;
          let has = |profile: &dyn Profile| profile.is_indexed(&via[..deep], field);
          unindexed += u32::from(!is_served(reach) && !profile.is_some_and(has));
          (!reach.is_one(), field, Some(reach.far()))
        }
      };
      via[deep] = field;
      deep += 1;
      let times = if many { limits.factor() } else { 1 };
      open[deep] = Scope {
        end: at + 1 + node.len() as usize,
        one: one.saturating_mul(u64::from(times)),
        of,
      }
    }
    match u32::try_from(work) {
      Ok(work) if work <= limits.get(Limit::Work) => Ok(
        said
          .with_tree_nodes(self.nodes.len() as u32)
          .with_work(work)
          .with_unindexed(unindexed),
      ),
      _ => Err(limits.over(Limit::Work)),
    }
  }
}

/// Puts one name to the data source, where the gate knows it.
pub(super) fn answered(
  profile: Option<&dyn Profile>,
  via: &[FieldPath],
  field: FieldPath,
  usage: Use,
) -> Result<(), Rejection> {
  match profile.map(|profile| profile.answers(via, field, usage)) {
    Some(Answer::Refused(why)) => {
      let why = UnansweredRejection::new(field, usage, why);
      Err(Rejection::Unanswered(why))
    }
    Some(Answer::Exact) | None => Ok(()),
  }
}

/// Whether no index can serve it, whatever a mapping declares.
fn is_slow(op: Op) -> bool {
  matches!(
    op,
    Op::Infix | Op::Suffix | Op::HasAll | Op::HasAny | Op::Matches
  )
}

/// Whether the key of the entity whose rows are read, or a `unique` of it, serves the members that
/// are compared there: they are its first parts, or it is among them.
fn is_served(reach: &Reach) -> bool {
  let (far, side) = (reach.far(), reach.sides().1);
  let serves = |set: &[Steps]| {
    let n = set.len().min(side.members().len());
    let mut first = set.iter().take(n);
    n > 0 && first.all(|part| side.members().any(|m| part.starts_with(&m)))
  };
  side.list().is_none() && (serves(far.key()) || far.unique().iter().any(|set| serves(set)))
}
