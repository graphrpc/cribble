//! What is asked of an entity: which rows, in which order, and how many.
use crate::{
  Ask, Cell, Entity, FieldPath, Filter, KeyPaths, Limit, Link, MemberMeta, Members, Meta,
  OutOfMemory, Path, Rejection, Row, Scalar, Steps, Take, ValueRef,
  filter::{Made, Over, cap, counted, measured},
  input::{Direction, Nulls, Presence},
  memory::{Room, copied},
  meta::leaves,
  operand::Operand,
  ops::HasOrd,
  path::{Far, marked},
  reach::{Reach, member},
  rejection::{NullRejection, UnstorableRejection},
};
use core::{cmp::Ordering, fmt, marker::PhantomData};
use cribble_model::NullPlace;
use packvec::Utf8BytesMut;
use std::{
  alloc::{Allocator, Global},
  vec::Vec,
};
use vitrina::View;

#[cfg(test)]
mod tests;

/// A sort key without its entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy, get(const))]
pub struct RawSortKey {
  /// The member.
  at: Steps,
  /// Whether the largest value is first.
  #[view(get(rename = is_descending))]
  descending: bool,
  /// Where the nulls go, if the key says so.
  nulls: Option<NullPlace>,
  /// What a client wrote of it, where that may have to be refused.
  #[view(get(vis = pub(crate)))]
  sent: Option<Sent>,
}

/// What a client wrote of a sort key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, View)]
#[view(view = copy)]
pub(crate) enum Sent {
  /// A null.
  Null,
  /// Where the nulls go.
  Place,
}

/// A member to sort by, and how: [`Path::asc`] and [`Path::desc`] make it.
#[derive(View)]
#[view(view = none)]
pub struct SortKey<E> {
  /// The key without its entity.
  #[view(get(const))]
  raw: RawSortKey,
  #[view(skip(get))]
  of: PhantomData<fn() -> E>,
}

marked!(SortKey<E> raw);

impl<E> SortKey<E> {
  const fn new(at: Steps, descending: bool) -> Self {
    Self {
      raw: RawSortKey {
        at,
        descending,
        nulls: None,
        sent: None,
      },
      of: PhantomData,
    }
  }

  /// Nulls first, whatever the direction. A member that is never null has none.
  ///
  /// It is the service's own word, and holds behind a client's gate too. What a client says of its
  /// nulls goes through [`sorted`](Self::sorted), which is refused where the member does not allow it.
  #[must_use]
  pub const fn nulls_first(mut self) -> Self {
    self.raw.nulls = Some(NullPlace::First);
    self
  }

  /// Nulls last, whatever the direction. A member that is never null has none.
  ///
  /// It is the service's own word, as [`nulls_first`](Self::nulls_first) is.
  #[must_use]
  pub const fn nulls_last(mut self) -> Self {
    self.raw.nulls = Some(NullPlace::Last);
    self
  }

  /// As a client says, and where it says nothing as the key has it:
  /// `Issue::OPENED.desc().sorted(by.direction, by.nulls)` is the newest first, unless the client
  /// asks for the oldest.
  ///
  /// Where the order is checked, a null is refused, and so is a place for the nulls of a member that
  /// does not leave it to clients.
  #[must_use]
  pub const fn sorted(mut self, direction: Presence<Direction>, nulls: Presence<Nulls>) -> Self {
    if let Presence::Value(way) = direction {
      self.raw.descending = matches!(way, Direction::Desc);
    }
    if let Presence::Value(place) = nulls {
      self.raw.nulls = Some(match place {
        Nulls::First => NullPlace::First,
        Nulls::Last => NullPlace::Last,
      });
    }
    self.raw.sent = match (self.raw.sent, direction, nulls) {
      (Some(Sent::Null), ..) | (_, Presence::Null, _) | (.., Presence::Null) => Some(Sent::Null),
      (.., Presence::Value(_)) => Some(Sent::Place),
      (sent, ..) => sent,
    };
    self
  }
}

impl<R, K: Scalar, N> Path<R, K, N> {
  /// Sorted by it, the smallest first.
  pub const fn asc(self) -> SortKey<R>
  where
    K::Ops: HasOrd,
  {
    SortKey::new(self.at(), false)
  }

  /// Sorted by it, the largest first.
  pub const fn desc(self) -> SortKey<R>
  where
    K::Ops: HasOrd,
  {
    SortKey::new(self.at(), true)
  }
}

