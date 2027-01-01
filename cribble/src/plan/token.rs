//! A page token: the values that one row has for the keys of an order, as a text that a client keeps
//! and sends back.
//!
//! It is the base64url text, without padding, of a body, sealed if the application seals:
//!
//! ```text
//! body        = 01 fingerprint value ...        one value for each key of the order
//! fingerprint = 8 bytes                         of the entity and the order: see `under`
//! value       = 00                              null
//!             | 01 (00 | 01)                    a bool
//!             | 02 and 8 bytes                  a float; -0.0 as 0.0, every NaN as 7F F8 00 00 00 00 00 00
//!             | 03 scale len bytes              a number, coefficient / 10^scale, of the smallest scale
//!             | 04 len bytes                    an instant, in nanoseconds
//!             | 05 len bytes | 06 len bytes     text, in UTF-8 | bytes
//! ```
//!
//! `scale` and `len` are LEB128, all else is big-endian, and the bytes of a number and of an instant
//! are two's complement: each in its shortest form, and zero without a byte. So one value has one
//! spelling, and whatever is read here would be written so again.
//!
//! These bytes are a format: whoever changes one of them changes [`VERSION`].
use super::*;
use crate::{
  FieldPath, KindName, Limit, Limits, Nanos, Number, NumberBuf, Seal, SealError, TokenFault,
  field::step,
  path::Hop,
  rejection::{LimitRejection, NoLargestRejection, TooLongRejection},
};
use packvec::{BytesMut, Utf8BytesMut};

#[cfg(test)]
mod tests;

/// The first byte of a body.
const VERSION: u8 = 1;

/// How many bytes stand before the values.
const HEAD: usize = 9;

/// Takes the pieces of something that is written, one after the other.
type Put<'p> = &'p mut dyn FnMut(&[u8]);

/// What the page tokens of a query belong to, and how long they may be.
///
/// A token proves that it was made for this entity and this order. Without a seal it proves nothing
/// more: neither who made it, nor that there is such a row. What is read out of one is a value to
/// compare with, and never one of the member's type.
pub(crate) struct Form<'a, A: Allocator = Global> {
  of: &'static Meta,
  order: &'a Order<A>,
  links: &'a [Reach],
  print: [u8; 8],
  seal: Option<(&'a dyn Seal, &'a [u8])>,
  limit: u32,
}

impl<'a, A: Allocator> Form<'a, A> {
  /// Tokens of at most so many letters, for this order of that entity. `links` are the relations that
  /// the order passes, as it was resolved with them.
  pub(crate) fn new(
    of: &'static Meta,
    order: &'a Order<A>,
    links: &'a [Reach],
    limit: u32,
  ) -> Self {
    let mut print = 0xcbf2_9ce4_8422_2325_u64;
    // FNV-1a
    under(of, order, links, &mut |bytes| {
      for b in bytes {
        print = (print ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3)
      }
    });
    Self {
      of,
      order,
      links,
      print: print.to_be_bytes(),
      seal: None,
      limit,
    }
  }

  /// The same, sealed. `bind` is what else a token belongs to, a tenant or a filter: it is not in the
  /// token, and one that was made for another does not open.
  #[must_use]
  pub(crate) const fn with_seal(self, seal: &'a dyn Seal, bind: &'a [u8]) -> Self {
    Self {
      seal: Some((seal, bind)),
      ..self
    }
  }

  /// How long a token can be, as the types of the keys say. It is known before a row is read, so no
  /// page has to end on a row whose token does not fit.
  pub(crate) fn largest(&self) -> Result<u32, Rejection> {
    let mut n = self.sealed(HEAD as u64);
    for key in self.order.keys() {
      let most = key.longest().ok_or_else(|| {
        let field = FieldPath::new(self.of, key.member.way(self.links));
        Rejection::NoLargest(NoLargestRejection::new(field))
      });
      n = n.saturating_add(most?)
    }
    self.hold(n)
  }

  /// So many bytes, and what the seal adds to them.
  fn sealed(&self, n: u64) -> u64 {
    let more = self.seal.map_or(0, |(seal, _)| seal.overhead() as u64);
    n.saturating_add(more)
  }

