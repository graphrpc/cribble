//! What a client sends, read into a filter.
//!
//! The reader translates and counts, and judges nothing. What a client may not write becomes a node
//! of its own, and whoever checks the filter refuses it, once the policy has let the member be asked.
//! So the policy is asked in one place, and of a member that it refuses nothing else is ever said. An
//! `and`, an `or` or a `not` names no member, and so a null in its place is refused at once.
use super::*;
use crate::{
  Borrowed, Borrows, Entity, Gate, Item, Limits, ListKind, Rejection, Request,
  input::{Ordered, Presence, Span},
  link::{Many, One},
  ops::HasRegex,
  policy::{InsideUse, TestUse},
};
use core::{iter, mem, slice};
use std::boxed::Box;

mod inputs;
mod reading;
#[cfg(test)]
mod tests;

use reading::{Either, Open, Reading, Takes};

/// What a client sends as a filter: a struct of the service's own, with a field for each member that
/// may be asked. It says which field is about which member, a line for each.
///
/// ```
/// use cribble::{
///   FilterInput, Path,
///   input::{Ordered, Presence, TextualOrNull},
///   path::Maybe,
///   read::Reader,
/// };
/// use std::alloc::Allocator;
/// # struct Issue;
/// # impl cribble::Row for Issue {
/// #   type Of = Self;
/// #   fn cell(&self, _: u16) -> cribble::Cell<'_> { cribble::Cell::Null }
/// #   fn each(&self, _: u16, _: &mut dyn FnMut(cribble::Cell<'_>) -> bool) -> Option<bool> { None }
/// # }
/// # impl cribble::Members for Issue {
/// #   type Guarding = cribble::guard::Ready;
/// #   const PARTS: cribble::Parts =
/// #     cribble::Parts::new("Issue", &[Issue::NO.named("no"), Issue::TITLE.named("title")], &[]);
/// # }
/// # impl cribble::Entity for Issue {
/// #   type Key = i64;
/// #   type KeyPaths = (Path<Issue, i64>,);
/// #   const KEY: Self::KeyPaths = (Issue::NO,);
/// # }
///
/// impl Issue {
///   const NO: Path<Issue, i64> = Path::new(0);
///   const TITLE: Path<Issue, String, Maybe> = Path::new(1);
/// }
///
/// #[derive(Default)]
/// struct IssueFilter {
///   and: Presence<Vec<IssueFilter>>,
///   or: Presence<Vec<IssueFilter>>,
///   not: Presence<Box<IssueFilter>>,
///   no: Presence<Ordered<i64>>,
///   title: Presence<TextualOrNull<String>>,
/// }
///
/// impl FilterInput for IssueFilter {
///   type Of = Issue;
///
///   fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Issue, A>) {
///     r.and(&self.and);
///     r.or(&self.or);
///     r.not(&self.not);
///     r.member(Issue::NO, &self.no);
///     r.member(Issue::TITLE, &self.title)
///   }
/// }
/// ```
///
/// A composite's own filter says beside its members what the composite is as a whole, by the
/// operators that it has: `r.eq(&self.eq)`, `r.is_null(&self.is_null)`, and where it goes from one of
/// its members up to another `r.overlaps(&self.overlaps)`.
#[diagnostic::on_unimplemented(
  message = "`{Self}` is no filter that a client sends",
  label = "it does not say which of its fields is about which member",
  note = "implement `FilterInput` for the struct that has a field for each member"
)]
pub trait FilterInput {
  /// What it asks about: an entity, or a composite.
  type Of: Members;

  /// Hands over each field, beside the member that it is about.
  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Self::Of, A>);

  /// Whether this stands for no filter at all, as [`Presence::Absent`] does. A filter that is
  /// there is never absent, though it say nothing: one with no field set matches every row.
  fn is_absent(&self) -> bool {
    false
  }
}

/// Two filters that name each other need a box somewhere, and it may stand on either side.
impl<F: FilterInput, B: Allocator> FilterInput for Box<F, B> {
  type Of = F::Of;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, F::Of, A>) {
    F::read(self, r)
  }

  fn is_absent(&self) -> bool {
    F::is_absent(self)
  }
}

/// One that is absent is no condition, and a null is refused.
impl<F: FilterInput> FilterInput for Presence<F> {
  type Of = F::Of;

  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, F::Of, A>) {
    match self {
      Self::Absent => {}
      Self::Null => r.null(None),
      Self::Value(filter) => filter.read(r),
    }
  }

  fn is_absent(&self) -> bool {
    match self {
      Self::Absent => true,
      Self::Null => false,
      Self::Value(filter) => filter.is_absent(),
    }
  }
}

/// What a client says of one member or of one relation: one of [`input`](crate::input), a composite's
/// own filter, or a struct that has some of the operators alone.
///
/// ```
/// use cribble::{
///   Path,
///   input::Presence,
///   path::Never,
///   read::{Operators, Reader},
/// };
/// use std::alloc::Allocator;
///
/// /// A number that a client may name, and no range of them.
/// struct ById(Presence<i64>);
///
/// impl<'t, R> Operators<'t, Path<R, i64, Never>> for ById {
///   fn read<A: Allocator + Clone>(&'t self, r: &mut Reader<'_, Path<R, i64, Never>, A>) {
///     r.eq(&self.0)
///   }
/// }
/// ```
#[diagnostic::on_unimplemented(
  message = "`{Self}` does not hold the operators of this member",
  label = "not the input of this member",
  note = "a member that can be null takes the twin `..OrNull`, and one that is never null does not; a collection of scalars takes `Items`, any other one and a relation to many `Each`, and a relation to one `To`",
  note = "a composite takes a filter of its own, which implements `FilterInput`"
)]
pub trait Operators<'t, At> {
  /// Hands over each operator.
  fn read<A: Allocator + Clone>(&'t self, r: &mut Reader<'_, At, A>);

  /// Whether this stands for no input at all, as [`Presence::Absent`] does. An input that is
  /// there is never absent, though it say nothing: one with no operator set matches every row.
  fn is_absent(&self) -> bool {
    false
  }
}

