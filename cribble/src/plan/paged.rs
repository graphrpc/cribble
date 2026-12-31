//! How the sort keys and the page token of a request become an order and a place in it.
use super::*;
use crate::{
  FieldPath, Gate, Limit, Limits, Profile, SortKey, Use,
  path::Hop,
  plan::weigh::answered,
  policy::{CursorUse, InsideUse},
};

#[cfg(test)]
mod tests;

/// How the page tokens of a query are sealed. Whoever writes one seals it so, and nobody leaves it
/// out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sealing {
  /// They are not.
  None,
  /// They are signed, and can be read.
  Signed,
  /// They are encrypted.
  Hidden,
}

impl Sealing {
  pub(crate) fn of(gate: &Gate<'_>) -> Self {
    match gate.seal() {
      None => Self::None,
      Some((seal, _)) if seal.hides() => Self::Hidden,
      Some(_) => Self::Signed,
    }
  }
}

/// How many sort keys were said, and how many references they pass: a way to one counts once, however
/// many keys go on from there. A key that decides nothing, and is left out later, counts too.
pub(super) fn hold_order<E>(keys: &[SortKey<E>], limits: &Limits) -> Result<(u32, u32), Rejection> {
  limits.hold(Limit::SortKeys, keys.len())?;
  let mut joins = 0;
  for (i, key) in keys.iter().enumerate() {
    let (at, before) = (key.raw().at(), &keys[..i]);
    let references = (1..=at.len())
      .filter(|n| matches!(at.get(n - 1), Some(Hop::Relation(_))))
      .map(|n| at.first(n));
    let new = references.filter(|way| !before.iter().any(|key| key.raw().at().starts_with(way)));
    joins += new.count()
  }
  limits.hold(Limit::Joins, joins)?;
  Ok((keys.len() as u32, joins as u32))
}

impl<A: Allocator + Clone> Order<A> {
  /// The order that these keys ask for, if the gate lets it pass.
  ///
  /// Each key is put to the policy before anything else is said of it, one that is left out too. Then
  /// so is each key of the finished order, whether somebody asked for it or not: its value goes into
  /// the page tokens. A client's order says before a row is read how long those can be.
  pub(super) fn check<E>(
    of: &'static Meta,
    keys: &[SortKey<E>],
    gate: &Gate<'_>,
    links: &mut Vec<Reach, A>,
  ) -> Result<Self, Rejection> {
    let (limits, policy, alloc) = (gate.limits(), gate.policy(), links.allocator().clone());
    let asked = keys.iter().map(|key| key.raw().at());
    write::ask_ways(of, asked, Use::Order, policy, limits, alloc.clone())?;
    let nulls = gate.settings().null_order();
    let order = Self::resolve(of, keys.iter().map(SortKey::raw), nulls, links)?;
    let hidden = Sealing::of(gate) == Sealing::Hidden;
    let cursor = Use::Cursor(CursorUse::new(hidden));
    let ways = order.keys.iter().map(|key| key.member.way(links));
    write::ask_ways(of, ways, cursor, policy, limits, alloc)?;
    if let Some(profile) = gate.profile() {
      order.answered(of, links, profile)?
    }
    if gate.is_untrusted() {
      order.form(of, links, gate).largest()?;
      let mut keys = order.keys.iter();
      keys.try_for_each(|key| key.hold_widest(limits))?
    }
    Ok(order)
  }

  /// The place that a token names, and what lies beyond it on the side of that page.
  pub(super) fn seek_from(
    &self,
    token: &str,
    last: bool,
    of: &'static Meta,
    links: &[Reach],
    gate: &Gate<'_>,
  ) -> Result<Seek<A>, Rejection> {
    let from = self.form(of, links, gate).read(token, gate.limits())?;
    let seek = if last {
      self.before(from)
    } else {
      self.after(from)
    };
    Ok(seek?)
  }

  /// Whether the data source sorts by each key, and passes the references on the way to it.
  fn answered(
    &self,
    of: &'static Meta,
    links: &[Reach],
    profile: &dyn Profile,
  ) -> Result<(), Rejection> {
    for key in &self.keys {
      let mut via = [FieldPath::new(of, Steps::NONE); MAX_ROUTE];
      let (route, mut here) = (key.member.route(), of);
      for (n, link) in route.iter().enumerate() {
        let reach = &links[usize::from(*link)];
        let passes = Use::Inside(InsideUse::new(Quant::Is, false));
        answered(Some(profile), &via[..n], reach.path(), passes)?;
        (via[n], here) = (reach.path(), reach.far())
      }
      let field = FieldPath::new(here, key.member.at);
      answered(Some(profile), &via[..route.len()], field, Use::Order)?
    }
    Ok(())
  }
}

impl<A: Allocator> Order<A> {
  /// What the page tokens of this order are for that gate.
  pub(crate) fn form<'a>(
    &'a self,
    of: &'static Meta,
    links: &'a [Reach],
    gate: &Gate<'a>,
  ) -> Form<'a, A> {
    let form = Form::new(of, self, links, gate.limits().get(Limit::Token));
    match gate.seal() {
      Some((seal, bind)) => form.with_seal(seal, bind),
      None => form,
    }
  }

  /// How many of its keys lie beyond a reference: no index serves one.
  pub(super) fn unindexed(&self) -> u32 {
    let keys = self.keys.iter();
    keys.filter(|key| !key.member.route().is_empty()).count() as u32
  }
}