/// A member of a row that a reference names, read with the row that holds the reference.
pub struct Wanted<E> {
  at: Steps,
  of: PhantomData<fn() -> E>,
}

marked!(Wanted<E> at);

/// A member of the row itself needs no such word, and so has none.
impl<E, K> From<Path<E, K, Far>> for Wanted<E> {
  fn from(path: Path<E, K, Far>) -> Self {
    Self {
      at: path.at(),
      of: PhantomData,
    }
  }
}

/// Rows that are asked for by name: members that are compared as one value, and that value for each
/// row, in the order in which they were named. It is whole: one that could not be made is an error,
/// and never a shorter one.
#[derive(Clone, View)]
#[view(view = none)]
pub struct KeyList<A: Allocator = Global> {
  /// The members. A composite stands here by its own.
  members: Vec<Steps, A>,
  #[view(
    get(
      rename = is_empty,
      type = bool,
      fn = Vec::is_empty,
      doc = "Whether nothing is asked for.",
    ),
    get(
      name = values,
      type = &[Operand<A>],
      fn = Vec::as_slice,
      vis = pub(crate),
      doc = "Every part of every value.",
    ),
  )]
  values: Vec<Operand<A>, A>,
  /// How many bytes the values have.
  #[view(get(const, vis = pub(crate)))]
  bytes: usize,
}

impl<A: Allocator> KeyList<A> {
  /// How many values there are. One that is named twice counts twice.
  pub fn len(&self) -> usize {
    self.values.len() / self.parts()
  }

  /// The value at that place: a part for each member.
  pub fn get(&self, i: usize) -> Option<impl Iterator<Item = ValueRef<'_>>> {
    let value = self.values.chunks_exact(self.parts()).nth(i)?;
    Some(value.iter().map(Operand::get))
  }

  fn parts(&self) -> usize {
    self.members.len().max(1)
  }

  /// The value at that place, which is one of them.
  pub(crate) fn key(&self, i: u32) -> &[Operand<A>] {
    &self.values[i as usize * self.parts()..][..self.parts()]
  }

  /// The memory in which it lies.
  pub(crate) fn alloc(&self) -> A
  where
    A: Clone,
  {
    self.values.allocator().clone()
  }
}

impl<A: Allocator> fmt::Debug for KeyList<A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_struct("KeyList")
      .field("members", &self.members)
      .field("len", &self.len())
      .finish()
  }
}

impl<A: Allocator + Clone> KeyList<A> {
  /// No value yet, for these members of that type; a whole composite is asked for by its own.
  fn new(
    of: &'static Meta,
    members: impl IntoIterator<Item = Steps>,
    alloc: A,
  ) -> Result<Self, Rejection> {
    let mut out = Vec::new_in(alloc.clone());
    for at in members {
      let Some(inside) = member(of, at).and_then(|m| m.inside()) else {
        out.give(at)?;
        continue;
      };
      let mut given = Ok(());
      let fits = leaves(inside, at, &mut |at, m| {
        if m.inside().is_none() && given.is_ok() {
          given = out.give(at)
        }
        true
      });
      if !fits {
        return Err(Rejection::over(Limit::Steps));
      }
      given?
    }
    Ok(Self {
      members: out,
      values: Vec::new_in(alloc),
      bytes: 0,
    })
  }