/// A composite has a filter of its own, which is read as if its members were those of the row.
impl<R, C, N, F> Operators<'_, Path<R, Whole<C>, N>> for F
where
  R: Members,
  C: Composite<Guarding: ReachedFrom<R::Guarding>>,
  F: FilterInput<Of = C>,
{
  fn read<A: Allocator + Clone>(&self, r: &mut Reader<'_, Path<R, Whole<C>, N>, A>) {
    r.open_members(|r| FilterInput::read(self, r));
  }

  fn is_absent(&self) -> bool {
    F::is_absent(self)
  }
}

/// A path or a relation that starts at `E`.
#[diagnostic::on_unimplemented(
  message = "this does not lead from `{E}`",
  label = "it starts at another type"
)]
pub trait Leads<E> {
  /// What it leads to.
  #[doc(hidden)]
  const SORT: Sort;

  #[doc(hidden)]
  fn way(&self) -> Steps;
}

impl<E, S: Shape, N> Leads<E> for Path<E, S, N> {
  const SORT: Sort = if matches!(S::FACTS.list(), ListKind::No) {
    Sort::Value
  } else {
    Sort::List
  };

  fn way(&self) -> Steps {
    self.at()
  }
}

impl<E, T> Leads<E> for Link<E, T, Many> {
  const SORT: Sort = Sort::Many;

  fn way(&self) -> Steps {
    self.at()
  }
}

impl<E, T> Leads<E> for Link<E, T, One> {
  const SORT: Sort = Sort::One;

  fn way(&self) -> Steps {
    self.at()
  }
}

impl Gate<'_> {
  /// What a client asks for by a filter of the service's own. It never fails here: a request that may
  /// not be asked holds the reason for [`check`](Self::check).
  ///
  /// It is held to this gate's limits as it is read, by what was sent and before any memory is asked
  /// for it. Whoever decoded the struct has asked for its memory before that, and there an empty
  /// filter takes as much as one that says everything. So hold a message's length before it is
  /// decoded, and its depth if the decoder does not, and keep the inputs of a large filter in boxes,
  /// `Presence<Box<Ordered<i64>>>`. What is decoded into [`read_with`](Self::read_with) is held as it
  /// goes, and needs none of that.
  pub fn read<I: FilterInput<Of: Entity>>(&self, input: &I) -> Request<I::Of> {
    self.read_in(input, Global)
  }

  /// The same, for a request that lies in that memory. The operands are copied into it.
  pub fn read_in<I, A>(&self, input: &I, alloc: A) -> Request<I::Of, A>
  where
    I: FilterInput<Of: Entity>,
    A: Allocator + Clone,
  {
    self.read_with(alloc, |r| input.read(r)).0
  }

  /// The same, for whoever decodes a message and builds no struct out of it: `read` hands over what
  /// it finds as it goes. What it gives comes back beside the request.
  ///
  /// ```
  /// # use cribble::{Entity, Gate, Path, Request, input::Presence, path::Never};
  /// # use std::alloc::Global;
  /// # fn wrap<Issue: Entity>(gate: &Gate<'_>, no: Path<Issue, i64, Never>, sent: &[(u32, i64)]) {
  /// let (request, unread) = gate.read_with(Global, |r| {
  ///   for (operator, v) in sent {
  ///     r.at(no, |r| match operator {
  ///       1 => r.eq(&Presence::Value(*v)),
  ///       2 => r.open_in().push(v),
  ///       _ => r.unknown(),
  ///     })?;
  ///   }
  ///   Some(())
  /// });
  /// # let _: (Request<Issue>, Option<()>) = (request, unread);
  /// # }
  /// ```
  pub fn read_with<E, A, T>(
    &self,
    alloc: A,
    read: impl FnOnce(&mut Reader<'_, E, A>) -> T,
  ) -> (Request<E, A>, T)
  where
    E: Entity,
    A: Allocator + Clone,
  {
    let mut reading = Reading::new(*self.limits(), alloc);
    let out = reading.level(On::ROW, read);
    (reading.into_request(), out)
  }
}

/// What the policy hears of a test, and of a condition on what something holds.
const fn test(op: Op, negated: bool) -> Use {
  Use::Test(TestUse::new(op, negated, false))
}

const fn inside(by: Quant, negated: bool) -> Use {
  Use::Inside(InsideUse::new(by, negated))
}

/// What `isNull` asks.
const NULL: Use = test(Op::Null, false);

/// What a level is about, and so which words it has.
#[derive(Clone, Copy, View)]
#[view(view = copy)]
pub enum Sort {
  /// A row. It is no member, so there is nothing to ask the policy for.
  Row,
  /// A value, a composite's too: a member, or an element.
  Value,
  /// A collection.
  List,
  /// A relation to many rows.
  Many,
  /// A relation to one.
  One,
  /// How many a collection or a relation has, at the way to it.
  Count,
}

/// One level: a row, an element, or one member.
#[derive(Clone, Copy)]
struct On {
  /// The way to the member. No step: it is the row or the element itself.
  at: Steps,
  sort: Sort,
  /// The group or quantifier that opened this level, if any.
  under: Option<Ask>,
}

impl On {
  const ROW: Self = Self::new(Steps::NONE, Sort::Row);

  const fn new(at: Steps, sort: Sort) -> Self {
    Self {
      at,
      sort,
      under: None,
    }
  }

