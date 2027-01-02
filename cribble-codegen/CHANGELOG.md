# Changelog

## Unreleased

- `derive_scalar`, which the derive `cribble::Scalar` calls, and the same items out of a model: `scalar_enum`, `scalar_newtype`. Their `Items` say what they are called.
- `derive_entity` and `derive_composite`, which the derives `cribble::Entity` and `cribble::Composite` call, and the same items out of a model: `members`.
- `derive_filter_input` and `filter_input`, and `filter = ..` on entities and composites for `Filterable`.
- `derive_order_input` and `order_input`, and `order = ..` on entities for `Sortable`.
- A derived scalar lends its own values, so that a client can send them.
- The word `all_bits`, on a member and on a type over one other.
- Generated items reach `cribble` through `__private` alone.