  /// The keys to which a relation leads from these rows: each once, and none that has a null in it.
  pub(crate) fn behind<'a>(
    reach: &Reach,
    rows: impl Iterator<Item = &'a (dyn Row + 'a)>,
    alloc: A,
  ) -> Result<Self, Rejection> {
    let (here, there) = reach.paired()?;
    let mut list = Self::new(reach.far(), there.members(), alloc.clone())?;
    let (mut at, mut done) = (Vec::new_in(alloc), Ok(()));
    let (mut most, mut wide) = (64, 64 << 10);
    for row in rows {
      let mut one = |cell: Cell<'_>| {
        done = list.add(|list| {
          for (at, below) in here.members().zip(here.below()) {
            if !spread(reach.from(), at, cell.at(below), list, Sum::Once)? {
              return Ok(false);
            }
          }
          Ok(true)
        });
        // many rows may name one: the list has at most twice the different keys, and a few, and
        // twice their bytes
        if done.is_ok() && (list.len() > most || list.bytes > wide) {
          done = list.once(&mut at);
          (most, wide) = (most.max(2 * list.len()), wide.max(2 * list.bytes))
        }
        done.is_err()
      };
      match here.list() {
        None => {
          one(Cell::Row(row));
        }
        Some(at) => {
          Cell::Row(row).each(at, &mut one);
        }
      }
      done?
    }
    list.once(&mut at)?;
    Ok(list)
  }

  /// The members, and the values, a part for each member.
  pub(crate) fn into_parts(self) -> (Vec<Steps, A>, Vec<Operand<A>, A>) {
    (self.members, self.values)
  }

  /// The same in another memory.
  pub(crate) fn copy_in<B: Allocator + Clone>(&self, alloc: &B) -> Result<KeyList<B>, OutOfMemory> {
    Ok(KeyList {
      members: copied(&self.members, |at| Ok(*at), alloc)?,
      values: copied(&self.values, |v| v.copy_in(alloc), alloc)?,
      bytes: self.bytes,
    })
  }

  /// Adds one value, which `f` spreads out; none where that says that it meets nothing, and no part
  /// of one that was not made.
  fn add(&mut self, f: impl FnOnce(&mut Self) -> Result<bool, Rejection>) -> Result<(), Rejection> {
    let (len, bytes) = (self.values.len(), self.bytes);
    let whole = f(self);
    if !matches!(whole, Ok(true)) {
      self.values.truncate(len);
      self.bytes = bytes
    }
    whole.map(drop)
  }

  /// Adds a part, if it may stand here: that is asked before the memory for it. Of keys that are
  /// named, the first gets the room of one key, so a single one is measured before anything is asked
  /// for it.
  fn put(&mut self, v: ValueRef<'_>, sum: Sum) -> Result<(), Over> {
    self.bytes += measured(v)?;
    if let Sum::Now = sum {
      cap(self.bytes, Limit::KeyBytes)?;
      if self.values.capacity() == 0 {
        self.values.room(self.parts())?
      }
    }
    let v = Operand::keep(v, self.values.allocator())?;
    Ok(self.values.give(v)?)
  }

  /// Keeps the first of each value that stands here more than once, and holds what is left to its
  /// limits. `at` is working space.
  fn once(&mut self, at: &mut Vec<u32, A>) -> Result<(), Rejection> {
    let (parts, len) = (self.parts(), self.len());
    let value = |n: u32| &self.values[n as usize * parts..][..parts];
    at.clear();
    at.room(len)?;
    at.extend(0..len as u32);
    at.sort_unstable_by(|a, b| value(*a).cmp(value(*b)).then(a.cmp(b)));
    at.dedup_by(|b, a| value(*a).cmp(value(*b)) == Ordering::Equal);
    at.sort_unstable();
    for (to, from) in (0..).zip(at.iter().map(|n| *n as usize)) {
      for part in 0..parts {
        self.values.swap(to * parts + part, from * parts + part)
      }
    }
    self.values.truncate(at.len() * parts);
    let bytes = self.values.iter().map(|v| Operand::len_of(v.get()));
    self.bytes = bytes.sum();
    cap(at.len(), Limit::Items)?;
    Ok(cap(self.bytes, Limit::KeyBytes)?)
  }
}

/// When the bytes of a list of keys are held to their limit.
#[derive(Clone, Copy)]
enum Sum {
  /// With each part, before there is memory for it.
  Now,
  /// Once each key stands there once: many rows may name one.
  Once,
}

/// Adds what stands at a member of that type, or each member of a whole composite there, in the
/// order in which `KeyList::new` names them. `false`: a part is null, or is not what its type says,
/// and so meets nothing. Nothing is said of the parts after that one, nor after one for which there
/// was no memory: a null among them would leave the key out.
fn spread<A: Allocator + Clone>(
  of: &'static Meta,
  at: Steps,
  value: Cell<'_>,
  out: &mut KeyList<A>,
  sum: Sum,
) -> Result<bool, Rejection> {
  let mut said = Ok(true);
  let mut put = |below: Steps, m: &'static MemberMeta| {
    if !matches!(said, Ok(true)) {
      return false;
    }
    said = match (value.at(below), m.inside()) {
      (Cell::Row(_), Some(_)) => return true,
      (Cell::Value(v), None) if m.kind() == Some(v.kind()) => match m.lacks_form(v) {
        Some(name) => Err(Rejection::Unstorable(UnstorableRejection::new(
          FieldPath::new(of, at.join(below).unwrap_or(at)),
          crate::Unstorable::NoName(crate::NoNameUnstorable::new(name, None)),
        ))),
        None => out.put(v, sum).map(|()| true).map_err(Rejection::from),
      },
      _ => Ok(false),
    };
    false
  };
  let Some(m) = member(of, at) else {
    return Ok(false);
  };
  if put(Steps::NONE, m)
    && let Some(inside) = m.inside()
    && !leaves(inside, Steps::NONE, &mut put)
  {
    return Err(Rejection::over(Limit::Steps));
  }
  said
}