  pub(super) const fn under(self, ask: Ask) -> Self {
    Self {
      under: Some(ask),
      ..self
    }
  }

  /// What a null in place of all of it would ask.
  const fn whole(self) -> Option<Use> {
    Some(match self.sort {
      Sort::Row => return None,
      Sort::Value => NULL,
      Sort::List | Sort::Many => inside(Quant::Any, false),
      Sort::One => inside(Quant::Found, false),
      Sort::Count => inside(Quant::Count, false),
    })
  }

  /// What that operator asks. So a member that the policy refuses for an operand is refused for a
  /// null too, before a word is said of it.
  ///
  /// A decoder may have one table of words for every level. A word that belongs to another sort, a
  /// group's at a member or a member's at a row, asks what a null in place of all of it would.
  const fn usage(self, ask: Ask) -> Option<Use> {
    use Sort::{List, Many, One, Value};
    Some(match (self.sort, ask) {
      (Value, Ask::Eq | Ask::In) => test(Op::In, false),
      (Value, Ask::Ne | Ask::NotIn | Ask::DiffersFrom) => test(Op::In, true),
      (Value, Ask::AsciiCi) => Use::Test(TestUse::new(Op::In, false, true)),
      (Value, Ask::Lt | Ask::Le | Ask::Gt | Ask::Ge | Ask::StartsWith) => test(Op::Range, false),
      (Value, Ask::Overlaps | Ask::Encloses | Ask::EnclosedBy) => test(Op::Range, false),
      (Value, Ask::Start | Ask::End) => test(Op::Range, false),
      (Value, Ask::EndsWith) => test(Op::Suffix, false),
      (Value, Ask::Contains) => test(Op::Infix, false),
      (Value, Ask::Matches) => test(Op::Matches, false),
      (Value, Ask::HasAll) => test(Op::HasAll, false),
      (Value, Ask::HasAny) => test(Op::HasAny, false),
      (Value, Ask::HasNone) => test(Op::HasAny, true),
      (Value | List, Ask::IsNull) => NULL,
      (List, Ask::Has | Ask::HasAll | Ask::HasAny) => inside(Quant::Any, false),
      (List, Ask::WithinSet) => inside(Quant::All, false),
      (List | Many, Ask::Any) => inside(Quant::Any, false),
      (List | Many, Ask::All) => inside(Quant::All, false),
      (List | Many, Ask::None | Ask::IsEmpty) => inside(Quant::Any, true),
      (List | Many, Ask::Count) => inside(Quant::Count, false),
      (One, Ask::Is) => inside(Quant::Is, false),
      (One, Ask::IsFound) => inside(Quant::Found, false),
      _ => return self.whole(),
    })
  }

  const fn refused(self, usage: Option<Use>, fault: Fault) -> WrongSaid {
    WrongSaid {
      at: self.at,
      usage,
      fault,
    }
  }
}

/// Takes in what a client says of `At`: an entity's row, a composite, or one member or relation, by
/// the type of its path. [`Gate::read`] hands the first to a [`FilterInput`], which hands it each of
/// its fields.
///
/// An absent operand is no condition, and each of the others is one more: an operator that comes
/// twice is two conditions. Whoever wants the last one alone, or none, sees to that while decoding.
/// Whatever may not be said is refused by [`Gate::check`], which asks the policy for the member
/// first. So no operator returns anything.
///
/// The methods that begin with `open_` are for whoever decodes a message piece by piece. They read
/// what stands inside something, or a list by its items, while the rest of the message is still to
/// come. They return `None` once a limit is passed, and have read nothing then.
pub struct Reader<'r, At, A: Allocator = Global> {
  reading: &'r mut Reading<A>,
  on: On,
  /// Where its first node stands.
  from: usize,
  /// Whether its texts are read without their case.
  folds: bool,
  /// The first operator that cannot be read so, and where it stands.
  unfolded: Option<(usize, Ask)>,
  /// The lists that are open, by their [place](Takes::place).
  lists: [Option<Open<A>>; 3],
  or: Option<Either<A>>,
  of: PhantomData<fn() -> At>,
}

/// More filters for an `and` or for an `or`: [`Reader::open_and`], [`Reader::open_or`].
pub struct Group<'r, E, A: Allocator = Global> {
  reading: &'r mut Reading<A>,
  on: On,
  /// `None`: it is an `and`, and its filters stand beside whatever else is said.
  or: Option<&'r mut Either<A>>,
  of: PhantomData<fn() -> E>,
}

/// More items for a list: [`Reader::open_in`], and the others that take one.
pub struct Values<'r, S, A: Allocator = Global> {
  reading: &'r mut Reading<A>,
  list: &'r mut Open<A>,
  at: Steps,
  of: PhantomData<fn() -> S>,
}

macro_rules! shown {
  ($($n:ident)*) => { $(
    impl<T, A: Allocator> fmt::Debug for $n<'_, T, A> {
      fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct(stringify!($n))
          .field("made", &self.reading)
          .finish_non_exhaustive()
      }
    }
  )* };
}

shown!(Reader Group Values);

impl<E, A: Allocator + Clone> Group<'_, E, A> {
  /// One filter more. `None`: a limit was passed, and nothing was read.
  pub fn entry<T>(&mut self, read: impl FnOnce(&mut Reader<'_, E, A>) -> T) -> Option<T> {
    match &mut self.or {
      Some(or) => self.reading.either(or, self.on, read),
      None => self
        .reading
        .entry(self.on.under(Ask::And), read, |_, _| Ok(())),
    }
  }
}

