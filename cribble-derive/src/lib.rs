//! The derives of cribble. `cribble` hands them on with its feature `derive`, and its documentation
//! is where they are read.
#![doc(
  html_logo_url = "https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo.webp",
  html_favicon_url = "https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo_72x72.png"
)]
#![deny(missing_docs)]

use proc_macro::TokenStream;
use syn::{DeriveInput, parse_macro_input};

type Items = syn::Result<proc_macro2::TokenStream>;

fn items(input: TokenStream, of: fn(&DeriveInput) -> Items) -> TokenStream {
  let input = parse_macro_input!(input as DeriveInput);
  of(&input)
    .unwrap_or_else(|why| why.to_compile_error())
    .into()
}

/// Makes a type a scalar: an enum, a type over one other, or a set of flags.
///
/// ```
/// use cribble::{Path, Scalar};
///
/// /// Stored by name: `todo`, `done`.
/// #[derive(Clone, Copy, PartialEq, Scalar)]
/// enum State {
///   Todo,
///   #[cribble(name = "done", was = "closed")]
///   Finished,
/// }
///
/// /// Whatever an `i64` is, and no other id.
/// #[derive(Clone, Copy, PartialEq, Scalar)]
/// struct UserId(i64);
///
/// /// `Rights::READ` and `Rights::WRITE` are its constants.
/// #[derive(Clone, Copy, PartialEq, Scalar)]
/// #[cribble(flags(READ = 1, WRITE = 2))]
/// struct Rights(u32);
///
/// struct User;
///
/// impl User {
///   const ID: Path<User, UserId> = Path::new(0);
///   const RIGHTS: Path<User, Rights> = Path::new(1);
/// }
///
/// let writers = User::ID.ne(UserId(7)).and(User::RIGHTS.has_all(Rights::WRITE));
/// ```
///
/// # The words
///
/// They stand in `#[cribble(..)]`, several in one or in several.
///
/// | Word | Stands on | Says |
/// |---|---|---|
/// | `name = "state"` | an enum | what a schema calls it; its own name otherwise |
/// | `name = "todo"` | a variant | what is stored for it; its own name in snake case otherwise |
/// | `was = "open"` | an enum, a variant | a name that it had before, and that no other has or had; once for each |
/// | `number = 1` | a variant | its number |
/// | `store = name`, `store = number` | an enum | what a column holds; the name, if nothing is said and there is neither a number nor a catch-all |
/// | `unknown` | a variant with one value | the catch-all, which holds what the enum does not know |
/// | `flags(READ = 1, WRITE = 2)` | a type over an integer, without another field | the bits that it may have |
/// | `as = Codec` | the field of a type over one other | the type that speaks for a foreign one |
/// | `bytes` | the same field | it is one value of bytes, and no list of numbers |
/// | `skip` | another field | no part of the value; `Default` fills it |
/// | `borrows = inner` | a type over one other | what is borrowed for the inside is borrowed for it |
/// | `all_bits` | a type over a `u64` | its values use all 64 bits, as a hash does: a table keeps it where each has room, and not in an integer with a sign |
/// | `ops = equal` | an enum, a type over one other | what may be asked: `opaque` nothing, `equal`, `ordered`, or `textual` for a text |
/// | `allocator = A` | a type with that parameter | a value is made in the memory of `A`; the type of the inner value does not depend on `A` otherwise |
/// | `crate = path` | any | where cribble is, if a crate hands it on under another name |
///
/// # An enum
///
/// - **A variant is stored in snake case** where it says no name: `InReview` is `in_review`, and
///   `HTTPError` is `http_error`.
/// - **A number is said, and never taken from the discriminant.** Whoever orders the variants anew
///   would change what is stored.
/// - **It is compared by equality** unless it says `ops = ordered`: the order is the one of what is
///   stored, so that of the names or of the numbers.
/// - **With a catch-all, or with numbers,** it says `store = ..`, since the choice cannot be changed
///   later without touching rows. The catch-all holds a `u32` for a number, and a `String` or
///   packvec's `Utf8Bytes` for a name. Numbers beside `store = name` stand in the metadata alone.
/// - **A client may write a name in any ASCII case,** so no two differ in case alone. With a catch-all
///   and `store = name` it is read as it is written: there `Done` is another name than `done`.
///
/// # A type over one other
///
/// - **It has the operators of its inside,** or fewer, if `ops` says so. More does not compile: of
///   a type with a parameter the compiler says so where a row holds it.
/// - **Over a parameter it says the bound itself:** `struct Tagged<T: Scalar<Value = T>>(T)`.
/// - **A value from a row or a client is made without a constructor.** A type whose values follow a rule,
///   in lower case, never empty, implements [`Scalar`] and [`LiftIn`] by hand, and its `lift_in` holds
///   the rule.
/// - **`borrows = inner` says that every value of the inside is one of its own.** Of a type with a rule
///   that is not so, and an operand that breaks the rule finds nothing, in silence.
/// - **Its own values are borrowed too, and so a client may send them.** The one exception is a type
///   over a parameter `T`, or over a type that a trait names for one, that says `borrows = inner`: it
///   borrows what its inside does, and itself it does not.
///
/// [`Scalar`]: https://docs.rs/cribble/latest/cribble/trait.Scalar.html
/// [`Sortable`]: https://docs.rs/cribble/latest/cribble/trait.Sortable.html
/// [`LiftIn`]: https://docs.rs/cribble/latest/cribble/trait.LiftIn.html
#[proc_macro_derive(Scalar, attributes(cribble))]
pub fn scalar(input: TokenStream) -> TokenStream {
  items(input, cribble_codegen::derive_scalar)
}