/// What is asked of an entity: the rows that meet a condition, or that are named by their keys;
/// their order; one page of them; and what else is read beside each.
///
/// It lies in the memory of `A`. A request that cannot be asked holds the reason for whoever checks
/// it, and nothing else: a limit that it passes, a value without a stored form, or that no memory
/// was left. No method ends the process, nor does `clone`, and none returns a `Result`.
#[derive(View)]
#[view(view = none, skip(get))]
pub struct Request<E, A: Allocator = Global> {
  /// What is asked, or why it cannot be.
  #[view(into(vis = pub(crate)))]
  asked: Result<Asked<E, A>, Rejection>,
}

/// A request against which nothing stands so far. All that was asked is in it.
#[derive(View)]
#[view(view = none, skip(get))]
pub(crate) struct Asked<E, A: Allocator = Global> {
  filter: Made<A>,
  /// The rows that are named, if any are.
  #[view(into(vis = pub(crate), attrs(cfg(test))))]
  keys: Option<KeyList<A>>,
  order: Vec<SortKey<E>, A>,
  /// This page, and its token beside it.
  take: Take<'static>,
  token: Option<Utf8BytesMut<A>>,
  with: Vec<Wanted<E>, A>,
}

/// What a request is made of.
pub(crate) type AskedParts<E, A> = (
  Made<A>,
  Option<KeyList<A>>,
  Vec<SortKey<E>, A>,
  Take<'static>,
  Option<Utf8BytesMut<A>>,
);

impl<E, A: Allocator + Clone> Asked<E, A> {
  /// The memory in which it was begun. A condition that was joined to it may lie in another.
  pub(crate) fn alloc(&self) -> A {
    self.order.allocator().clone()
  }

  /// The first thing in it that this version does not answer yet.
  pub(crate) fn unanswered(&self) -> Option<&'static str> {
    let is_plain = self.with.is_empty();
    (!is_plain).then_some("a member beyond a reference")
  }

  /// The condition, the rows that are named, the sort keys, and the page with its token.
  pub(crate) fn into_parts(self) -> AskedParts<E, A> {
    (self.filter, self.keys, self.order, self.take, self.token)
  }

  fn copy_in<B: Allocator + Clone>(&self, alloc: &B) -> Result<Asked<E, B>, OutOfMemory> {
    let token = self.token.as_deref().map(|t| kept(t, alloc));
    Ok(Asked {
      filter: self.filter.copy_in(alloc)?,
      keys: self.keys.as_ref().map(|k| k.copy_in(alloc)).transpose()?,
      order: copied(&self.order, |key| Ok(*key), alloc)?,
      take: self.take,
      token: token.transpose()?,
      with: copied(&self.with, |member| Ok(*member), alloc)?,
    })
  }
}

/// A token's own copy.
fn kept<A: Allocator + Clone>(token: &str, alloc: &A) -> Result<Utf8BytesMut<A>, OutOfMemory> {
  Utf8BytesMut::try_copy_from_str_in(token, alloc.clone()).map_err(|_| OutOfMemory)
}

/// Where there is no room for the copy, the copy says so.
impl<E, A: Allocator + Clone> Clone for Request<E, A> {
  fn clone(&self) -> Self {
    match &self.asked {
      Ok(asked) => self.copy_in(asked.alloc()),
      Err(why) => Self { asked: Err(*why) },
    }
  }
}

impl<E, A: Allocator> fmt::Debug for Request<E, A> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let asked = match &self.asked {
      Ok(asked) => asked,
      Err(why) => return f.debug_tuple("Request").field(why).finish(),
    };
    let take = asked.take.with_token(asked.token.as_deref());
    f.debug_struct("Request")
      .field("filter", &asked.filter)
      .field("keys", &asked.keys)
      .field("order", &asked.order)
      .field("take", &take)
      .field("with", &asked.with)
      .finish()
  }
}

impl<E, A: Allocator + Clone> From<Filter<E, A>> for Request<E, A> {
  fn from(filter: Filter<E, A>) -> Self {
    let made = filter.into_raw().into_made();
    let asked = made.map(|filter| Asked {
      keys: None,
      order: Vec::new_in(filter.alloc()),
      take: Take::default(),
      token: None,
      with: Vec::new_in(filter.alloc()),
      filter,
    });
    Self {
      asked: asked.map_err(Rejection::from),
    }
  }
}