impl<S, A: Allocator + Clone> Values<'_, S, A> {
  /// One item more.
  pub fn push<'t, T: ?Sized + 't>(&mut self, v: &'t T)
  where
    S: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
  {
    let (list, at) = (&mut *self.list, self.at);
    self
      .reading
      .go(|r| r.push::<S::Borrowed<'t, T>, T>(list, v, at))
  }

  /// So many more may come. It is a client's word, so nothing goes by it, and all the room that is
  /// made for it, in however many lists, is no more than the limits let come.
  pub fn reserve(&mut self, more: usize) {
    self.reading.reserve(self.list, more)
  }
}

/// What every level takes.
impl<'r, At, A: Allocator + Clone> Reader<'r, At, A> {
  fn over(reading: &'r mut Reading<A>, on: On) -> Self {
    Self {
      from: reading.here(),
      reading,
      on,
      folds: false,
      unfolded: None,
      lists: [None, None, None],
      or: None,
      of: PhantomData,
    }
  }

  /// Closes what is still open.
  fn end(&mut self) {
    let on = self.on;
    for list in self.lists.iter_mut().filter_map(Option::take) {
      self.reading.go(|r| r.shut(list, on))
    }
    if let Some(or) = self.or.take() {
      self.reading.go(|r| r.end_or(or))
    }
    match self.unfolded {
      // behind a limit the operator may not stand there
      _ if !self.folds || self.is_over() => {}
      Some((node, ask)) => {
        let wrong = on.refused(on.usage(ask), Fault::Unfolded(ask));
        self.reading.refuse(node, wrong)
      }
      None => self.reading.fold(self.from),
    }
  }

  /// A null, where that operator's operand would stand, or nothing where a range needs its
  /// [`Start`](Ask::Start) or its [`End`](Ask::End). `None`: in place of all that is said here.
  /// It is refused, by the member's name and the operator's, once the policy has let the member be
  /// asked. The word may be one that nothing here has.
  pub fn null(&mut self, of: Option<Ask>) {
    let of = of.or(self.on.under);
    let usage = of.map_or(self.on.whole(), |ask| self.on.usage(ask));
    self.wrong(usage, Fault::Null(of))
  }

  /// A member, a relation or an operator of a name that nobody knows here. It is refused, and the
  /// name is not kept. A decoder that would rather pass over it does not say so.
  pub fn unknown(&mut self) {
    self.wrong(self.on.whole(), Fault::Unknown)
  }

  /// Whether a limit was passed. Then the request is refused, whatever is still to come.
  pub const fn is_over(&self) -> bool {
    self.reading.is_over()
  }

  fn wrong(&mut self, usage: Option<Use>, fault: Fault) {
    let wrong = self.on.refused(usage, fault);
    self.reading.go(|r| r.wrong(wrong))
  }

  /// The operand of an operator, if it is there.
  fn there<'t, T>(&mut self, v: &'t Presence<T>, ask: Ask) -> Option<&'t T> {
    match v {
      Presence::Absent => None,
      Presence::Null => {
        self.null(Some(ask));
        None
      }
      Presence::Value(v) => Some(v),
    }
  }

  /// One test on the member, whose operands `count` counts.
  fn test(
    &mut self,
    count: impl FnOnce(&mut Reading<A>) -> Result<(), Rejection>,
    add: impl FnOnce(&mut Made<A>, Subject) -> Result<(), Over>,
  ) {
    let on = self.on;
    self.reading.go(|r| {
      count(r)?;
      r.test(on, add)
    })
  }

  /// `eq`, `ne`, `in` and `notIn`.
  fn list<'t, S, T>(&mut self, of: &'t [T], negated: bool)
  where
    S: Compared<Operand = &'t T>,
    T: 't,
  {
    self.test(
      |r| r.items::<S>(of.iter()),
      |made, on| made.list::<S>(on, of, false, negated),
    )
  }

  /// More items for a list.
  fn values<S>(&mut self, takes: Takes) -> Values<'_, S, A> {
    let Self {
      reading, lists, on, ..
    } = self;
    let list = lists[takes.place()].get_or_insert_with(|| reading.open(takes, *on));
    Values {
      reading,
      list,
      at: on.at,
      of: PhantomData,
    }
  }
}

