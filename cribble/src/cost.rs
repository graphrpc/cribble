//! What a query costs, in the words of its limits.
use vitrina::View;

/// What a checked query costs. A figure that has a [`Limit`](crate::Limit) is the one that was held
/// against it: a gate whose limits are these lets the same request pass. The guards and the server's
/// own conditions are in none of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, View)]
#[view(get(const), with(const, vis = pub(crate)))]
#[non_exhaustive]
pub struct Cost {
  /// The nodes of the filter, as it was said.
  nodes: u32,
  /// The nodes of its finished tree, where a whole composite is several, and so is a path through
  /// references.
  tree_nodes: u32,
  /// How many groups stand inside each other.
  depth: u32,
  /// How many collections and relations stand inside each other.
  scopes: u32,
  /// The work: each node counts once, and more for each scope to many around it.
  work: u32,
  /// The operands. A composite counts its members.
  operands: u32,
  /// The bytes of the operands.
  bytes: u32,
  /// The bytes of the keys that are named.
  key_bytes: u32,
  /// The keys of the order, as they were said: one that decides nothing counts too, and what the
  /// entity's own key adds does not.
  sort_keys: u32,
  /// The references that those keys pass, each way to one once.
  joins: u32,
  /// How many tests, relations and sort keys no index is known to serve. A sort key beyond a reference
  /// is one.
  unindexed: u32,
  /// The most rows that the answer can have. It is no size of a page: one that was asked for may be
  /// larger, and is held as it was said.
  rows: u32,
}