/// Makes a type an entity: its values are rows, each with a key.
///
/// ```
/// use cribble::{Entity, Filter, List, Meta};
///
/// #[derive(Entity)]
/// #[cribble(unguarded)]
/// struct Project {
///   #[cribble(key)]
///   id: i64,
///   name: String,
/// }
///
/// #[derive(Entity)]
/// #[cribble(unguarded, key(project_id, no))]
/// #[cribble(ref(parent = Issue, by(project_id, parent_no)), backref(parts = Issue::PARENT))]
/// struct Issue {
///   #[cribble(ref(project = Project))]
///   project_id: i64,
///   no: i64,
///   parent_no: Option<i64>,
///   /// What it is about.
///   #[cribble(max = 200)]
///   title: String,
///   #[cribble(list(bytes))]
///   hashes: Vec<[u8; 32]>,
///   #[cribble(skip)]
///   is_open_in_an_editor: bool,
/// }
///
/// let of_ada = Issue::PROJECT.is(Project::NAME.eq("ada".into()));
/// let whole: Filter<Issue> = Issue::TITLE.contains("wing").and(of_ada).and(Issue::PARTS.is_empty());
/// assert_eq!(Meta::of::<Issue>().members()[3].name(), "title");
/// ```
///
/// It writes a constant for each member, `Issue::TITLE`, a [`Path`] that starts with the field's own
/// documentation, and one for each relation, `Issue::PROJECT`, a [`Link`]. They are as visible as the
/// type is, whatever its fields are. Beside them stand [`Entity`], [`Members`] and [`Row`], and a
/// line that has the compiler check all of it.
///
/// # On the type
///
/// | Word | Says |
/// |---|---|
/// | `guarded` or `unguarded` | its rows need a guard, which [`Guarded`] makes, or they need none; one of the two is said |
/// | `key(project_id, no)` | its key, if that is several members, in this order |
/// | `unique(project_id, title)` | at most one row has these values together; once for each such set |
/// | `ref(parent = Issue, by(project_id, parent_no))` | a reference: these members hold the whole key of an `Issue`, in the key's order |
/// | `backref(parts = Issue::PARENT)` | that reference, read backward, from one row to many |
/// | `backref(desk = Desk::OWNER, one)` | the same to one row at most: the reference is `unique` there, or is the whole key. `backref(one(desk = Desk::OWNER))` says it too |
/// | `backref(parts = Issue, by(IssueFields::PARENT))` | the same, where the reference does not stand on its own type |
/// | `join(beside = Comment, on(project_id = project_id))` | rows whose members are equal, mine and theirs; with `one` before or behind `on`, to one row at most |
/// | `join(beside = Comment, on(project_id = CommentFields::PROJECT_ID))` | the same, where the other type's constants do not stand on it |
/// | `closed` | whatever does not say `open` is restricted |
/// | `name = "Issue"` | what a schema calls it; its own name otherwise |
/// | `was = "Ticket"` | a name that it had before, and has no more; once for each |
/// | `revision = 2` | raised when the meaning of a member changes and no name does: it ends the page tokens from before |
/// | `fields` | the constants stand on a type of their own, `IssueFields` |
/// | `filter = IssueFilter` | implements [`Filterable`] for every memory; `filter = PlaceFilter<_>` puts the memory in place of `_` (the placeholder stands in the type itself, not in a macro) |
/// | `order = IssueOrder` | implements [`Sortable`] for the entity |
/// | `allocator = A` | the parameter that names the memory of its values; the types of the members do not depend on `A` otherwise |
/// | `crate = path` | where cribble is, if a crate hands it on under another name |
///
/// `open` or `restricted`, as the last word of a relation, says for the policy what the word says on
/// a member.
///
/// # On a member
///
/// | Word | Says |
/// |---|---|
/// | `key` | it is the whole key |
/// | `unique` | at most one row has its value |
/// | `ref(project = Project)` | a reference: it holds the key of a `Project`, or is a list of such keys |
/// | `open`, `restricted` | everybody may ask for it, or whoever the policy lets |
/// | `name = "title"`, `was = "subject"` | what a schema and a table call it, the field's name otherwise; a name that it had before, and that no other member or relation has or had |
/// | `max = 200` | the most bytes of a value |
/// | `all_bits` | the values of a `u64` use all 64 bits, as a hash does: a table keeps it where each has room, and not in an integer with a sign. A key and what refers to it say it alike, for which a type over the `u64` is the shorter way |
/// | `nulls = first`, `nulls = last` | where its nulls sort |
/// | `client_nulls` | a client may say where its nulls sort |
/// | `derived(price, quantity)` | its value follows from those, and is stored all the same |
/// | `skip` | it is no member: it is never asked for and never read, and `Default` fills it |
///
/// # What a field is
///
/// [`Field`] says which types speak for themselves: scalars, composites, and an `Option`, a list, a set
/// or a pointer of one. For a foreign type one word stands for each layer, from the outside in:
///
/// | Word | Stands for |
/// |---|---|
/// | `as = Codec` | a value, read by the type `Codec`, which is a [`Scalar`] of it; `Whole<Money>` for a composite that is written by hand |
/// | `bytes` | bytes as one value: a `Vec<u8>`, an array |
/// | `nullable(..)` | an `Option` |
/// | `list(..)` | a list: a `Vec`, a slice in a box, an array |
/// | `set(..)` | a set |
///
/// So an `Option<Vec<uuid::Uuid>>` is written `nullable(list(as = codec::Uuid))`. A pointer takes no word.
/// A map and a list of lists have no operators, and `skip` leaves them out. In a constant block of a
/// field type, `Self` always names the outer type.
///
/// [`Entity`]: https://docs.rs/cribble/latest/cribble/trait.Entity.html
/// [`Field`]: https://docs.rs/cribble/latest/cribble/trait.Field.html
/// [`Filterable`]: https://docs.rs/cribble/latest/cribble/trait.Filterable.html
/// [`Guarded`]: https://docs.rs/cribble/latest/cribble/trait.Guarded.html
/// [`Link`]: https://docs.rs/cribble/latest/cribble/struct.Link.html
/// [`Members`]: https://docs.rs/cribble/latest/cribble/trait.Members.html
/// [`Path`]: https://docs.rs/cribble/latest/cribble/struct.Path.html
/// [`Row`]: https://docs.rs/cribble/latest/cribble/trait.Row.html
/// [`Scalar`]: https://docs.rs/cribble/latest/cribble/trait.Scalar.html
/// [`Sortable`]: https://docs.rs/cribble/latest/cribble/trait.Sortable.html
#[proc_macro_derive(Entity, attributes(cribble))]
pub fn entity(input: TokenStream) -> TokenStream {
  items(input, cribble_codegen::derive_entity)
}