impl<E> Request<E> {
  /// Every row that may be seen, a page of them.
  pub fn list() -> Self {
    Self::list_in(Global)
  }
}

impl<E, A: Allocator> Request<E, A> {
  /// One that may not be asked.
  pub(crate) fn refused(why: Rejection) -> Self {
    Self { asked: Err(why) }
  }
}

impl<E, A: Allocator + Clone> Request<E, A> {
  /// Every row that may be seen, asked for in that memory.
  pub fn list_in(alloc: A) -> Self {
    Filter::always_in(alloc).into()
  }

  /// The same request in another memory.
  pub fn copy_in<B: Allocator + Clone>(&self, alloc: B) -> Request<E, B> {
    let asked = match &self.asked {
      Ok(asked) => asked.copy_in(&alloc).map_err(Rejection::from),
      Err(why) => Err(*why),
    };
    Request { asked }
  }

  /// With one thing more, which `put` puts in. `more` was held against its own limits before any
  /// memory was asked for it.
  ///
  /// Of two reasons the first is held, but one that has nothing to do with memory goes before the
  /// lack of it. Nothing but the reason is held, so what earlier calls had gathered counts no more.
  fn and<T>(
    self,
    more: Result<T, Over>,
    put: impl FnOnce(Asked<E, A>, T) -> Result<Asked<E, A>, Over>,
  ) -> Self {
    let asked = match (self.asked, more) {
      (Ok(asked), Ok(more)) => put(asked, more).map_err(Rejection::from),
      (Ok(_) | Err(Rejection::OutOfMemory), Err(over)) => Err(over.into()),
      (Err(why), _) => Err(why),
    };
    Self { asked }
  }

  /// Only the rows that meet this condition too. One that is kept for many requests, in an arena of
  /// its own, is given as `kept.copy_in(&arena)`: each `clone` would take room in its own arena.
  #[must_use]
  pub fn filter(self, more: Filter<E, A>) -> Self {
    self.and(more.into_raw().into_made(), |asked, more| {
      let filter = asked.filter.and(more)?;
      Ok(Asked { filter, ..asked })
    })
  }

  /// This page: `Take::first(20).after(token)`, or what a gate read. Its token is copied. No page has
  /// more rows than the cap of [`Limit::PageSize`].
  #[must_use]
  pub fn take<'t>(self, page: impl Into<Take<'t>>) -> Self {
    let page = page.into();
    let fits = cap(page.size().unwrap_or(0) as usize, Limit::PageSize)
      .and_then(|()| cap(page.token().map_or(0, str::len), Limit::Token));
    self.and(fits, |asked, ()| {
      let token = page.token().map(|t| kept(t, &asked.alloc()));
      Ok(Asked {
        take: page.bare(),
        token: token.transpose()?,
        ..asked
      })
    })
  }

  /// Sorted by these keys, the most important first, after those that it has. What a client sends as
  /// a key is taken as it is, if a [`SortKey`] can be made of it.
  ///
  /// No order has more keys than the cap of [`Limit::SortKeys`]. A request for more is refused, and
  /// of those that are too many one is read.
  #[must_use]
  pub fn order(self, by: impl IntoIterator<Item: Into<SortKey<E>>>) -> Self {
    let mut by = by.into_iter().map(Into::into).fuse();
    let few: [_; MOST_KEYS + 1] = core::array::from_fn(|_| by.next());
    let n = few.iter().flatten().count();
    self.and(cap(n, Limit::SortKeys), |mut asked, ()| {
      cap(asked.order.len() + n, Limit::SortKeys)?;
      asked.order.room(n)?;
      asked.order.extend(few.into_iter().flatten());
      Ok(asked)
    })
  }

  /// Reads that member too, beyond a reference: `Issue::PROJECT.then(Project::NAME)`.
  #[must_use]
  pub fn with(self, member: impl Into<Wanted<E>>) -> Self {
    self.and(Ok(member.into()), |mut asked, member| {
      asked.with.give(member)?;
      Ok(asked)
    })
  }
}

const MOST_KEYS: usize = Limit::SortKeys.cap() as usize;

impl<E: Entity> Request<E> {
  /// The row with that key.
  pub fn by_id(key: &E::Key) -> Self {
    Self::by_id_in(key, Global)
  }