  /// How many letters so many bytes have, if a token may have so many.
  fn hold(&self, bytes: u64) -> Result<u32, Rejection> {
    let letters = bytes.saturating_add(bytes.div_ceil(3));
    match u32::try_from(letters) {
      Ok(n) if n <= self.limit => Ok(n),
      n => Err(Rejection::TooLong(TooLongRejection::new(
        n.unwrap_or(u32::MAX),
        self.limit,
      ))),
    }
  }
}

impl<A: Allocator + Clone> Form<'_, A> {
  /// The token of a row, by its value for each key. It lies in the memory of the order.
  ///
  /// It is measured before there is memory for it, so the values are asked for twice.
  pub(crate) fn write<'r>(
    &self,
    row: impl IntoIterator<Item = Option<ValueRef<'r>>, IntoIter: Clone>,
  ) -> Result<Utf8BytesMut<A>, Rejection> {
    let row = row.into_iter();
    let mut len = 0_u64;
    self.body(row.clone(), &mut |bytes| len += bytes.len() as u64)?;
    let all = self.sealed(len);
    let letters = self.hold(all)? as usize;
    let mut len = len as usize;
    let mut text = self.zeroed(letters)?;
    // the body lies at the end of the text, and is spelled out from the front: no letter reaches a
    // byte that is still to be read
    let start = letters - all as usize;
    let mut at = start;
    self.body(row, &mut |bytes| {
      let next = at.saturating_add(bytes.len());
      if let Some(to) = text.as_mut_slice().get_mut(at..next) {
        to.copy_from_slice(bytes)
      }
      at = next
    })?;
    if at != start + len {
      // a row that does not say the same twice
      return Err(Rejection::Token(TokenFault::Cut));
    }
    if let Some((seal, bind)) = self.seal {
      let bind = self.bound(bind)?;
      let sealed = seal.seal(bind.as_slice(), &mut text.as_mut_slice()[start..], len);
      let n = within(sealed, all as usize)?;
      if n < len {
        return Err(Rejection::Token(TokenFault::Seal));
      }
      len = n
    }
    let letters = spell_out(text.as_mut_slice(), start, len);
    text.truncate(letters);
    Utf8BytesMut::from_utf8(text).map_err(|_| Rejection::Token(TokenFault::Text))
  }

  /// The place that a token names. Nothing in it is taken on trust: every byte is accounted for, and
  /// a length that it claims asks for no memory. Its values are a client's: each is held to what an
  /// operand may be before any of them is kept.
  pub(crate) fn read(&self, token: &str, limits: &Limits) -> Result<Position<A>, Rejection> {
    if token.len() > self.limit as usize {
      let limit = LimitRejection::new(Limit::Token, self.limit);
      return Err(Rejection::Limit(limit));
    }
    let len = bytes_in(token).ok_or(Rejection::Token(TokenFault::Text))?;
    let mut bytes = self.zeroed(len)?;
    read_out(token, bytes.as_mut_slice());
    if let Some((seal, bind)) = self.seal {
      let bind = self.bound(bind)?;
      let opened = seal.open(bind.as_slice(), bytes.as_mut_slice());
      bytes.truncate(within(opened, len)?)
    }
    let values = self.values(bytes.as_slice(), limits)?;
    // whatever is wrong with it was said before a value is kept
    let (keys, alloc) = (self.order.keys(), self.order.keys.allocator());
    let mut position = Vec::new_in(alloc.clone());
    position.room(keys.len())?;
    let mut left = Left(values);
    for key in keys {
      let v = left.value(key).map_err(Rejection::Token)?;
      position.push(v.map(|v| Operand::keep(v, alloc)).transpose()?)
    }
    Ok(Position { values: position })
  }

  /// The part of a body that has the values, if there is one for each key and nothing behind them.
  fn values<'t>(&self, body: &'t [u8], limits: &Limits) -> Result<&'t [u8], Rejection> {
    let is_cut = Rejection::Token(TokenFault::Cut);
    let (version, rest) = body.split_first().ok_or(is_cut)?;
    if *version != VERSION {
      return Err(Rejection::Token(TokenFault::Version));
    }
    let (print, values) = rest.split_at_checked(HEAD - 1).ok_or(is_cut)?;
    if *print != self.print {
      return Err(Rejection::Token(TokenFault::OtherOrder));
    }
    let mut left = Left(values);
    for key in self.order.keys() {
      if let Some(v) = left.value(key).map_err(Rejection::Token)? {
        limits.hold_operand(v)?;
        if key.is_narrower_than(v) {
          return Err(Rejection::Token(TokenFault::OtherOrder));
        }
      }
    }
    match left.0 {
      [] => Ok(values),
      _ => Err(Rejection::Token(TokenFault::Trailing)),
    }
  }

  /// The body of a row's token, piece by piece.
  fn body<'r>(
    &self,
    row: impl Iterator<Item = Option<ValueRef<'r>>>,
    put: Put<'_>,
  ) -> Result<(), Rejection> {
    put(&[VERSION]);
    put(&self.print);
    let mut keys = self.order.keys().iter();
    for v in row {
      let key = keys.next().ok_or(Rejection::Token(TokenFault::Trailing))?;
      let tag = v.map_or(0, |v| tag(v.kind()));
      key.kind_of(tag).map_err(Rejection::Token)?;
      put(&[tag]);
      if let Some(v) = v {
        spell(v, self.order.keys.allocator(), put)?
      }
    }
    match keys.next() {
      None => Ok(()),
      Some(_) => Err(Rejection::Token(TokenFault::Cut)),
    }
  }

  /// What a seal gets beside the token: the fingerprint, and what else the token belongs to.
  fn bound(&self, bind: &[u8]) -> Result<BytesMut<A>, OutOfMemory> {
    let mut all = self.zeroed(self.print.len() + bind.len())?;
    let (print, rest) = all.as_mut_slice().split_at_mut(self.print.len());
    print.copy_from_slice(&self.print);
    rest.copy_from_slice(bind);
    Ok(all)
  }

  fn zeroed(&self, len: usize) -> Result<BytesMut<A>, OutOfMemory> {
    BytesMut::try_zeroed_in(len, self.order.keys.allocator().clone()).map_err(|_| OutOfMemory)
  }
}