/// Makes a type a composite: a value with members, which a row holds.
///
/// ```
/// use cribble::{Composite, Entity, Filter};
///
/// #[derive(Composite)]
/// #[cribble(ops = equal)]
/// struct Money {
///   amount: i64,
///   currency: String,
/// }
///
/// #[derive(Entity)]
/// #[cribble(unguarded)]
/// struct Order {
///   #[cribble(key)]
///   id: i64,
///   total: Option<Money>,
/// }
///
/// let dear: Filter<Order> = Order::TOTAL.then(Money::AMOUNT).gt(100);
/// ```
///
/// It writes what [`Entity`](macro@Entity) writes, but for the key, and [`Field`], by which a row holds
/// the type, an `Option`, a list or a `Box` of it. The words on a member are the same, without `key`
/// and `unique`.
///
/// # On the type
///
/// | Word | Says |
/// |---|---|
/// | `ops = equal`, `ops = ordered` | it is compared as a whole, member by member; `opaque`, which is nothing, otherwise |
/// | `range(start, end)` | it is a stretch between these two members, the end left out |
/// | `context = Viewer` | what the guards are made from of the entities that its references lead to |
/// | `filter = MoneyFilter` | implements [`Filterable`] for every memory; `filter = MoneyFilter<_>` puts the memory in place of `_` (the placeholder stands in the type itself, not in a macro) |
/// | `ref(..)`, `join(..)`, `closed`, `name`, `was`, `fields`, `allocator`, `crate` | what they say on an entity |
///
/// [`Field`]: https://docs.rs/cribble/latest/cribble/trait.Field.html
/// [`Filterable`]: https://docs.rs/cribble/latest/cribble/trait.Filterable.html
#[proc_macro_derive(Composite, attributes(cribble))]
pub fn composite(input: TokenStream) -> TokenStream {
  items(input, cribble_codegen::derive_composite)
}

