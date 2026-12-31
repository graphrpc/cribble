//! Puts each name of a request to the policy. Nothing else in the crate asks one.
use super::*;
use crate::{FieldRef, Profile, Verdict, plan::weigh::answered, reach::collection};

#[cfg(test)]
mod tests;

/// Who is asked, and the way to whatever is named next.
pub(super) struct Names<'a, A: Allocator> {
  /// Nobody is asked of the server's own conditions.
  policy: Option<&'a dyn Policy>,
  limits: &'a Limits,
  /// Whether whoever asks has named what is asked for.
  named: bool,
  /// A path for each scope that is open, the outermost first.
  via: Vec<FieldPath, A>,
}

impl<'a, A: Allocator> Names<'a, A> {
  pub(super) fn new(policy: Option<&'a dyn Policy>, limits: &'a Limits, alloc: A) -> Self {
    Self {
      policy,
      limits,
      named: true,
      via: Vec::new_in(alloc),
    }
  }

  /// The same for ways that whoever asks has not named.
  fn unnamed(self) -> Self {
    Self {
      named: false,
      ..self
    }
  }

  /// How many scopes are open once one more is, if so many may stand inside each other.
  pub(super) fn deeper(&self) -> Result<usize, Rejection> {
    let open = self.via.len() + 1;
    self.limits.hold(Limit::Scopes, open)?;
    Ok(open)
  }

  pub(super) fn enter(&mut self, field: FieldPath) -> Result<(), OutOfMemory> {
    self.via.give(field)
  }

  pub(super) fn leave(&mut self) {
    self.via.pop();
  }

  /// Whether each step of a way is there, and may be asked. A step is put to the policy as a name of
  /// the type that states it: a composite for the same use as what is in it, and a reference that the
  /// way passes for a condition on its row.
  ///
  /// How long the way is comes first, which says nothing of a member. Of a way that nobody named, such
  /// as that of a key by which rows are asked for, a refusal tells no more than leads to the step that
  /// was refused.
  pub(super) fn ask(&mut self, at: Steps, here: &Here, usage: Use) -> Result<(), Rejection> {
    self.limits.hold(Limit::Steps, at.len())?;
    let (scopes, mut at, mut here) = (self.via.len(), at, *here);
    while let Some((head, rest)) = beyond(at) {
      let passes = Use::Inside(InsideUse::new(Quant::Is, false));
      self.steps(head, &here, passes)?;
      self.enter(here.path(head))?;
      (at, here) = (rest, Here::row(here.reach(head)?.far()))
    }
    self.steps(at, &here, usage)?;
    self.via.truncate(scopes);
    Ok(())
  }

  /// The same for a way that ends where it passes a relation.
  fn steps(&self, at: Steps, here: &Here, usage: Use) -> Result<(), Rejection> {
    let refused = |at| Rejection::Refused(RefusedRejection::new(here.path(at), usage));
    let told = |n| if self.named { at } else { at.first(n) };
    let ask = |allows: bool, n| {
      if allows {
        Ok(())
      } else {
        Err(refused(told(n)))
      }
    };
    if at.is_empty() {
      // an element is asked for as its collection's member, which does not lie beneath itself
      let field = here.field(at)?;
      let (_, via) = self.via.split_last().ok_or(refused(at))?;
      return ask(
        self.member(field.of, field.meta, field.above, via, usage),
        0,
      );
    }
    let unknown = || here.unknown(at);
    let (mut of, mut above) = (here.of, here.restricted);
    for (n, hop) in (1..).zip(at.iter()) {
      let has = of.ok_or_else(unknown)?;
      match hop {
        Hop::Member(m) => {
          let m = has.members().get(usize::from(m)).ok_or_else(unknown)?;
          ask(self.member(has, m, above, &self.via, usage), n)?;
          above |= has.restricts(m.policy());
          of = m.inside()
        }
        Hop::Relation(link) => {
          let raw = has.relations().get(usize::from(link)).ok_or_else(unknown)?;
          let hidden = above || raw.is_restricted();
          ask(self.allows(has, raw.name(), hidden, &self.via, usage), n)?
        }
      }
    }
    Ok(())
  }