/// How long a seal says that the token is now: no longer than there was room for it.
fn within(said: Result<usize, SealError>, room: usize) -> Result<usize, Rejection> {
  let len = said.ok().filter(|len| *len <= room);
  len.ok_or(Rejection::Token(TokenFault::Seal))
}

impl OrderKey {
  /// The kind of the value that a tag begins, if this key can have it. `None`: a null.
  fn kind_of(&self, first: u8) -> Result<Option<KindName>, TokenFault> {
    match (first, self.meta.kind()) {
      (0, _) if self.member.nullable => Ok(None),
      (0, _) => Err(TokenFault::Null),
      (first, Some(kind)) if first == tag(kind) => Ok(Some(kind)),
      _ => Err(TokenFault::Kind),
    }
  }

  /// How many bytes its largest value counts for as an operand, if the member's type says so.
  fn widest(&self) -> Option<u32> {
    Some(match self.meta.kind()? {
      KindName::Bool => 1,
      KindName::Float => 8,
      KindName::Time => 16,
      KindName::Number => {
        let holds = self.meta.holds();
        // one without a sign may need a byte more for it
        match holds.bits()? {
          0 => 0,
          bits => bits
            .saturating_add(u32::from(!holds.is_signed()))
            .div_ceil(8),
        }
      }
      KindName::Text | KindName::Bytes => self.meta.length().most()?,
    })
  }

  /// Whether that is a number of more bytes than any value of the member's type has, so that no page
  /// can have begun there. What it costs to compare a row with a number that has all of its digits after
  /// the point grows with the square of its length.
  fn is_narrower_than(&self, v: ValueRef<'_>) -> bool {
    let ValueRef::Number(n) = v else {
      return false;
    };
    self.widest().is_some_and(|most| n.len() > most as usize)
  }

  /// Whether a client may send back the largest value that it can have.
  pub(super) fn hold_widest(&self, limits: &Limits) -> Result<(), Rejection> {
    let most = self.widest().map_or(0, |n| n as usize);
    if let Some(KindName::Number) = self.meta.kind() {
      limits.hold(Limit::NumberBytes, most)?
    }
    limits.hold(Limit::OperandBytes, most)
  }

