//! Which input belongs to a type.
use super::*;
use crate::{
  Borrows, Composite, Entity, Field, FilterInput, List, Members, Nullable, Scalar, SortKey, Whole,
  ops::Ops, sealed::Sealed,
};

/// The input for a field of that type: `InputFor<Option<String>>` is `TextualOrNull<String>`.
///
/// It follows from what the field is, however that is kept: `Option<Rc<str>>` has the same input.
/// Of a composite it is the filter that its [`Filterable`] names. A field that takes words says them
/// as a [`Shape`](crate::Shape) instead, and there is no name for its input.
///
/// A scalar that does not [`Borrows`](crate::Borrows) its own value (such as a generic newtype with
/// `#[cribble(borrows = inner)]`) has no `InputFor`: write the input over the borrowed type instead,
/// for instance `Ordered<i64>` for a `Tagged<i64>`.
///
/// ```
/// use cribble::{
///   InputFor,
///   input::{Ordered, Presence},
/// };
///
/// #[derive(Default)]
/// struct IssueFilter {
///   number: Presence<InputFor<i64>>,
///   title: Presence<InputFor<Option<String>>>,
///   tags: Presence<InputFor<Vec<String>>>,
/// }
///
/// let small = IssueFilter {
///   number: Presence::Value(Ordered::default().with_lt(100)),
///   ..IssueFilter::default()
/// };
/// assert!(small.title.is_absent() && small.tags.is_absent());
/// ```
pub type InputFor<F, A = Global> = <<F as Field>::Shape as Asked<A>>::Input;

/// An entity or a composite whose filter has a name: what a client may ask of it.
///
/// Code over any entity takes the filter by it, and so does [`InputFor`] for a composite's. It is one
/// of them and not the only one: [`Gate::read`](crate::Gate::read) takes any filter that asks about
/// the entity, a larger one for administrators too, and a field any filter of its composite.
///
/// ```
/// use cribble::{Entity, Filter, Filterable, Gate, SortKey, Sortable};
///
/// fn wanted<E: Filterable + Sortable>(gate: &Gate<'_>, filter: &E::Filter, by: Vec<E::Order>) {
///   let request = gate.read(filter).order(by);
///   # let _: cribble::Request<E> = request;
/// }
/// ```
#[diagnostic::on_unimplemented(
  message = "nobody says what a client may ask of `{Self}`",
  label = "it has no filter",
  note = "`impl Filterable for Issue {{ type Filter = IssueFilter; }}` names it"
)]
pub trait Filterable<A: Allocator = Global>: Members {
  /// What a client sends, in that memory.
  type Filter: FilterInput<Of = Self>;
}

/// An entity whose rows a client may sort: what it sends becomes a [`SortKey`].
///
/// The key is the service's own. It says what may be sorted by, and the direction and the place of
/// the nulls for a client that leaves them out; [`SortKey::sorted`] puts on it what the client says.
/// Another order of the entity needs no name here: [`Request::order`](crate::Request::order) takes
/// whatever becomes a key.
///
/// ```
/// use cribble::{
///   Path, SortKey, Sortable,
///   input::{Direction, Nulls, Presence},
///   path::Maybe,
/// };
/// # struct Issue;
/// # impl cribble::Row for Issue {
/// #   type Of = Self;
/// #   fn cell(&self, _: u16) -> cribble::Cell<'_> { cribble::Cell::Null }
/// #   fn each(&self, _: u16, _: &mut dyn FnMut(cribble::Cell<'_>) -> bool) -> Option<bool> { None }
/// # }
/// # impl cribble::Members for Issue {
/// #   type Guarding = cribble::guard::Ready;
/// #   const PARTS: cribble::Parts =
/// #     cribble::Parts::new("Issue", &[Issue::NO.named("no"), Issue::DUE.named("due")], &[]);
/// # }
/// # impl cribble::Entity for Issue {
/// #   type Key = i64;
/// #   type KeyPaths = (Path<Issue, i64>,);
/// #   const KEY: Self::KeyPaths = (Issue::NO,);
/// # }
///
/// impl Issue {
///   const NO: Path<Issue, i64> = Path::new(0);
///   const DUE: Path<Issue, i64, Maybe> = Path::new(1);
/// }
///
/// enum IssueField {
///   No,
///   Due,
/// }
///
/// struct IssueOrder {
///   field: IssueField,
///   direction: Presence<Direction>,
///   nulls: Presence<Nulls>,
/// }
///
/// impl From<IssueOrder> for SortKey<Issue> {
///   fn from(by: IssueOrder) -> Self {
///     let key = match by.field {
///       // the newest first
///       IssueField::No => Issue::NO.desc(),
///       // and an issue without a date behind all the others
///       IssueField::Due => Issue::DUE.asc().nulls_last(),
///     };
///     key.sorted(by.direction, by.nulls)
///   }
/// }
///
/// impl Sortable for Issue {
///   type Order = IssueOrder;
/// }
/// ```
#[diagnostic::on_unimplemented(
  message = "nobody says how a client may sort `{Self}`",
  label = "it has no order",
  note = "`impl Sortable for Issue {{ type Order = IssueOrder; }}` names it"
)]
pub trait Sortable: Entity {
  /// One key of the order that a client sends.
  type Order: Into<SortKey<Self>>;
}

