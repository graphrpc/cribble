# Changelog

## Unreleased

- `Scalar`, for an enum, a type over one other, and a set of flags.
- `Entity` and `Composite`, for a struct with members: its constants, its relations, how a row lends them, and a check when it is compiled.
- `#[cribble(all_bits)]` on a `u64`, or on a type over one: its values use all 64 bits, as a hash does.
- `FilterInput`, for a client's filter struct, and `filter = ..` on `Entity` and `Composite` for `Filterable`.
- `OrderInput`, for a client's order enum and order struct, and `order = ..` on `Entity` for `Sortable`.
- Derived items reach `cribble` through `__private` alone.
