//! A request that may be asked.
use crate::{
  Cost, Entity, Filter, Loaded, Matcher, Meta, OutOfMemory, Rejection,
  guard::{GuardWord, NeedsGuard, Ready},
  plan::{MadeFrom, Plan},
};
use core::{fmt, marker::PhantomData};
use std::alloc::{Allocator, Global};
use vitrina::View;

/// A query that may be asked of `E`. `G` says whether its guard is still to be given: only one that is
/// [`Ready`] can be read.
///
/// It lies in the memory of `A`. Where that has no room for a copy, `clone` ends the process, as it
/// does for a list of std's.
///
/// It can be sent to another thread, or shared with one, where the context of its guard and its memory
/// can. A function over any `E` that sends one says so:
/// `where <E::Guarding as GuardWord>::Context: Send`.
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
/// # fn main() -> Result<(), cribble::Rejection> {
/// # let settings = Settings::new();
/// # let gate = Gate::untrusted(&settings);
/// let query = gate.check(Request::by_ids(&[1, 2, 3]))?.guard(&Viewer { tenant: 7 })?;
/// // the server's own condition: nobody is asked whether it may be, and the guard stays
/// let query = query.narrow(Issue::ARCHIVED.eq(false))?;
/// assert_eq!(query.cost().rows(), 3);
/// assert!(query.entities().map(|of| of.name()).eq(["Issue"]));
///
/// let none = query.narrow(Issue::ID.is_in([]))?;
/// assert!(none.is_never());
/// # Ok(())
/// # }
/// ```
#[derive(View)]
#[view(view = none, skip(get), new(const, vis = pub(crate)))]
pub struct Checked<E: Entity, G = Ready, A: Allocator = Global> {
  plan: Plan<A>,
  /// What it costs.
  #[view(get(by = copy, const))]
  cost: Cost,
  // a condition which comes later needs no context: the query keeps its own
  by: MadeFrom<<E::Guarding as GuardWord>::Context>,
  #[view(default(value = PhantomData))]
  of: PhantomData<fn() -> (E, G)>,
}

impl<E: Entity, G, A: Allocator + Clone> Clone for Checked<E, G, A> {
  fn clone(&self) -> Self {
    Self::new(self.plan.clone(), self.cost, self.by.clone())
  }
}

impl<E: Entity, G, A: Allocator + fmt::Debug> fmt::Debug for Checked<E, G, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("Checked")
      .field("plan", &self.plan)
      .field("cost", &self.cost)
      .field("by", &self.by)
      .finish()
  }
}

impl<E: Entity, G, A: Allocator + Clone> Checked<E, G, A> {
  /// Only the rows that meet this too. It is the server's own condition: no policy is asked, and what
  /// it reaches gets its guard from what this query keeps.
  ///
  /// Each call goes over all that was added before, so many conditions are joined to one first.
  pub fn narrow(mut self, more: Filter<E, A>) -> Result<Self, Rejection> {
    let more = more.into_raw().into_made()?;
    self.plan.narrow(more, self.by.erased())?;
    Ok(self)
  }

  /// Every entity whose rows are read, each once, the one that is asked for first. Those that only a
  /// guard asks for are among them once the guard is given.
  pub fn entities(&self) -> impl Iterator<Item = &'static Meta> {
    self.plan.entities()
  }

  /// Whether it is known already that no row can be in the answer.
  pub fn is_never(&self) -> bool {
    self.plan.is_never()
  }

  /// The same query in another memory, with its own copy of what its guards are made from.
  pub fn copy_in<B: Allocator + Clone>(&self, alloc: B) -> Result<Checked<E, G, B>, OutOfMemory> {
    let plan = self.plan.copy_in(&alloc)?;
    Ok(Checked::new(plan, self.cost, self.by.clone()))
  }
}

impl<E, By, A> Checked<E, NeedsGuard<By>, A>
where
  E: Entity<Guarding = NeedsGuard<By>>,
  By: Clone + 'static,
  A: Allocator + Clone,
{
  /// With the guard of every entity whose rows it reads, made from `by`. The query keeps a copy of it,
  /// for whatever a later condition reaches. The copy is made by its own `clone`, which may ask the
  /// heap wherever the query lies.
  pub fn guard(mut self, by: &By) -> Result<Checked<E, Ready, A>, Rejection> {
    self.plan.guard(by)?;
    let by = MadeFrom::Context(by.clone());
    Ok(Checked::new(self.plan, self.cost, by))
  }

  /// Without any guard, for this reason. That goes for whatever a later condition reaches too.
  pub fn without_guard(mut self, why: &'static str) -> Result<Checked<E, Ready, A>, Rejection> {
    self.plan.waive(why)?;
    Ok(Checked::new(self.plan, self.cost, MadeFrom::Waived(why)))
  }
}

impl<E: Entity, A: Allocator + Clone> Checked<E, Ready, A> {
  /// The query without its type, for whoever reads rows by it.
  #[doc(hidden)]
  pub const fn plan(&self) -> &Plan<A> {
    &self.plan
  }

