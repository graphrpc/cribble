<div align="center">

<img alt="cribble" src="https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo.png" height="140">

<h1>cribble</h1>

[![GitHub][github-badge]][github-url]
[![Crates.io][crates-badge]][crates-url]
[![Docs.rs][docs-badge]][docs-url]
[![CI][ci-badge]][ci-url]
[![License][license-badge]](#license)

**Typed queries over your own Rust structs: filter, order, and page them in memory or in a database.**

`no_std`-capable, policy-checked query algebra with drift-free cursor pagination and zero runtime lock-in.

</div>

---

> **Status:** early version (`0.0.1`); the interface changes without notice.
>
> - `cribble` (with `cribble-derive`): filters, orders, pages, policies, guards, and in-memory evaluation work today.
> - `cribble-sql`: schemas and stored forms for SQLite work today; SQL query generation is planned and not implemented yet.
> - `cribble-rusqlite`: empty placeholder (unpublished; planned).

- **One meaning everywhere.** A filter keeps the same rows in memory and in SQL (planned), nulls included.
- **Only what makes sense.** A member has the operators of its type, and a wrong question does not compile.
- **Safe to open to clients.** A request passes limits and a policy before anything runs, and an entity's guard goes with
  every query that reads it.
- **Pages that do not drift.** A page ends in a token that holds a position, not an offset.
- **No driver, no runtime.** `cribble-sql` makes text and parameters (planned); a small adapter runs them.
- **Memory of your own.** Filters and requests lie on the heap, or in an allocator that you bring. Where it runs out they
  say so, and nothing ends the process.
- **`no_std`.** With `std`, with `alloc`, or, for the types alone, without a heap.

| Crate | Holds |
|---|---|
| [`cribble`](https://github.com/graphrpc/cribble/tree/main/cribble) | filters, orders, pages, policies and guards, and their answers in memory |
| [`cribble-sql`](https://github.com/graphrpc/cribble/tree/main/cribble-sql) | schemas and stored forms for SQLite (SQL query generation planned) |
| [`cribble-rusqlite`](https://github.com/graphrpc/cribble/tree/main/cribble-rusqlite) | adapter for rusqlite (unpublished; planned) |
| [`cribble-derive`](https://github.com/graphrpc/cribble/tree/main/cribble-derive), [`cribble-codegen`](https://github.com/graphrpc/cribble/tree/main/cribble-codegen), [`cribble-model`](https://github.com/graphrpc/cribble/tree/main/cribble-model) | the derives, the items they make, and the rules for names |

## MSRV

MSRV: **1.100** (Edition 2024).

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/graphrpc/cribble/blob/main/LICENSE-APACHE))
- MIT License ([LICENSE-MIT](https://github.com/graphrpc/cribble/blob/main/LICENSE-MIT))

at your option.

[github-badge]: https://img.shields.io/badge/github-graphrpc%2Fcribble-6E5A78?style=flat-square&logo=github&logoColor=F4B8C8&labelColor=2B222C
[crates-badge]: https://img.shields.io/crates/v/cribble?style=flat-square&logo=rust&logoColor=F4B8C8&label=crates.io&labelColor=2B222C&color=C88AA4
[docs-badge]: https://img.shields.io/docsrs/cribble?style=flat-square&logo=docsdotrs&logoColor=F4B8C8&label=docs.rs&labelColor=2B222C&color=869BB8
[ci-badge]: https://img.shields.io/github/actions/workflow/status/graphrpc/cribble/ci.yml?branch=main&style=flat-square&logo=githubactions&logoColor=F4B8C8&label=ci&labelColor=2B222C
[license-badge]: https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-5A4B61?style=flat-square&labelColor=2B222C

[github-url]: https://github.com/graphrpc/cribble
[crates-url]: https://crates.io/crates/cribble
[docs-url]: https://docs.rs/cribble
[ci-url]: https://github.com/graphrpc/cribble/actions/workflows/ci.yml