/// What is said of a row, or of a composite's members.
impl<E: Members, A: Allocator + Clone> Reader<'_, E, A> {
  /// What a client says of one member, or of one relation. The input that belongs to it follows from
  /// its path, and a composite takes a filter of its own.
  pub fn member<'t, M, I>(&mut self, at: M, input: &'t Presence<I>)
  where
    M: Leads<E>,
    I: Operators<'t, M>,
  {
    match input {
      Presence::Absent => {}
      Presence::Null => _ = self.at(at, |r| r.null(None)),
      Presence::Value(input) => _ = self.at(at, |r| input.read(r)),
    }
  }

  /// The same, piece by piece: `read` hands over each operator. `None`: a limit was passed, and
  /// nothing was read.
  pub fn at<M: Leads<E>, T>(
    &mut self,
    at: M,
    read: impl FnOnce(&mut Reader<'_, M, A>) -> T,
  ) -> Option<T> {
    let way = self.reading.way(self.on.at, at.way())?;
    Some(self.reading.level(On::new(way, M::SORT), read))
  }

  /// Each of these filters holds. None of them: every row.
  pub fn and(&mut self, of: &Presence<Vec<impl FilterInput<Of = E>, impl Allocator>>) {
    if let Some(of) = self.there(of, Ask::And) {
      let mut all = self.open_and();
      let _ = of.iter().try_for_each(|f| {
        if f.is_absent() {
          all.reading.absent()
        } else {
          all.entry(|r| f.read(r))
        }
      });
    }
  }

  /// One of these filters holds at least. None of them: no row. Absent entries are left out, so
  /// one whose entries are all absent matches no row; an empty filter is every row.
  pub fn or(&mut self, of: &Presence<Vec<impl FilterInput<Of = E>, impl Allocator>>) {
    if let Some(of) = self.there(of, Ask::Or) {
      let (on, reading) = (self.on, &mut *self.reading);
      reading.go(|r| r.deeper());
      let mut any = reading.or();
      let _ = of.iter().try_for_each(|f| {
        if f.is_absent() {
          reading.skip(&mut any)
        } else {
          reading.either(&mut any, on, |r: &mut Reader<'_, E, A>| f.read(r))
        }
      });
      reading.go(|r| r.end_or(any))
    }
  }

  /// This filter does not hold. An empty one is every row, and so this is none; an absent one is no
  /// condition.
  pub fn not(&mut self, of: &Presence<impl FilterInput<Of = E>>) {
    if let Some(of) = self.there(of, Ask::Not) {
      if of.is_absent() {
        self.reading.absent();
      } else {
        self.open_not(|r| of.read(r));
      }
    }
  }

  /// More filters of an `and`: each of them holds.
  pub fn open_and(&mut self) -> Group<'_, E, A> {
    self.reading.go(|r| r.deeper());
    Group {
      reading: self.reading,
      on: self.on,
      or: None,
      of: PhantomData,
    }
  }

  /// More filters of the `or` that stands here: one of them holds at least. Once this is called it is
  /// there, and is no row while it has no filter.
  pub fn open_or(&mut self) -> Group<'_, E, A> {
    self.reading.go(|r| r.deeper());
    let Self {
      reading, on, or, ..
    } = self;
    let or = or.get_or_insert_with(|| reading.or());
    Group {
      reading,
      on: *on,
      or: Some(or),
      of: PhantomData,
    }
  }

  /// The filter of a `not`: it does not hold.
  pub fn open_not<T>(&mut self, read: impl FnOnce(&mut Reader<'_, E, A>) -> T) -> Option<T> {
    self.reading.not(self.on, read)
  }
}

impl<E: Entity, A: Allocator + Clone> Reader<'_, E, A> {
  /// A condition that no input has, for a word of the filter's own:
  /// `r.filter(|alloc| Issue::DUE.within(alloc).lt(now))`. It is held to the policy and to the limits
  /// as all the others are.
  pub fn filter(&mut self, make: impl FnOnce(A) -> Filter<E, A>) {
    self.reading.go(|r| {
      r.operator(|made| {
        let alloc = made.alloc();
        made.take(make(alloc).into_raw(), false)
      })
    })
  }
}

