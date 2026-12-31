//! How much may be asked.
use core::fmt;
use cribble_model::MAX_STEPS;
use vitrina::View;

#[cfg(test)]
mod tests;

/// Makes the limits, a row for each: its name in a message, what stands for a client where a service
/// says nothing, and what nobody passes.
macro_rules! limits {
  ($($(#[$doc:meta])* $n:ident $name:literal $client:literal $cap:literal;)+) => {
    /// What is limited.
    ///
    /// A service sets each of them by [`Limits::with`]. The first number stands for what a client
    /// sends where it does not, and nobody passes the second.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
    #[view(view = copy)]
    #[non_exhaustive]
    pub enum Limit {
      $(
        $(#[$doc])*
        #[doc = concat!("\n\n", $client, " for a client, and at most ", $cap, ".")]
        $n,
      )+
    }

    const TABLE: [(&str, u32, u32); [$($name),+].len()] = [$(($name, $client, $cap)),+];
  };
}

limits! {
  /// The nodes of a filter, as it was said.
  Nodes "nodes in a filter" 128 10_000;
  /// The nodes of the tree that a gate makes of a filter. A whole composite becomes several there,
  /// and so does a path through references.
  TreeNodes "nodes in a finished tree" 100_000 100_000;
  /// Groups inside each other. Several conditions side by side are a group too.
  Depth "groups inside each other" 8 32;
  /// Collections and relations inside each other, and among them each relation that a path passes.
  Scopes "collections and relations inside each other" 3 8;
  /// The work of a filter: each node counts once, and more for each scope to many around it.
  Work "steps of work for a filter" 2_000 1_000_000;
  /// The items of one list.
  Items "items in a list" 100 65_536;
  /// Operands in all. A composite counts its members, a prefix is two, and a range two or three.
  Operands "operands" 500 100_000;
  /// The bytes of one operand.
  OperandBytes "bytes in an operand" 1_024 1_048_576;
  /// The bytes of one number.
  NumberBytes "bytes in a number" 1_024 8_192;
  /// The bytes of all operands.
  Bytes "bytes in all operands" 16_384 16_777_216;
  /// The bytes of the keys that a request names its rows by.
  KeyBytes "bytes in the keys" 16_384 16_777_216;
  /// The bytes of a regular expression.
  Pattern "bytes in a pattern" 256 4_096;
  /// The steps of a path.
  Steps "steps in a path" 8 8;
  /// The references that an order, or a member beyond one, passes. A way to one counts once, and so
  /// does one of a sort key that decides nothing.
  Joins "references passed by an order" 4 32;
  /// The keys of an order, as they are said.
  SortKeys "keys in an order" 3 8;
  /// The rows of a page. Rows that are named, one by each key, are a page of their own where no size
  /// is said: [`Items`](Self::Items) bounds them.
  PageSize "rows in a page" 100 10_000;
  /// The bytes of a page token.
  Token "bytes in a page token" 1_024 65_536;
}

const _: () = {
  assert!(Limit::Steps.cap() as usize == MAX_STEPS);
  let mut i = 0;
  while i < TABLE.len() {
    assert!(TABLE[i].1 <= TABLE[i].2);
    i += 1
  }
};

impl Limit {
  /// What nobody passes, trusted code included.
  pub const fn cap(self) -> u32 {
    TABLE[self as usize].2
  }
}

impl fmt::Display for Limit {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(TABLE[*self as usize].0)
  }
}

/// How much may be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
pub struct Limits {
  #[view(skip(get))]
  most: [u32; TABLE.len()],
  /// How often the work of a node counts for each scope to many around it, which is how many rows
  /// "to many" is taken to stand for: 10 where nobody says.
  #[view(get(const), with(const))]
  factor: u32,
}

impl Limits {
  const fn from(caps: bool) -> Self {
    let (mut most, mut i) = ([0; TABLE.len()], 0);
    while i < most.len() {
      most[i] = if caps { TABLE[i].2 } else { TABLE[i].1 };
      i += 1
    }
    Self { most, factor: 10 }
  }

  /// For what a client sends, unless a service sets others: the first number of each [`Limit`].
  pub const fn untrusted() -> Self {
    Self::from(false)
  }

  /// The hard caps, for trusted code: the second number of each [`Limit`].
  pub const fn caps() -> Self {
    Self::from(true)
  }

  /// With another number for one of them. Above its [`cap`](Limit::cap) the cap holds.
  #[must_use]
  pub const fn with(mut self, limit: Limit, most: u32) -> Self {
    let cap = limit.cap();
    self.most[limit as usize] = if most < cap { most } else { cap };
    self
  }

  /// The most of that.
  pub const fn get(&self, limit: Limit) -> u32 {
    self.most[limit as usize]
  }
}
