//! A request that may be asked.
use crate::{
  Cost, Entity, FieldPath, Filter, Link, Loaded, Many, Matcher, Members, Meta, OutOfMemory, Quant,
  Rejection, Row,
  guard::{GuardWord, NeedsGuard, Ready},
  plan::{MadeFrom, Plan, Reach, Related},
};
use core::{fmt, marker::PhantomData, ptr};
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

  /// Only the rows to which a relation leads from this one too: the children of a parent, for its own
  /// list of them. A parent that names none has none.
  ///
  /// It does not ask whether the parent may be seen: whoever calls it has the row. No policy is asked
  /// either, as for [`narrow`](Self::narrow).
  ///
  /// ```
  /// # use cribble::{path::*, *};
  /// # struct Comment {
  /// #   id: i64,
  /// #   issue: i64,
  /// #   text: String,
  /// # }
  /// # impl Comment {
  /// #   const ID: Path<Comment, i64> = Path::new(0);
  /// #   const ISSUE_ID: Path<Comment, i64> = Path::new(1);
  /// #   const TEXT: Path<Comment, String> = Path::new(2);
  /// #   const ISSUE: Link<Comment, Issue, One> =
  /// #     Link::reference(0, "issue", &[pair(Comment::ISSUE_ID, Issue::ID)]);
  /// # }
  /// # impl Row for Comment {
  /// #   type Of = Self;
  /// #   fn cell(&self, member: u16) -> Cell<'_> {
  /// #     match member {
  /// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
  /// #       1 => Cell::Value(<i64 as Scalar>::lower(&self.issue).into()),
  /// #       2 => Cell::Value(<String as Scalar>::lower(&self.text).into()),
  /// #       _ => Cell::Null,
  /// #     }
  /// #   }
  /// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
  /// #     None
  /// #   }
  /// # }
  /// # impl Members for Comment {
  /// #   type Guarding = guard::Ready;
  /// #   const PARTS: Parts = Parts::new(
  /// #     "Comment",
  /// #     &[Comment::ID.named("id"), Comment::ISSUE_ID.named("issue_id"), Comment::TEXT.named("text")],
  /// #     &[Comment::ISSUE.raw()],
  /// #   );
  /// # }
  /// # impl Entity for Comment {
  /// #   type Key = i64;
  /// #   type KeyPaths = (Path<Comment, i64>,);
  /// #   const KEY: Self::KeyPaths = (Comment::ID,);
  /// # }
  /// # struct Issue {
  /// #   id: i64,
  /// # }
  /// # impl Issue {
  /// #   const ID: Path<Issue, i64> = Path::new(0);
  /// #   const COMMENTS: Link<Issue, Comment, Many> = Comment::ISSUE.back(0, "comments");
  /// # }
  /// # impl Row for Issue {
  /// #   type Of = Self;
  /// #   fn cell(&self, member: u16) -> Cell<'_> {
  /// #     match member {
  /// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
  /// #       _ => Cell::Null,
  /// #     }
  /// #   }
  /// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
  /// #     None
  /// #   }
  /// # }
  /// # impl Members for Issue {
  /// #   type Guarding = guard::Ready;
  /// #   const PARTS: Parts =
  /// #     Parts::new("Issue", &[Issue::ID.named("id")], &[Issue::COMMENTS.raw()]);
  /// # }
  /// # impl Entity for Issue {
  /// #   type Key = i64;
  /// #   type KeyPaths = (Path<Issue, i64>,);
  /// #   const KEY: Self::KeyPaths = (Issue::ID,);
  /// # }
  /// # fn main() -> Result<(), Rejection> {
  /// # let settings = Settings::new();
  /// # let gate = Gate::untrusted(&settings);
  /// let query = gate.check(Comment::TEXT.contains("tern"))?;
  /// let of = query.under(Issue::COMMENTS, &Issue { id: 1 })?;
  /// let of = of.matcher()?;
  /// let comment = |issue| Comment { id: 7, issue, text: "a tern".into() };
  /// assert!(of.matches(&comment(1)) && !of.matches(&comment(2)));
  /// # Ok(())
  /// # }
  /// ```
  pub fn under<S: Members>(
    mut self,
    relation: Link<S, E, Many>,
    parent: &impl Row<Of = S>,
  ) -> Result<Self, Rejection> {
    let (from, by) = (Meta::of::<S>(), self.by.erased());
    self.plan.under(from, relation.at(), parent, by)?;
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

  /// The conditions on relations that its filter asks of a row of `E`, in their order. One that stands
  /// inside another, or is asked of an element, is not among them, nor is one that a guard or
  /// [`narrow`](Self::narrow) has added. One that [`replace`](Self::replace) has put in is.
  ///
  /// Each can be answered elsewhere, by a search engine or by another service: [`nested`](Self::nested)
  /// is the question for it, and [`replace`](Self::replace) takes the answer.
  ///
  /// ```
  /// # use cribble::{path::*, *};
  /// # struct Comment {
  /// #   id: i64,
  /// #   issue: i64,
  /// #   text: String,
  /// # }
  /// # impl Comment {
  /// #   const ID: Path<Comment, i64> = Path::new(0);
  /// #   const ISSUE_ID: Path<Comment, i64> = Path::new(1);
  /// #   const TEXT: Path<Comment, String> = Path::new(2);
  /// #   const ISSUE: Link<Comment, Issue, One> =
  /// #     Link::reference(0, "issue", &[pair(Comment::ISSUE_ID, Issue::ID)]);
  /// # }
  /// # impl Row for Comment {
  /// #   type Of = Self;
  /// #   fn cell(&self, member: u16) -> Cell<'_> {
  /// #     match member {
  /// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
  /// #       1 => Cell::Value(<i64 as Scalar>::lower(&self.issue).into()),
  /// #       2 => Cell::Value(<String as Scalar>::lower(&self.text).into()),
  /// #       _ => Cell::Null,
  /// #     }
  /// #   }
  /// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
  /// #     None
  /// #   }
  /// # }
  /// # impl Members for Comment {
  /// #   type Guarding = guard::Ready;
  /// #   const PARTS: Parts = Parts::new(
  /// #     "Comment",
  /// #     &[Comment::ID.named("id"), Comment::ISSUE_ID.named("issue_id"), Comment::TEXT.named("text")],
  /// #     &[Comment::ISSUE.raw()],
  /// #   );
  /// # }
  /// # impl Entity for Comment {
  /// #   type Key = i64;
  /// #   type KeyPaths = (Path<Comment, i64>,);
  /// #   const KEY: Self::KeyPaths = (Comment::ID,);
  /// # }
  /// # struct Issue {
  /// #   id: i64,
  /// # }
  /// # impl Issue {
  /// #   const ID: Path<Issue, i64> = Path::new(0);
  /// #   const COMMENTS: Link<Issue, Comment, Many> = Comment::ISSUE.back(0, "comments");
  /// # }
  /// # impl Row for Issue {
  /// #   type Of = Self;
  /// #   fn cell(&self, member: u16) -> Cell<'_> {
  /// #     match member {
  /// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.id).into()),
  /// #       _ => Cell::Null,
  /// #     }
  /// #   }
  /// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
  /// #     None
  /// #   }
  /// # }
  /// # impl Members for Issue {
  /// #   type Guarding = guard::Ready;
  /// #   const PARTS: Parts =
  /// #     Parts::new("Issue", &[Issue::ID.named("id")], &[Issue::COMMENTS.raw()]);
  /// # }
  /// # impl Entity for Issue {
  /// #   type Key = i64;
  /// #   type KeyPaths = (Path<Issue, i64>,);
  /// #   const KEY: Self::KeyPaths = (Issue::ID,);
  /// # }
  /// # fn main() -> Result<(), Rejection> {
  /// # let settings = Settings::new();
  /// # let gate = Gate::untrusted(&settings);
  /// # use std::collections::BTreeSet;
  /// # fn search(of: &Checked<Comment>) -> Result<Vec<Comment>, Rejection> {
  /// #   let all = [(1, 1, "a tern"), (2, 1, "a tern"), (3, 2, "a gull")];
  /// #   let all = all.map(|(id, issue, text)| Comment { id, issue, text: text.into() });
  /// #   let of = of.matcher()?;
  /// #   Ok(all.into_iter().filter(|row| of.matches(row)).take(1).collect())
  /// # }
  /// let query = gate.check(Issue::COMMENTS.any(Comment::TEXT.contains("tern")))?;
  /// let Some(condition) = query.relations().find(|one| one.name() == "comments") else {
  ///   panic!("it has one")
  /// };
  /// // every comment that meets it, page by page, and the issue of each once
  /// let (mut issues, mut next) = (BTreeSet::new(), query.nested::<Comment>(&condition)?);
  /// loop {
  ///   let page = search(&next)?;
  ///   let Some(last) = page.last() else { break };
  ///   next = query.nested::<Comment>(&condition)?.narrow(Comment::ID.gt(last.id))?;
  ///   issues.extend(page.iter().map(|comment| comment.issue))
  /// }
  /// let query = query.replace(&condition, Issue::ID.is_in(issues))?;
  /// let of = query.matcher()?;
  /// assert!(of.matches(&Issue { id: 1 }) && !of.matches(&Issue { id: 2 }));
  /// # Ok(())
  /// # }
  /// ```
  pub fn relations(&self) -> impl Iterator<Item = RelationCondition<'_, A>> {
    let plan = &self.plan;
    let all = plan.relations();
    all.map(move |(at, related)| RelationCondition { plan, at, related })
  }

  /// What such a condition asks of the rows of its relation, as a query for them. `T` is their entity.
  /// It has the guards of this query, and nothing else of it: neither its page nor what the server's
  /// code has added. [`RelationCondition::by`] says how its rows answer the condition.
  ///
  /// It gives 10,000 rows at most. Their order is their key, so what comes behind the last of them is
  /// asked for by [`narrow`](Self::narrow), until nothing comes. For a key of one part that is
  /// `Comment::ID.gt(last)`, as at [`relations`](Self::relations). A key of several parts is compared
  /// as a whole: its last part alone would leave out rows.
  ///
  /// ```
  /// # use cribble::{path::*, *};
  /// # #[derive(Clone, Copy, Debug, PartialEq)]
  /// # struct Line {
  /// #   order: i64,
  /// #   no: i64,
  /// # }
  /// # impl Line {
  /// #   const ORDER: Path<Line, i64> = Path::new(0);
  /// #   const NO: Path<Line, i64> = Path::new(1);
  /// #   const SAME_NO: Link<Line, Line, Many> =
  /// #     Link::join(0, "same_no", &[pair(Line::NO, Line::NO)]);
  /// # }
  /// # impl Row for Line {
  /// #   type Of = Self;
  /// #   fn cell(&self, member: u16) -> Cell<'_> {
  /// #     match member {
  /// #       0 => Cell::Value(<i64 as Scalar>::lower(&self.order).into()),
  /// #       1 => Cell::Value(<i64 as Scalar>::lower(&self.no).into()),
  /// #       _ => Cell::Null,
  /// #     }
  /// #   }
  /// #   fn each(&self, _: u16, _: &mut dyn FnMut(Cell<'_>) -> bool) -> Option<bool> {
  /// #     None
  /// #   }
  /// # }
  /// # impl Members for Line {
  /// #   type Guarding = guard::Ready;
  /// #   const PARTS: Parts = Parts::new(
  /// #     "Line",
  /// #     &[Line::ORDER.named("order"), Line::NO.named("no")],
  /// #     &[Line::SAME_NO.raw()],
  /// #   );
  /// # }
  /// # impl Entity for Line {
  /// #   type Key = (i64, i64);
  /// #   type KeyPaths = (Path<Line, i64>, Path<Line, i64>);
  /// #   const KEY: Self::KeyPaths = (Line::ORDER, Line::NO);
  /// # }
  /// # fn main() -> Result<(), Rejection> {
  /// # let settings = Settings::new();
  /// # let query = Gate::untrusted(&settings).check(Line::SAME_NO.any(Line::NO.gt(0)))?;
  /// # let Some(condition) = query.relations().next() else { panic!("it has one") };
  /// # let last = Line { order: 1, no: 9 };
  /// // the key of a line is its order and its number
  /// let behind = Line::ORDER.gt(last.order);
  /// let behind = behind.or(Line::ORDER.eq(last.order).and(Line::NO.gt(last.no)));
  /// let next = query.nested::<Line>(&condition)?.narrow(behind)?;
  /// let of = next.matcher()?;
  /// assert!(of.matches(&Line { order: 2, no: 1 }) && !of.matches(&last));
  /// # Ok(())
  /// # }
  /// ```
  ///
  /// The answer that [`replace`](Self::replace) takes has limits of its own, which can be below one page
  /// of these rows. Repeats count, so name each key once.
  ///
  /// It is refused for a count, which asks nothing of a row, and for a condition of another query,
  /// though that is a clone of this one.
  pub fn nested<T: Entity>(
    &self,
    condition: &RelationCondition<'_, A>,
  ) -> Result<Checked<T, Ready, A>, Rejection> {
    self.part(condition)?.leads_to(Meta::of::<T>())?;
    let by = self.by.handed::<T>()?;
    let (plan, cost) = self.plan.nested(condition.at, by.erased())?;
    Ok(Checked::new(plan, cost, by))
  }

  /// The same query with that in the place of such a condition: most often the keys of the rows that
  /// meet it, as they were found elsewhere. It is the server's own condition, so no policy is asked.
  ///
  /// Of the rows of the relation, only those that may be seen may count for it: [`nested`](Self::nested)
  /// has the guard of their entity, and this query may lose it along with the old condition.
  ///
  /// The answer has limits: 65,536 values in one list, repeats counted, and 100,000 operands in the whole
  /// filter. A key of several parts is asked for part by part, and 10,000 nodes are the most of it: the
  /// keys of 3,333 rows with two parts, or of 2,499 with three. What is above that is refused
  /// ([`Rejection::Limit`]), and never cut.
  ///
  /// A `not` that stood before the old one stands before the new one. So the new one has to be whole:
  /// with the first page of [`nested`](Self::nested) alone, the query would show rows that it must not.
  /// And nothing in it may be null there, or the row would be lost: it is refused
  /// ([`Rejection::NullUnderNot`]) for a test on a member that can be null, but one for null itself; for
  /// one on a member beyond a reference; for `is`; and for a condition on a collection that can be null.
  /// What stands inside a collection or a relation is free. Whether there is such a `not` is not told, so
  /// answer by the key, which is never null.
  ///
  /// The `not` of an [`Is`](Quant::Is) is none of those, whether a client wrote it before `is` or at a
  /// test on a path through a reference: it stands inside, in what `nested` asks, and not before the new
  /// one. The rows that `nested` gives are chosen by it already. An answer that is made without them has
  /// to say it itself: in the place of `!Issue::PROJECT.is(Project::ID.eq(1))` go the issues of every
  /// other project that may be seen, and not those of project 1.
  ///
  /// A test for null on such a path is no `Is`: it is told as [`Any`](Quant::Any), and `nested` asks for
  /// the rows that have a value. `is_null` is the `not` of that, and it stays before the new one.
  ///
  /// What [`cost`](Self::cost) says stays that of what was asked.
  pub fn replace(
    &self,
    condition: &RelationCondition<'_, A>,
    with: Filter<E, A>,
  ) -> Result<Self, Rejection> {
    self.part(condition)?;
    let with = with.into_raw().into_made()?;
    let plan = self.plan.replace(condition.at, with, self.by.erased())?;
    Ok(Self::new(plan, self.cost, self.by.clone()))
  }

  /// The relation of a condition, if that is one of this query. It borrows its query, so that no other
  /// can lie at the same address.
  fn part(&self, condition: &RelationCondition<'_, A>) -> Result<Reach, Rejection> {
    if !ptr::eq(&self.plan, condition.plan) {
      return Err(Rejection::OtherQuery);
    }
    Ok(condition.reach())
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
  /// All of the rows are gone through for it. So a matcher for each parent, after
  /// [`under`](Self::under), goes through them for each.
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

/// A condition on a relation, as the filter of a query asks it: [`Checked::relations`] gives them. It is
/// a part of that one query, and borrows it.
pub struct RelationCondition<'q, A: Allocator = Global> {
  plan: &'q Plan<A>,
  /// The place of its node in the filter.
  at: usize,
  related: &'q Related,
}