  /// Whatever tells in memory which rows meet it. It is refused where rows of a relation are needed,
  /// in a guard too: [`matcher_with`](Self::matcher_with) takes those.
  pub fn matcher(&self) -> Result<Matcher<'_, 'static, E, A>, Rejection> {
    Matcher::new(&self.plan, &Loaded::new())
  }

  /// The same with the rows of other entities at hand. Each entity to which a relation leads needs all
  /// of its rows there, in a guard too, or it is refused with the relation's name; an empty slice says
  /// that there are none. That refusal is the server's own fault and nothing for a client: it may name
  /// what only a guard passes. The rows that are held against the query are not taken for them, though a
  /// relation leads to their own entity.
  ///
  /// The guard of each entity is run here, once for each of its rows, over the rows as they are. A row
  /// that it hides is as one that is not there. So the rows that the viewer may not see are needed too: a
  /// guard that asks for none of them lets pass what it should hide where they are left out.
  ///
  /// The matcher borrows the rows, and knows of no change to which there are. A row that changes
  /// meanwhile keeps what its guard said of it, and is read as it is now: make a new matcher then.
  ///
  /// What a row costs then is the product of the rows behind each key: three relations inside each
  /// other, each by a name that forty rows share, are 64,000 rows for each one. No limit of the gate
  /// knows how many there are: [`Limits::with_factor`](crate::Limits::with_factor) is the service's own word
  /// for that.
  ///
  /// ```
  /// # use cribble::{path::*, *};
  /// # struct Project {
  /// #   id: i64,
  /// #   name: String,
  /// # }
  /// # impl Project {
  /// #   const ID: Path<Project, i64> = Path::new(0);
  /// #   const NAME: Path<Project, String> = Path::new(1);
  /// # }
  /// # impl Row for Project {
  /// #   type Of = Self;
  /// #   fn cell(&self, member: u16) -> Cell<'_> {
  /// #     match member {
  /// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
  /// #       1 => Cell::Value(<String as Scalar>::lower(&self.name).into()),
  /// #       _ => Cell::Null,
  /// #     }
  /// #   }
  /// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
  /// #     None
  /// #   }
  /// # }
  /// # impl Members for Project {
  /// #   type Guarding = guard::Ready;
  /// #   const PARTS: Parts =
  /// #     Parts::new("Project", &[Project::ID.named("id"), Project::NAME.named("name")], &[]);
  /// # }
  /// # impl Entity for Project {
  /// #   type Key = i64;
  /// #   type KeyPaths = (Path<Project, i64>,);
  /// #   const KEY: Self::KeyPaths = (Project::ID,);
  /// # }
  /// # struct Issue {
  /// #   id: i64,
  /// #   project: i64,
  /// # }
  /// # impl Issue {
  /// #   const ID: Path<Issue, i64> = Path::new(0);
  /// #   const PROJECT_ID: Path<Issue, i64> = Path::new(1);
  /// #   const PROJECT: Link<Issue, Project, One> =
  /// #     Link::reference(0, "project", &[pair(Issue::PROJECT_ID, Project::ID)]);
  /// # }
  /// # impl Row for Issue {
  /// #   type Of = Self;
  /// #   fn cell(&self, member: u16) -> Cell<'_> {
  /// #     match member {
  /// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
  /// #       1 => Cell::Value(<i64 as Scalar>::lower(&self.project).into()),
  /// #       _ => Cell::Null,
  /// #     }
  /// #   }
  /// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
  /// #     None
  /// #   }
  /// # }
  /// # impl Members for Issue {
  /// #   type Guarding = guard::Ready;
  /// #   const PARTS: Parts = Parts::new(
  /// #     "Issue",
  /// #     &[Issue::ID.named("id"), Issue::PROJECT_ID.named("project_id")],
  /// #     &[Issue::PROJECT.raw()],
  /// #   );
  /// # }
  /// # impl Entity for Issue {
  /// #   type Key = i64;
  /// #   type KeyPaths = (Path<Issue, i64>,);
  /// #   const KEY: Self::KeyPaths = (Issue::ID,);
  /// # }
  /// # fn main() -> Result<(), Rejection> {
  /// # let settings = Settings::new();
  /// # let gate = Gate::untrusted(&settings);
  /// let query = gate.check(Issue::PROJECT.then(Project::NAME).eq("tern".into()))?;
  /// let projects = [Project { id: 1, name: "tern".into() }, Project { id: 2, name: "gull".into() }];
  /// let of = query.matcher_with(&Loaded::new().with(&projects))?;
  /// assert!(of.matches(&Issue { id: 1, project: 1 }));
  /// assert!(!of.matches(&Issue { id: 2, project: 2 }));
  /// # Ok(())
  /// # }
  /// ```
  pub fn matcher_with<'q, 'r, B: Allocator>(
    &'q self,
    loaded: &Loaded<'r, B>,
  ) -> Result<Matcher<'q, 'r, E, A>, Rejection> {
    Matcher::new(&self.plan, loaded)
  }
}