/// The operators of a value that is compared as a whole, for a member's path and for a composite's
/// own filter.
macro_rules! equality {
  (
    [$($of:tt)*] $at:ty, $s:ty;
    [$($null:tt)*] $nullable:ty
  ) => {
    impl<$($of)* A: Allocator + Clone> Reader<'_, $at, A> {
      /// It is that value.
      pub fn eq<'t, T: 't>(&mut self, v: &'t Presence<T>)
      where
        $s: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
      {
        if let Some(v) = self.there(v, Ask::Eq) {
          self.list::<<$s as Shape>::Borrowed<'t, T>, T>(slice::from_ref(v), false)
        }
      }

      /// It is another value.
      pub fn ne<'t, T: 't>(&mut self, v: &'t Presence<T>)
      where
        $s: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
      {
        if let Some(v) = self.there(v, Ask::Ne) {
          self.list::<<$s as Shape>::Borrowed<'t, T>, T>(slice::from_ref(v), true)
        }
      }

      /// It is one of those values. None of them: no row.
      pub fn is_in<'t, T: 't, B: Allocator>(&mut self, of: &'t Presence<Vec<T, B>>)
      where
        $s: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
      {
        if let Some(of) = self.there(of, Ask::In) {
          self.list::<<$s as Shape>::Borrowed<'t, T>, T>(of, false)
        }
      }

      /// It is none of those values. None of them: every row.
      pub fn not_in<'t, T: 't, B: Allocator>(&mut self, of: &'t Presence<Vec<T, B>>)
      where
        $s: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
      {
        if let Some(of) = self.there(of, Ask::NotIn) {
          self.list::<<$s as Shape>::Borrowed<'t, T>, T>(of, true)
        }
      }

      /// More values of one [`is_in`](Self::is_in), item by item. Once this is called it is there.
      pub fn open_in(&mut self) -> Values<'_, $s, A>
      where
        $s: Compared<Ops: HasEq>,
      {
        self.values(Takes::In)
      }

      /// More values of one [`not_in`](Self::not_in), item by item.
      pub fn open_not_in(&mut self) -> Values<'_, $s, A>
      where
        $s: Compared<Ops: HasEq>,
      {
        self.values(Takes::NotIn)
      }
    }

    impl<$($null)* A: Allocator + Clone> Reader<'_, $nullable, A> {
      /// Whether it is null.
      pub fn is_null(&mut self, v: &Presence<bool>) {
        if let Some(is) = self.there(v, Ask::IsNull) {
          self.test(|_| Ok(()), |made, on| made.null(on, !is))
        }
      }

      /// It is another value than that, or null.
      pub fn differs_from<'t, T: 't>(&mut self, v: &'t Presence<T>)
      where
        $s: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
      {
        if let Some(v) = self.there(v, Ask::DiffersFrom) {
          self.test(
            |r| r.items::<<$s as Shape>::Borrowed<'t, T>>(iter::once(v)),
            |made, on| {
              let from = made.nodes.len();
              made.list::<<$s as Shape>::Borrowed<'t, T>>(on, [v], false, true)?;
              made.null(on, false)?;
              made.group(from, true)
            },
          )
        }
      }
    }
  };
}

equality! {
  [R, S, N,] Path<R, S, N>, S;
  [R, S, N: CanBeNull,] Path<R, S, N>
}

equality! {
  [C: Composite,] C, Whole<C>;
  [C: Composite,] C
}

/// A value that has an order.
impl<R, K: Scalar, N, A: Allocator + Clone> Reader<'_, Path<R, K, N>, A> {
  /// It lies below.
  pub fn lt<'t, T: 't>(&mut self, v: &'t Presence<T>)
  where
    K: Borrows<T, Ops: HasOrd>,
  {
    self.lies(v, Ask::Lt)
  }

  /// It lies below, or is that value.
  pub fn le<'t, T: 't>(&mut self, v: &'t Presence<T>)
  where
    K: Borrows<T, Ops: HasOrd>,
  {
    self.lies(v, Ask::Le)
  }

  /// It lies above.
  pub fn gt<'t, T: 't>(&mut self, v: &'t Presence<T>)
  where
    K: Borrows<T, Ops: HasOrd>,
  {
    self.lies(v, Ask::Gt)
  }

  /// It lies above, or is that value.
  pub fn ge<'t, T: 't>(&mut self, v: &'t Presence<T>)
  where
    K: Borrows<T, Ops: HasOrd>,
  {
    self.lies(v, Ask::Ge)
  }

  fn lies<'t, T: 't>(&mut self, v: &'t Presence<T>, ask: Ask)
  where
    K: Borrows<T>,
  {
    let Some(v) = self.there(v, ask) else {
      return;
    };
    let (low, high) = match ask {
      Ask::Lt => (Bound::Unbounded, Bound::Excluded(&v)),
      Ask::Le => (Bound::Unbounded, Bound::Included(&v)),
      Ask::Gt => (Bound::Excluded(&v), Bound::Unbounded),
      _ => (Bound::Included(&v), Bound::Unbounded),
    };
    self.unfolds(ask);
    self.test(
      |r| r.value::<Borrowed<'t, K, T>>(&v),
      |made, on| made.range::<Borrowed<'t, K, T>>(on, low, high),
    )
  }

  /// That operator comes next, and has no way to read a text without its case.
  fn unfolds(&mut self, ask: Ask) {
    if self.unfolded.is_none() && !self.reading.is_done() {
      self.unfolded = Some((self.reading.here(), ask))
    }
  }
}

/// A text. What it is searched for is any text, and no value of its type.
impl<R, K: Scalar<Ops: HasText>, N, A: Allocator + Clone> Reader<'_, Path<R, K, N>, A> {
  /// It begins with that text.
  pub fn starts_with(&mut self, v: &Presence<impl AsRef<str>>) {
    self.text(v, Ask::StartsWith, Op::Range)
  }

  /// It ends with that text.
  pub fn ends_with(&mut self, v: &Presence<impl AsRef<str>>) {
    self.text(v, Ask::EndsWith, Op::Suffix)
  }

  /// That text stands in it.
  pub fn contains(&mut self, v: &Presence<impl AsRef<str>>) {
    self.text(v, Ask::Contains, Op::Infix)
  }

  /// That regular expression matches it.
  pub fn matches(&mut self, v: &Presence<impl AsRef<str>>)
  where
    K::Ops: HasRegex,
  {
    if v.is_value() {
      self.unfolds(Ask::Matches)
    }
    self.text(v, Ask::Matches, Op::Matches)
  }

  /// Whether `A` to `Z` are read as `a` to `z` by equality and by the tests on text, those that came
  /// before it too. An order and a pattern are refused beside it.
  pub fn ascii_ci(&mut self, v: &Presence<bool>) {
    if let Some(folds) = self.there(v, Ask::AsciiCi) {
      self.folds |= folds
    }
  }

  fn text(&mut self, v: &Presence<impl AsRef<str>>, ask: Ask, op: Op) {
    if let Some(v) = self.there(v, ask) {
      let v = v.as_ref();
      self.test(
        |r| r.needle(op, v),
        |made, on| match op {
          Op::Range => made.starts(on, v, false),
          op => made.text(on, op, v, false),
        },
      )
    }
  }
}

/// A set of flags.
impl<R, K: Scalar<Ops: HasBits>, N, A: Allocator + Clone> Reader<'_, Path<R, K, N>, A> {
  /// Every bit of that mask is set.
  pub fn has_all<'t, T: 't>(&mut self, mask: &'t Presence<T>)
  where
    K: Borrows<T>,
  {
    self.bits(mask, Ask::HasAll, (Op::HasAll, false))
  }

  /// A bit of that mask is set.
  pub fn has_any<'t, T: 't>(&mut self, mask: &'t Presence<T>)
  where
    K: Borrows<T>,
  {
    self.bits(mask, Ask::HasAny, (Op::HasAny, false))
  }

  /// No bit of that mask is set.
  pub fn has_none<'t, T: 't>(&mut self, mask: &'t Presence<T>)
  where
    K: Borrows<T>,
  {
    self.bits(mask, Ask::HasNone, (Op::HasAny, true))
  }

  fn bits<'t, T: 't>(&mut self, mask: &'t Presence<T>, ask: Ask, (op, negated): (Op, bool))
  where
    K: Borrows<T>,
  {
    if let Some(mask) = self.there(mask, ask) {
      self.test(
        |r| r.value::<Borrowed<'t, K, T>>(&mask),
        |made, on| made.bits::<Borrowed<'t, K, T>>(on, op, &mask, negated),
      )
    }
  }
}

/// The operators of a composite that goes from one of its members up to another, for a member's path
/// and for the composite's own filter.
macro_rules! stretches {
  ([$($of:ident: $bound:ident,)*] $at:ty, $from:ty, $null:ty) => {
    impl<$($of: $bound,)* C, A> Reader<'_, $at, A>
    where
      C: Ranged,
      C::Guarding: ReachedFrom<<$from as Members>::Guarding>,
      A: Allocator + Clone,
    {
      /// They share an instant.
      pub fn overlaps<'t, T: 't>(&mut self, v: &'t Presence<Span<T>>)
      where
        C::Point: Borrows<T>,
      {
        self.stretch(v, Ask::Overlaps)
      }

      /// It has all of that range in it.
      pub fn encloses<'t, T: 't>(&mut self, v: &'t Presence<Span<T>>)
      where
        C::Point: Borrows<T>,
      {
        self.stretch(v, Ask::Encloses)
      }

      /// That range has all of it.
      pub fn enclosed_by<'t, T: 't>(&mut self, v: &'t Presence<Span<T>>)
      where
        C::Point: Borrows<T>,
      {
        self.stretch(v, Ask::EnclosedBy)
      }

      fn stretch<'t, T: 't>(&mut self, v: &'t Presence<Span<T>>, ask: Ask)
      where
        C::Point: Borrows<T>,
      {
        let Some(v) = self.there(v, ask) else {
          return;
        };
        let (Presence::Value(start), Presence::Value(end)) = (v.start(), v.end()) else {
          for end in [v.start(), v.end()] {
            if let Presence::Value(end) = end {
              self
                .reading
                .go(|r| r.value::<Borrowed<'t, C::Point, T>>(&end));
            }
          }
          let missing = if v.start().is_value() { Ask::End } else { Ask::Start };
          return self.null(Some(missing));
        };
        let (ends, at) = (start..end, self.on.at);
        self.test(
          |r| r.ends::<Borrowed<'t, C::Point, T>>(ask, &ends),
          |made, _| {
            let path = Path::<$from, Whole<C>, $null, A>::over_in(at, made.alloc());
            let filter = match ask {
              Ask::Overlaps => path.overlapping::<C, Borrowed<'t, C::Point, T>>(&ends),
              Ask::Encloses => path.enclosing::<C, Borrowed<'t, C::Point, T>>(&ends),
              _ => path.enclosed::<C, Borrowed<'t, C::Point, T>>(&ends),
            };
            made.take(filter.into_raw(), false)
          },
        )
      }
    }
  };
}

stretches!([R: Members, N: NullState,] Path<R, Whole<C>, N>, R, N);
stretches!([] C, C, Never);

/// A composite.
impl<R, C, N, A> Reader<'_, Path<R, Whole<C>, N>, A>
where
  R: Members,
  C: Composite<Guarding: ReachedFrom<R::Guarding>>,
  A: Allocator + Clone,
{
  /// What is said of its members.
  pub fn open_members<T>(&mut self, read: impl FnOnce(&mut Reader<'_, C, A>) -> T) -> Option<T> {
    if self.is_over() {
      return None;
    }
    Some(self.reading.level(self.on, read))
  }
}

/// What a collection has among its elements.
impl<R, S, O, N, A> Reader<'_, Path<R, List<S, O>, N>, A>
where
  R: Members,
  S: Shape<Guarding: ReachedFrom<R::Guarding>>,
  A: Allocator + Clone,
{
  /// That value is among them.
  pub fn has<'t, T: 't>(&mut self, v: &'t Presence<T>)
  where
    S::Core: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
  {
    if let Some(v) = self.there(v, Ask::Has) {
      self.among::<<S::Core as Shape>::Borrowed<'t, T>, T>(slice::from_ref(v), Quant::Any)
    }
  }

  /// Each of those values is among them. No value: every row.
  pub fn has_all<'t, T: 't, B: Allocator>(&mut self, of: &'t Presence<Vec<T, B>>)
  where
    S::Core: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
  {
    if let Some(of) = self.there(of, Ask::HasAll) {
      let at = self.on.at;
      self.reading.go(|r| {
        r.fits(of.len())?;
        of.iter().try_for_each(|v| {
          let one = iter::once(v);
          r.among::<<S::Core as Shape>::Borrowed<'t, T>>(at, one, Quant::Any)
        })
      })
    }
  }

  /// One of those values is among them.
  pub fn has_any<'t, T: 't, B: Allocator>(&mut self, of: &'t Presence<Vec<T, B>>)
  where
    S::Core: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
  {
    if let Some(of) = self.there(of, Ask::HasAny) {
      self.among::<<S::Core as Shape>::Borrowed<'t, T>, T>(of, Quant::Any)
    }
  }

  /// Every element is one of those values.
  pub fn within_set<'t, T: 't, B: Allocator>(&mut self, of: &'t Presence<Vec<T, B>>)
  where
    S::Core: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
  {
    if let Some(of) = self.there(of, Ask::WithinSet) {
      self.among::<<S::Core as Shape>::Borrowed<'t, T>, T>(of, Quant::All)
    }
  }

  fn among<'t, C, T>(&mut self, of: &'t [T], by: Quant)
  where
    C: Compared<Operand = &'t T>,
    T: 't,
  {
    let at = self.on.at;
    self.reading.go(|r| r.among::<C>(at, of.iter(), by))
  }
}

/// The same, item by item.
impl<R, S, O, N, A> Reader<'_, Path<R, List<S, O>, N>, A>
where
  R: Members,
  S: Shape<Core: Compared<Ops: HasEq>, Guarding: ReachedFrom<R::Guarding>>,
  A: Allocator + Clone,
{
  /// More values that are among them, each.
  pub fn open_has_all(&mut self) -> Values<'_, S::Core, A> {
    self.values(Takes::HasAll)
  }

  /// More values of one [`has_any`](Self::has_any). Once this is called it is there.
  pub fn open_has_any(&mut self) -> Values<'_, S::Core, A> {
    self.values(Takes::HasAny)
  }

  /// More values of one [`within_set`](Self::within_set). Once this is called it is there.
  pub fn open_within_set(&mut self) -> Values<'_, S::Core, A> {
    self.values(Takes::WithinSet)
  }
}

/// What a collection and a relation to many have in common. `$one` is what one of them is.
macro_rules! many {
  (
    [$($of:tt)*] $at:ty where [$($bound:tt)*];
    $one:ty, $sort:expr, $($t:lifetime)? $input:ident<$($by:tt)+
  ) => {
    impl<$($of)* A> Reader<'_, $at, A>
    where
      $($bound)*
      A: Allocator + Clone,
    {
      /// One of them meets that condition.
      pub fn any$(<$t>)?(&mut self, of: &$($t)? Presence<impl $input<$($by)+>) {
        if let Some(of) = self.there(of, Ask::Any) {
          if of.is_absent() {
            self.reading.absent();
          } else {
            self.open_any(|r| of.read(r));
          }
        }
      }

      /// Each of them meets it. It holds where there is none.
      pub fn all$(<$t>)?(&mut self, of: &$($t)? Presence<impl $input<$($by)+>) {
        if let Some(of) = self.there(of, Ask::All) {
          if of.is_absent() {
            self.reading.absent();
          } else {
            self.open_all(|r| of.read(r));
          }
        }
      }

      /// None of them meets it.
      pub fn none$(<$t>)?(&mut self, of: &$($t)? Presence<impl $input<$($by)+>) {
        if let Some(of) = self.there(of, Ask::None) {
          if of.is_absent() {
            self.reading.absent();
          } else {
            self.open_none(|r| of.read(r));
          }
        }
      }

      /// [`any`](Self::any), piece by piece.
      pub fn open_any<U>(&mut self, read: impl FnOnce(&mut Reader<'_, $one, A>) -> U) -> Option<U> {
        self.inside((Quant::Any, false), $sort, read)
      }

      /// [`all`](Self::all), piece by piece.
      pub fn open_all<U>(&mut self, read: impl FnOnce(&mut Reader<'_, $one, A>) -> U) -> Option<U> {
        self.inside((Quant::All, false), $sort, read)
      }

      /// [`none`](Self::none), piece by piece.
      pub fn open_none<U>(
        &mut self,
        read: impl FnOnce(&mut Reader<'_, $one, A>) -> U,
      ) -> Option<U> {
        self.inside((Quant::Any, true), $sort, read)
      }

      /// Whether there is none.
      pub fn is_empty(&mut self, v: &Presence<bool>) {
        self.found(v, Ask::IsEmpty)
      }

      /// How many they are.
      pub fn count<B: Allocator>(&mut self, v: &Presence<Ordered<i32, B>>) {
        if let Some(v) = self.there(v, Ask::Count) {
          self.open_count(|r| v.read(r));
        }
      }

      /// [`count`](Self::count), piece by piece: what is said of the number.
      pub fn open_count<U>(
        &mut self,
        read: impl FnOnce(&mut Reader<'_, Path<Item<i32>, i32, Never>, A>) -> U,
      ) -> Option<U> {
        if self.is_over() {
          return None;
        }
        let on = On::new(self.on.at, Sort::Count).under(Ask::Count);
        Some(self.reading.level(on, read))
      }
    }
  };
}

many! {
  [R, S, O, N,] Path<R, List<S, O>, N>
  where [R: Members, S: Shape<Guarding: ReachedFrom<R::Guarding>>,];
  Path<S::About, S::Core, S::Null>, Sort::Value,
  't Operators<'t, Path<S::About, S::Core, S::Null>>
}

many! {
  [R, T: Members,] Link<R, T, Many> where [];
  T, Sort::Row, FilterInput<Of = T>
}

/// The one row that a relation leads to.
impl<R, T: Members, A: Allocator + Clone> Reader<'_, Link<R, T, One>, A> {
  /// It is there, and meets that condition.
  pub fn is(&mut self, of: &Presence<impl FilterInput<Of = T>>) {
    if let Some(of) = self.there(of, Ask::Is) {
      if of.is_absent() {
        self.reading.absent();
      } else {
        self.open_is(|r| of.read(r));
      }
    }
  }

  /// [`is`](Self::is), piece by piece.
  pub fn open_is<U>(&mut self, read: impl FnOnce(&mut Reader<'_, T, A>) -> U) -> Option<U> {
    self.inside((Quant::Is, false), Sort::Row, read)
  }

  /// Whether it is there, and may be seen.
  pub fn is_found(&mut self, v: &Presence<bool>) {
    self.found(v, Ask::IsFound)
  }
}

impl<At, A: Allocator + Clone> Reader<'_, At, A> {
  /// A condition on what a collection or a relation has.
  fn inside<One, T>(
    &mut self,
    how: (Quant, bool),
    sort: Sort,
    read: impl FnOnce(&mut Reader<'_, One, A>) -> T,
  ) -> Option<T> {
    let ask = match how {
      (Quant::Any, false) => Ask::Any,
      (Quant::All, false) => Ask::All,
      (Quant::Any, true) => Ask::None,
      _ => Ask::Is,
    };
    let one = On::new(Steps::NONE, sort).under(ask);
    self.reading.each(self.on.at, how, one, read)
  }

  /// `isEmpty`, or `isFound`: whether there is one at all.
  fn found(&mut self, v: &Presence<bool>, ask: Ask) {
    let (empty, at) = (matches!(ask, Ask::IsEmpty), self.on.at);
    if let Some(v) = self.there(v, ask) {
      self.reading.go(|r| {
        r.opened(|made| {
          let from = made.nodes.len();
          if empty {
            made.one(from)?;
            made.through(from, at, Quant::Any)?
          } else {
            made.found(at)?
          }
          if *v == empty { made.not(from) } else { Ok(()) }
        })
      })
    }
  }
}