/// Implements [`FilterInput`] for a struct whose fields hold what a client may ask of an entity or
/// a composite.
///
/// ```
/// use cribble::{
///   Entity, FilterInput, Gate, Settings,
///   input::{Ordered, Presence, TextualOrNull},
///   read::Reader,
/// };
/// use std::alloc::Allocator;
///
/// #[derive(Entity)]
/// #[cribble(unguarded, filter = IssueFilter)]
/// struct Issue {
///   #[cribble(key)]
///   no: i64,
///   title: Option<String>,
/// }
///
/// fn read_overdue<A: Allocator + Clone>(
///   flag: &Presence<bool>,
///   r: &mut Reader<'_, Issue, A>,
/// ) {
///   if let Presence::Value(true) = flag {
///     r.filter(|alloc| Issue::NO.within(alloc).lt(0));
///   }
/// }
///
/// #[derive(Default, FilterInput)]
/// #[cribble(of = Issue)]
/// struct IssueFilter {
///   and: Presence<Vec<IssueFilter>>,
///   or: Presence<Vec<IssueFilter>>,
///   not: Presence<Box<IssueFilter>>,
///   no: Presence<Ordered<i64>>,
///   title: Presence<TextualOrNull<String>>,
///   #[cribble(with = read_overdue)]
///   overdue: Presence<bool>,
/// }
///
/// let settings = Settings::new();
/// let filter = IssueFilter {
///   no: Ordered::default().with_gt(1).into(),
///   ..IssueFilter::default()
/// };
/// let query = Gate::untrusted(&settings)
///   .check(Gate::untrusted(&settings).read(&filter))
///   .unwrap();
/// assert!(query.matcher().unwrap().matches(&Issue { no: 2, title: None }));
/// ```
///
/// It writes [`FilterInput::read`] and nothing more: no struct, no accessor and no serde.
/// `is_absent` is not written: a filter that is present with no field set has no condition and
/// holds for every row, which matters in an `or` where `or: [{}]` holds for every row and only
/// `Presence::Absent` says that there is none.
///
/// # On the struct
///
/// | Word | Says |
/// |---|---|
/// | `of = Issue` | the entity or composite that this filter asks about (required) |
/// | `fields = IssueFields` | the type that holds the constants, where they do not stand on `of`; `Of` stays `Issue` |
/// | `allocator = A` | the parameter that names the memory of this filter's own values |
/// | `crate = path` | where cribble is, if a crate hands it on under another name |
///
/// # On a field
///
/// Each field becomes one call on [`Reader`], in field order. At most one of `at`, `with` and
/// `skip` may stand on a field. A field switched off by `#[cfg(..)]` takes its call with it.
///
/// | Field or word | Calls |
/// |---|---|
/// | `and`, `or`, `not` | `r.and(&self.and)` and so on |
/// | `eq`, `ne`, `is_in`, `not_in`, `is_null`, `differs_from`, `overlaps`, `encloses`, `enclosed_by` | the composite's own whole-value and range operators on `Reader`. On an entity's filter the compiler refuses these without naming the way out: a member of such a name takes `#[cribble(at = Issue::EQ)]` |
/// | any other field | `r.member(<Of>::<CONSTANT>, &self.<field>)`, where `<CONSTANT>` is the field's name in uppercase snake case without `r#` |
/// | `at = <path>` | `r.member(<path>, &self.<field>)`, whatever the field is called, including for any name above |
/// | `with = <path>` | `<path>(&self.<field>, r)`, for a condition of the filter's own; it holds at every depth |
/// | `skip` | no call, at any depth |
///
/// With `skip`, the service reads the field by itself; it can do so in the outermost filter alone,
/// so a skipped field inside an `and`, an `or` or a `not` is lost, and an `or` with such a filter
/// holds for every row; and cribble does not tell the client that it was ignored. Whoever needs the
/// field inside a group takes `with`.
///
/// [`FilterInput`]: https://docs.rs/cribble/latest/cribble/trait.FilterInput.html
/// [`FilterInput::read`]: https://docs.rs/cribble/latest/cribble/trait.FilterInput.html#tymethod.read
/// [`Reader`]: https://docs.rs/cribble/latest/cribble/read/struct.Reader.html
#[proc_macro_derive(FilterInput, attributes(cribble))]
pub fn filter_input(input: TokenStream) -> TokenStream {
  items(input, cribble_codegen::derive_filter_input)
}