/// The input that belongs to a set of operators.
#[diagnostic::on_unimplemented(
  message = "a client can ask nothing of a type with these operators",
  label = "no input belongs to it",
  note = "leave the member out of the filter"
)]
pub trait Takes: Sealed {
  type Input<T, A: Allocator>;
  type OrNull<T, A: Allocator>;
}

macro_rules! takes {
  ($([$($o:ident)?] $eq:tt $ord:tt $text:tt $bits:tt $regex:tt: $n:ident $twin:ident;)*) => { $(
    impl$(<const $o: bool>)? Takes for Ops<$eq, $ord, $text, $bits, $regex> {
      type Input<T, A: Allocator> = $n<T, A>;
      type OrNull<T, A: Allocator> = $twin<T, A>;
    }
  )* };
}

takes! {
  [] true false false false false: Equal EqualOrNull;
  [] true true false false false: Ordered OrderedOrNull;
  [] true true true false false: Textual TextualOrNull;
  [] true true true false true: Matching MatchingOrNull;
  [O] true O false true false: Flags FlagsOrNull;
}

/// The input that belongs to a shape, and its twin.
#[diagnostic::on_unimplemented(
  message = "no input belongs to `{Self}`",
  label = "a client can ask nothing of this",
  note = "a composite has one if `impl Filterable for ..` names it",
  note = "a collection has one if its elements are scalars or composites"
)]
pub trait Asked<A: Allocator> {
  type Input;
  type OrNull;
}

/// The input of a collection with such elements, and its twin. `F` is the input of one element.
#[diagnostic::on_unimplemented(
  message = "no input belongs to a collection of `{Self}`",
  label = "a client can ask nothing of this",
  note = "a composite has one if `impl Filterable for ..` names it",
  note = "a collection has one if its elements are scalars or composites"
)]
pub trait Element<A: Allocator>: Asked<A> {
  type Many<F>;
  type ManyOrNull<F>;
}

impl<K: Scalar<Ops: Takes>, A: Allocator> Asked<A> for K
where
  K: Borrows<<K as Scalar>::Value>,
{
  type Input = <K::Ops as Takes>::Input<K::Value, A>;
  type OrNull = <K::Ops as Takes>::OrNull<K::Value, A>;
}

impl<K: Scalar<Ops: Takes>, A: Allocator> Element<A> for K
where
  K: Borrows<<K as Scalar>::Value>,
{
  type Many<F> = Items<K::Value, F, A>;
  type ManyOrNull<F> = ItemsOrNull<K::Value, F, A>;
}

/// Its filter asks for null itself.
impl<C: Composite + Filterable<A>, A: Allocator> Asked<A> for Whole<C> {
  type Input = C::Filter;
  type OrNull = C::Filter;
}

impl<C: Composite + Filterable<A>, A: Allocator> Element<A> for Whole<C> {
  type Many<F> = Each<F, A>;
  type ManyOrNull<F> = EachOrNull<F, A>;
}

impl<S: Asked<A>, A: Allocator> Asked<A> for Nullable<S> {
  type Input = S::OrNull;
  type OrNull = S::OrNull;
}

impl<S: Element<A>, A: Allocator> Element<A> for Nullable<S> {
  type Many<F> = S::Many<F>;
  type ManyOrNull<F> = S::ManyOrNull<F>;
}

impl<S: Element<A>, O, A: Allocator> Asked<A> for List<S, O> {
  type Input = S::Many<S::Input>;
  type OrNull = S::ManyOrNull<S::Input>;
}