  /// A member, and whatever its value follows from: whoever may ask the one would learn the other. A
  /// composite from which it follows has each of its own members in it.
  fn member(
    &self,
    of: &'static Meta,
    m: &'static MemberMeta,
    above: bool,
    via: &[FieldPath],
    usage: Use,
  ) -> bool {
    let one = |of: &'static Meta, m: &MemberMeta, above: bool| {
      let hidden = above || of.restricts(m.policy());
      self.allows(of, m.name(), hidden, via, usage)
    };
    one(of, m, above)
      && m.derived().iter().all(|n| {
        of.members().get(usize::from(*n)).is_some_and(|m| {
          let above = above || of.restricts(m.policy());
          let refuses = |of: &'static Meta, above| of.members().iter().any(|m| !one(of, m, above));
          // `None`: they are too many to look at, and so may have one that is refused
          let whole = |of: &'static Meta| {
            self.policy.is_none() || of.any_within(above, refuses) == Some(false)
          };
          one(of, m, above) && m.inside().is_none_or(whole)
        })
      })
  }

  fn allows(
    &self,
    of: &'static Meta,
    name: &'static str,
    restricted: bool,
    via: &[FieldPath],
    usage: Use,
  ) -> bool {
    let field = if restricted {
      FieldRef::restricted(of, name, via)
    } else {
      FieldRef::open(of, name, via)
    };
    let allows = |policy: &dyn Policy| matches!(policy.check(&field, usage), Verdict::Allow);
    self.policy.is_none_or(allows)
  }
}

/// Puts each member at the end of these ways to the policy, for one use. Whether it is there, and may
/// be asked, is all that is said here.
pub(in crate::plan) fn ask_ways<A: Allocator>(
  of: &'static Meta,
  ways: impl Iterator<Item = Steps>,
  usage: Use,
  policy: Option<&dyn Policy>,
  limits: &Limits,
  alloc: A,
) -> Result<(), Rejection> {
  let (mut names, row) = (Names::new(policy, limits, alloc), Here::row(of));
  if let Use::Cursor(_) = usage {
    // the finished order has keys that nobody asked for
    names = names.unnamed()
  }
  for at in ways {
    names.ask(at, &row, usage)?
  }
  Ok(())
}

/// Holds the members of a list of keys against the metadata, and puts each to the policy and to the
/// data source, as the condition would be that says the same. All of them, or none, are of the
/// elements of one collection, which is a scope: how many are open is what comes back.
pub(in crate::plan) fn ask_keys<A: Allocator + Clone>(
  of: &'static Meta,
  keys: &KeyList<A>,
  policy: Option<&dyn Policy>,
  profile: Option<&dyn Profile>,
  limits: &Limits,
) -> Result<usize, Rejection> {
  // the request gives values, and the entity or the relation says of which members they are
  let mut names = Names::new(policy, limits, keys.alloc()).unnamed();
  let row = Here::row(of);
  let list = |at: Steps| collection(of, at).map(|(list, _)| list);
  let first = keys.members().first();
  let first = first.ok_or_else(|| row.unknown(Steps::NONE))?;
  let (all, mut here, mut scopes) = (list(*first), row, 0);
  if let Some(at) = all {
    let usage = Use::Inside(InsideUse::new(Quant::Any, false));
    names.ask(at, &row, usage)?;
    scopes = names.deeper()?;
    answered(profile, &names.via, row.path(at), usage)?;
    names.enter(row.path(at))?;
    here = Here::element(row.field(at)?)
  }
  let from = all.map_or(0, |list| list.len());
  for at in keys.members() {
    if list(*at) != all {
      return Err(Rejection::NotOne(NotOneRejection::new(row.path(*at))));
    }
    let at = at.skip(from);
    let field = here.field(at)?;
    if field.meta.kind().is_none() || !field.meta.ops().eq() {
      return Err(here.unknown(at));
    }
    let usage = Use::Test(TestUse::new(Op::In, false, false));
    names.ask(at, &here, usage)?;
    // an element is asked for as its collection's member
    let way = names.via.len().saturating_sub(usize::from(at.is_empty()));
    answered(profile, &names.via[..way], here.path(at), usage)?
  }
  Ok(scopes)
}