/// Implements `From<Self> for` [`SortKey`] for a client's order enum or order struct.
///
/// ```
/// use cribble::{
///   Entity, Gate, OrderInput, Request, Settings,
///   input::{Direction, Nulls, Presence},
/// };
///
/// #[derive(Entity)]
/// #[cribble(unguarded, order = IssueOrder)]
/// struct Issue {
///   #[cribble(key)]
///   no: i64,
///   #[cribble(client_nulls)]
///   due: Option<i64>,
/// }
///
/// #[derive(OrderInput)]
/// #[cribble(of = Issue)]
/// enum IssueField {
///   #[cribble(desc)]
///   No,
///   #[cribble(nulls = last)]
///   Due,
/// }
///
/// #[derive(OrderInput)]
/// #[cribble(of = Issue)]
/// struct IssueOrder {
///   field: IssueField,
///   direction: Presence<Direction>,
///   nulls: Presence<Nulls>,
/// }
///
/// let settings = Settings::new();
/// let by = vec![IssueOrder {
///   field: IssueField::Due,
///   direction: Presence::Absent,
///   nulls: Presence::Absent,
/// }];
/// let request = Request::<Issue>::list().order(by);
/// let checked = Gate::untrusted(&settings).check(request).unwrap();
/// let mut rows = [
///   Issue { no: 1, due: None },
///   Issue { no: 2, due: Some(10) },
///   Issue { no: 3, due: Some(5) },
/// ];
/// let matcher = checked.matcher().unwrap();
/// rows.sort_by(|a, b| matcher.compare(a, b));
/// assert_eq!(rows.map(|r| r.no), [3, 2, 1]);
/// ```
///
/// # On an enum of variants without data
///
/// It writes `From<Self> for SortKey<Of>` as one `match`, turning each variant into `<Of>::<CONSTANT>`
/// (or `<path>` with `at`). A variant switched off by `#[cfg(..)]` takes its arm with it.
///
/// | Word | Stands on | Says |
/// |---|---|---|
/// | `of = Issue` | the enum | the entity that it sorts (required) |
/// | `fields = IssueFields` | the enum | the type that holds the constants, where they do not stand on `of` |
/// | `crate = path` | the enum | where cribble is, if a crate hands it on under another name |
/// | `at = <path>` | a variant | the path to sort by, instead of `<Of>::<CONSTANT>` |
/// | `desc` | a variant | largest first when the client says no direction (default is ascending) |
/// | `nulls = first`, `nulls = last` | a variant | where nulls sort when the client says nothing; this is the service's own word and is not refused when the member does not allow `client_nulls` |
///
/// # On a struct
///
/// It writes `From<Self> for SortKey<Of>` as `SortKey::from(self.field).sorted(self.direction, self.nulls)`
/// by value (`Copy` is not required). `direction` and `nulls` are optional fields on the struct and
/// default to `Presence::Absent` when omitted. Any other field is an error unless marked
/// `#[cribble(skip)]`. `direction` and `nulls` take [`Presence`] (a bare `Direction` or `Nulls`
/// does not compile, because a missing value and a `null` are distinct on the wire).
///
/// | Word | Stands on | Says |
/// |---|---|---|
/// | `of = Issue` | the struct | the entity that it sorts (required) |
/// | `crate = path` | the struct | where cribble is, if a crate hands it on under another name |
/// | `skip` | a field | leaves a field other than `field`, `direction` or `nulls` out |
///
/// [`Presence`]: https://docs.rs/cribble/latest/cribble/input/enum.Presence.html
/// [`SortKey`]: https://docs.rs/cribble/latest/cribble/struct.SortKey.html
#[proc_macro_derive(OrderInput, attributes(cribble))]
pub fn order_input(input: TokenStream) -> TokenStream {
  items(input, cribble_codegen::derive_order_input)
}