  /// How many bytes its value has at most, with its tag, if the member's type says so.
  fn longest(&self) -> Option<u64> {
    let long = |n: u64| {
      let mut len = n;
      leb(n, &mut |b| len = len.saturating_add(b.len() as u64));
      len
    };
    let widest = u64::from(self.widest()?);
    Some(match self.meta.kind()? {
      KindName::Bool | KindName::Float => 1 + widest,
      KindName::Number => {
        let mut n = 1;
        leb(self.meta.holds().scale().into(), &mut |b| {
          n += b.len() as u64
        });
        n + long(widest)
      }
      KindName::Time | KindName::Text | KindName::Bytes => 1 + long(widest),
    })
  }
}

/// What the fingerprint is made of. The entity by its name and its revision, and each key: how many
/// steps lead to it; each of them, `00` a member or `01` a relation, by its name, and a relation's
/// with the entity to which it leads; `00` ascending or `01` descending; the tag of its kind; and
/// `00` never null, `01` nulls first or `02` nulls last.
///
/// Each name goes in with its length, so no two orders have the same bytes here.
fn under<A: Allocator>(of: &'static Meta, order: &Order<A>, links: &[Reach], put: Put<'_>) {
  fn name(name: &str, put: Put<'_>) {
    leb(name.len() as u64, put);
    put(name.as_bytes())
  }
  fn entity(of: &Meta, put: Put<'_>) {
    name(of.name(), put);
    leb(of.revision().into(), put)
  }
  entity(of, put);
  for key in order.keys() {
    let (way, mut here) = (key.member.way(links), Some(of));
    leb(way.len() as u64, put);
    for hop in way.iter() {
      let (said, next) = here.and_then(|of| step(of, hop)).unwrap_or_default();
      let relation = matches!(hop, Hop::Relation(_));
      put(&[u8::from(relation)]);
      name(said, put);
      if let (true, Some(far)) = (relation, next) {
        entity(far, put)
      }
      here = next
    }
    let nulls = match key.nulls == NullPlace::First {
      _ if !key.member.nullable => 0,
      true => 1,
      false => 2,
    };
    put(&[
      u8::from(key.descending),
      key.meta.kind().map_or(0, tag),
      nulls,
    ])
  }
}

/// The byte before a value of that kind. A null has 0.
const fn tag(kind: KindName) -> u8 {
  match kind {
    KindName::Bool => 1,
    KindName::Float => 2,
    KindName::Number => 3,
    KindName::Time => 4,
    KindName::Text => 5,
    KindName::Bytes => 6,
  }
}

/// A length, a count or a scale.
fn leb(mut n: u64, put: Put<'_>) {
  while n > 0x7f {
    put(&[n as u8 | 0x80]);
    n >>= 7
  }
  put(&[n as u8])
}

/// A value behind its tag.
fn spell<A: Allocator + Clone>(
  v: ValueRef<'_>,
  alloc: &A,
  put: Put<'_>,
) -> Result<(), OutOfMemory> {
  let long = |bytes: &[u8], put: Put<'_>| {
    leb(bytes.len() as u64, put);
    put(bytes)
  };
  match v {
    ValueRef::Bool(v) => put(&[u8::from(v)]),
    ValueRef::Float(v) => put(&plain(v).to_be_bytes()),
    ValueRef::Number(v) => {
      let v = NumberBuf::reduced_in(v, alloc.clone())?;
      leb(v.as_number().scale().into(), put);
      long(v.as_be(), put)
    }
    ValueRef::Time(v) => {
      let v = NumberBuf::reduced_in(Number::int(v.get()), alloc.clone())?;
      long(v.as_be(), put)
    }
    ValueRef::Text(v) => long(v.as_bytes(), put),
    ValueRef::Bytes(v) => long(v, put),
  }
  Ok(())
}

/// The bits of a float: those of 0.0 for -0.0, and of one NaN for each.
fn plain(v: f64) -> u64 {
  match v.is_nan() {
    true => 0x7ff8 << 48,
    false => (v + 0.0).to_bits(),
  }
}

/// What is left of a body that is being read.
struct Left<'t>(&'t [u8]);