  /// The rows with those keys.
  pub fn by_ids<'a>(keys: impl IntoIterator<Item = &'a E::Key>) -> Self
  where
    E::Key: 'a,
  {
    Self::by_ids_in(keys, Global)
  }

  /// The rows with the keys of these: to read them again, or by a key that is only borrowed. Any
  /// row of the entity will do if it gives the members of its key; a null in one of them is
  /// refused.
  pub fn by_rows<'a>(rows: impl IntoIterator<Item = &'a (impl Row<Of = E> + 'a)>) -> Self {
    Self::by_rows_in(rows, Global)
  }

  /// The rows to which a relation leads from these: each once, and none for a key with a null in
  /// it. The rows must end: any number of them may name one, so all are read.
  pub fn targets<'a, S: Members, M>(
    relation: Link<S, E, M>,
    rows: impl IntoIterator<Item = &'a (impl Row<Of = S> + 'a)>,
  ) -> Self {
    Self::targets_in(relation, rows, Global)
  }
}

impl<E: Entity, A: Allocator + Clone> Request<E, A> {
  /// The row with that key, asked for in that memory.
  pub fn by_id_in(key: &E::Key, alloc: A) -> Self {
    Self::by_ids_in([key], alloc)
  }

  /// The rows with those keys, asked for in that memory.
  pub fn by_ids_in<'a>(keys: impl IntoIterator<Item = &'a E::Key>, alloc: A) -> Self
  where
    E::Key: 'a,
  {
    Self::keyed(keys, alloc, |key, of, list| {
      let (mut parts, mut said) = (of.key().iter(), Ok(true));
      E::KeyPaths::each(key, &mut |part| {
        if let (Some(at), Ok(true)) = (parts.next(), said) {
          said = spread(of, *at, part, list, Sum::Now)
        }
      });
      said
    })
  }

  /// [`by_rows`](Request::by_rows), asked for in that memory.
  pub fn by_rows_in<'a>(
    rows: impl IntoIterator<Item = &'a (impl Row<Of = E> + 'a)>,
    alloc: A,
  ) -> Self {
    Self::keyed(rows, alloc, |row, of, list| {
      for at in of.key() {
        if !spread(of, *at, Cell::Row(row).at(*at), list, Sum::Now)? {
          let null = NullRejection::new(FieldPath::new(of, *at), Some(Ask::In));
          return Err(Rejection::Null(null));
        }
      }
      Ok(true)
    })
  }

  /// The rows with these keys, of which `parts` adds one: whether it did, or why the request cannot
  /// be asked.
  fn keyed<T>(
    keys: impl IntoIterator<Item = T>,
    alloc: A,
    parts: impl Fn(T, &'static Meta, &mut KeyList<A>) -> Result<bool, Rejection>,
  ) -> Self {
    let (of, mut keys, mut n) = (Meta::of::<E>(), keys.into_iter(), 0);
    let mut list = |alloc| {
      let least = keys.size_hint().0;
      cap(least, Limit::Items)?;
      let mut list = KeyList::new(of, of.key().iter().copied(), alloc)?;
      if least > 1 {
        list.values.room(least.saturating_mul(list.parts()))?
      }
      for key in keys.by_ref() {
        n += 1;
        cap(n, Limit::Items)?;
        list.add(|list| parts(key, of, list))?
      }
      Ok(list)
    };
    let mut list = list(alloc.clone());
    if let Err(Rejection::OutOfMemory) = list
      && let Err(over) = counted(keys, n, Limit::Items)
    {
      list = Err(over.into())
    }
    Self::named(list, alloc)
  }

  /// The rows to which a relation leads from these, asked for in that memory: each once, and none
  /// for a key with a null in it. The rows lie where they lie, and must end, as for
  /// [`targets`](Request::targets).
  pub fn targets_in<'a, S: Members, M>(
    relation: Link<S, E, M>,
    rows: impl IntoIterator<Item = &'a (impl Row<Of = S> + 'a)>,
    alloc: A,
  ) -> Self {
    let list = |alloc: A| {
      let reach = Reach::new(Meta::of::<S>(), relation.at())?;
      reach.leads_to(Meta::of::<E>())?;
      let rows = rows.into_iter().map(|row| -> &dyn Row { row });
      KeyList::behind(&reach, rows, alloc)
    };
    Self::named(list(alloc.clone()), alloc)
  }

  fn named(keys: Result<KeyList<A>, Rejection>, alloc: A) -> Self {
    let asked = keys.and_then(|keys| {
      Ok(Asked {
        keys: Some(keys),
        ..Self::list_in(alloc).asked?
      })
    });
    Self { asked }
  }
}
