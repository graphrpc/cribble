//! Where a request becomes a query.
use crate::{
  Checked, Entity, Limit, Limits, Policy, Profile, Rejection, Request, Seal, Settings, ValueRef,
  plan::{MadeFrom, Plan},
  rejection::LimitRejection,
};
use core::fmt;
use std::alloc::Allocator;
use vitrina::View;

#[cfg(test)]
mod tests;

/// Checks requests: against the metadata of their entity, against a policy and limits, and against
/// what a data source answers.
///
/// ```
/// # use cribble::{guard::NeedsGuard, Cell, Entity, Filter, Gate, Guarded, Members, Parts, Path, Row};
/// # use cribble::{Request, Scalar, Settings};
/// # struct Issue {
/// #   id: i64,
/// #   tenant: i64,
/// #   archived: bool,
/// # }
/// # impl Issue {
/// #   const ID: Path<Issue, i64> = Path::new(0);
/// #   const TENANT: Path<Issue, i64> = Path::new(1);
/// #   const ARCHIVED: Path<Issue, bool> = Path::new(2);
/// # }
/// # impl Row for Issue {
/// #   type Of = Self;
/// #   fn cell(&self, member: u16) -> Cell<'_> {
/// #     match member {
/// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
/// #       1 => Cell::Value(<i64 as Scalar>::lower(&self.tenant).into()),
/// #       2 => Cell::Value(<bool as Scalar>::lower(&self.archived).into()),
/// #       _ => Cell::Null,
/// #     }
/// #   }
/// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
/// #     None
/// #   }
/// # }
/// # impl Members for Issue {
/// #   type Guarding = NeedsGuard<Viewer>;
/// #   const PARTS: Parts = Parts::new(
/// #     "Issue",
/// #     &[Issue::ID.named("id"), Issue::TENANT.named("tenant"), Issue::ARCHIVED.named("archived")],
/// #     &[],
/// #   );
/// # }
/// # impl Entity for Issue {
/// #   type Key = i64;
/// #   type KeyPaths = (Path<Issue, i64>,);
/// #   const KEY: Self::KeyPaths = (Issue::ID,);
/// # }
/// # #[derive(Clone)]
/// # struct Viewer {
/// #   tenant: i64,
/// # }
/// # impl Guarded for Issue {
/// #   type By = Viewer;
/// #   fn guard(by: &Viewer) -> Filter<Self> {
/// #     Issue::TENANT.eq(by.tenant)
/// #   }
/// # }
/// const SETTINGS: Settings = Settings::new();
///
/// # fn main() -> Result<(), cribble::Rejection> {
/// // what a client sends: its reason to be refused may go back to it
/// let request = Request::list().filter(Issue::ID.gt(10));
/// let query = Gate::untrusted(&SETTINGS).check(request)?;
/// // none of its rows is read before this
/// let query = query.guard(&Viewer { tenant: 7 })?;
/// assert_eq!(query.cost().rows(), 50);
///
/// // what the server's own code asks, for every tenant
/// let job = Gate::trusted(&SETTINGS).check(Issue::ARCHIVED.eq(true))?;
/// let job = job.without_guard("the nightly job")?;
/// # let _ = job;
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Copy, View)]
#[view(view = none, skip(get))]
pub struct Gate<'g> {
  /// What the service has set.
  #[view(get(const, vis = pub(crate)))]
  settings: Settings,
  /// How much may be asked.
  #[view(get(const, vis = pub(crate)))]
  limits: Limits,
  /// Who says what may be asked, in place of the marks of the members.
  #[view(option, with(const), get(by = copy, vis = pub(crate)), skip(ref, ref_mut))]
  policy: Option<&'g dyn Policy>,
  /// What the data source answers. The rest is refused here, before anything runs.
  #[view(option, with(const), get(by = copy, vis = pub(crate)), skip(ref, ref_mut))]
  profile: Option<&'g dyn Profile>,
  /// What seals its page tokens, and what else they belong to.
  #[view(get(by = copy, vis = pub(crate)))]
  seal: Option<(&'g dyn Seal, &'g [u8])>,
  /// Whether it is for what a client sends. It is read where an order is checked, and nowhere else:
  /// if that changes, look again at the tests that take the mark away.
  #[view(
    get(rename = is_untrusted, const, vis = pub(crate)),
    with(const, vis = pub(crate), attrs(cfg(test)))
  )]
  untrusted: bool,
}

/// A policy that goes by the marks of the members alone.
struct Marks;

impl Policy for Marks {}

impl<'g> Gate<'g> {
  /// Its page tokens are sealed. `bind` is what else a token belongs to, such as a tenant, a viewer or
  /// the filter of the list: it is not in the token, and one that was made for another does not open.
  ///
  /// Without a seal whoever gets a token can read the values in it, and write one of its own.
  ///
  /// A token belongs to its entity by name and revision, so two entities of one name and one order
  /// take each other's tokens. Where that matters, give them different revisions, or put the list's
  /// name into `bind`. It does matter where the tokens of one hide a value: the pages that the other
  /// begins with them show it, so two such lists must not share a `bind`.
  #[must_use]
  pub const fn with_seal(self, seal: &'g dyn Seal, bind: &'g [u8]) -> Self {
    Self {
      seal: Some((seal, bind)),
      ..self
    }
  }
}

impl Gate<'_> {
  /// For what a client sends: held to the limits of these settings, and to a policy that refuses what
  /// is marked as restricted.
  pub const fn untrusted(settings: &Settings) -> Self {
    Self {
      settings: *settings,
      limits: *settings.limits(),
      policy: Some(&Marks),
      profile: None,
      seal: None,
      untrusted: true,
    }
  }

  /// For what the server's own code asks: held to what nobody passes, and to no policy. The guard is
  /// asked for all the same.
  pub const fn trusted(settings: &Settings) -> Self {
    let factor = settings.limits().factor();
    Self {
      settings: *settings,
      limits: Limits::caps().with_factor(factor),
      policy: None,
      profile: None,
      seal: None,
      untrusted: false,
    }
  }

  /// The query, if all of the request may be asked. It lies in the memory of the request.
  pub fn check<E: Entity, A: Allocator + Clone>(
    &self,
    request: impl Into<Request<E, A>>,
  ) -> Result<Checked<E, E::Guarding, A>, Rejection> {
    let asked = request.into().into_asked()?;
    Plan::check(asked, self).map(|(plan, cost)| Checked::new(plan, cost, MadeFrom::Unsaid))
  }
}

impl fmt::Debug for Gate<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Gate")
      .field("settings", &self.settings)
      .field("limits", &self.limits)
      .field("policy", &self.policy.is_some())
      .field("profile", &self.profile.is_some())
      .field("seal", &self.seal.is_some())
      .finish()
  }
}

impl Limits {
  /// Why something is refused that is more than these let.
  pub(crate) const fn over(&self, which: Limit) -> Rejection {
    Rejection::Limit(LimitRejection::new(which, self.get(which)))
  }

  pub(crate) fn hold(&self, which: Limit, n: usize) -> Result<(), Rejection> {
    match n <= self.get(which) as usize {
      true => Ok(()),
      false => Err(self.over(which)),
    }
  }

  /// How long one value is.
  pub(crate) fn hold_operand(&self, v: ValueRef<'_>) -> Result<(), Rejection> {
    let len = crate::operand::Operand::len_of(v);
    if let ValueRef::Number(_) = v {
      self.hold(Limit::NumberBytes, len)?
    }
    self.hold(Limit::OperandBytes, len)
  }
}