impl<'t> Left<'t> {
  fn take(&mut self, n: usize) -> Result<&'t [u8], TokenFault> {
    let (taken, left) = self.0.split_at_checked(n).ok_or(TokenFault::Cut)?;
    self.0 = left;
    Ok(taken)
  }

  fn array<const N: usize>(&mut self) -> Result<[u8; N], TokenFault> {
    let taken = self.take(N)?;
    taken.try_into().map_err(|_| TokenFault::Cut)
  }

  /// A length or a scale: 32 bits at most, and no byte that adds nothing.
  fn leb(&mut self) -> Result<u32, TokenFault> {
    let mut n = 0;
    for at in 0..5 {
      let [b] = self.array()?;
      n |= u64::from(b & 0x7f) << (7 * at);
      if b < 0x80 {
        let n = u32::try_from(n).ok().filter(|_| b > 0 || at == 0);
        return n.ok_or(TokenFault::Spelling);
      }
    }
    Err(TokenFault::Spelling)
  }

  fn long(&mut self) -> Result<&'t [u8], TokenFault> {
    let n = self.leb()?;
    self.take(n as usize)
  }

  /// The value of that key, if this is how it would be written.
  fn value(&mut self, key: &OrderKey) -> Result<Option<ValueRef<'t>>, TokenFault> {
    let [first] = self.array()?;
    let Some(kind) = key.kind_of(first)? else {
      return Ok(None);
    };
    let v = match kind {
      KindName::Bool => match self.array()? {
        [0] => Some(ValueRef::Bool(false)),
        [1] => Some(ValueRef::Bool(true)),
        _ => None,
      },
      KindName::Float => {
        let bits = u64::from_be_bytes(self.array()?);
        let v = f64::from_bits(bits);
        (plain(v) == bits).then_some(ValueRef::Float(v))
      }
      KindName::Number => {
        let (scale, be) = (self.leb()?, self.long()?);
        let scale = u16::try_from(scale).ok();
        let v = scale.and_then(|scale| Number::from_reduced(be, scale));
        v.map(ValueRef::Number)
      }
      KindName::Time => {
        let v = Number::from_reduced(self.long()?, 0);
        let v = v.and_then(|v| v.coefficient());
        v.map(|v| ValueRef::Time(Nanos::new(v)))
      }
      KindName::Text => core::str::from_utf8(self.long()?).ok().map(ValueRef::Text),
      KindName::Bytes => Some(ValueRef::Bytes(self.long()?)),
    };
    v.map(Some).ok_or(TokenFault::Spelling)
  }
}

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// The six bits that a letter stands for.
const fn bits_of(letter: u8) -> Option<u8> {
  Some(match letter {
    b'A'..=b'Z' => letter - b'A',
    b'a'..=b'z' => letter - b'a' + 26,
    b'0'..=b'9' => letter - b'0' + 52,
    b'-' => 62,
    b'_' => 63,
    _ => return None,
  })
}

/// Writes the `len` bytes from `start` on as letters, from the front of the same buffer, and tells how
/// many those are. `start` is at least a third of `len`: so four letters never reach three bytes that
/// were not read yet.
fn spell_out(text: &mut [u8], start: usize, len: usize) -> usize {
  for i in 0..len.div_ceil(3) {
    let from = start + 3 * i;
    let some = &text[from..(from + 3).min(start + len)];
    let mut group = [0; 4];
    group[..some.len()].copy_from_slice(some);
    let (letters, group) = (some.len() + 1, u32::from_be_bytes(group));
    for (k, to) in text[4 * i..][..letters].iter_mut().enumerate() {
      *to = LETTERS[(group >> (26 - 6 * k)) as usize & 63]
    }
  }
  len + len.div_ceil(3)
}

/// How many bytes a text stands for. `None`: a letter is none of base64url's, or stands alone at the
/// end, or the last one has a bit that says nothing.
fn bytes_in(text: &str) -> Option<usize> {
  let mut last = 0;
  for letter in text.bytes() {
    last = bits_of(letter)?
  }
  let (idle, more) = match text.len() % 4 {
    0 => (0, 0),
    1 => return None,
    2 => (0b1111, 1),
    _ => (0b11, 2),
  };
  (last & idle == 0).then_some(text.len() / 4 * 3 + more)
}

/// Writes these bytes.
fn read_out(text: &str, bytes: &mut [u8]) {
  let groups = text.as_bytes().chunks(4);
  for (letters, bytes) in groups.zip(bytes.chunks_mut(3)) {
    let each = letters.iter().zip([26, 20, 14, 8]);
    let group = each.fold(0, |group, (letter, by)| {
      group | u32::from(bits_of(*letter).unwrap_or(0)) << by
    });
    for (to, b) in bytes.iter_mut().zip(group.to_be_bytes()) {
      *to = b
    }
  }
}