impl<A: Allocator> RelationCondition<'_, A> {
  /// The name of the relation, as its type states it.
  pub fn name(&self) -> &'static str {
    self.reach().raw().name()
  }

  /// The way to the relation from the entity that is asked for: a composite's has one.
  pub fn path(&self) -> FieldPath {
    self.reach().path()
  }

  /// How it goes over the rows of the relation. A `not` before the whole condition is not told:
  /// [`Checked::replace`] keeps it. That of an [`Is`](Quant::Is) stands inside, in what
  /// [`Checked::nested`] asks. A test for null on a path through a reference is told as
  /// [`Any`](Quant::Any), and its `not` is kept too.
  ///
  /// - [`Is`](Quant::Is), [`Found`](Quant::Found) and [`Any`](Quant::Any) hold where the relation has a
  ///   row that [`Checked::nested`] gives.
  /// - [`All`](Quant::All) cannot be answered by those rows: it holds where every row that may
  ///   be seen is among them.
  /// - [`Count`](Quant::Count) is about a number, and `nested` refuses it.
  pub const fn by(&self) -> Quant {
    self.related.by()
  }

  fn reach(&self) -> Reach {
    self.plan.links()[usize::from(self.related.link())]
  }
}

impl<A: Allocator> Clone for RelationCondition<'_, A> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<A: Allocator> Copy for RelationCondition<'_, A> {}

/// It shows no value: one may be a secret.
impl<A: Allocator> fmt::Debug for RelationCondition<'_, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("RelationCondition")
      .field("path", &self.path())
      .field("by", &self.by())
      .finish()
  }
}
