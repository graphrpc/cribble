<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo-dark.webp">
  <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo.webp">
  <img alt="cribble" src="https://raw.githubusercontent.com/graphrpc/cribble/main/art/logo.webp" height="140">
</picture>

<h1>cribble</h1>

<p>
  <a href="https://github.com/graphrpc/cribble"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/github-graphrpc%2Fcribble-8F77A8?style=flat&logo=github&logoColor=FADBE4&labelColor=362A35"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/badge/github-graphrpc%2Fcribble-DFD3EC?style=flat&logo=github&logoColor=6E4C5E&labelColor=F5E4EA"><img alt="GitHub" src="https://img.shields.io/badge/github-graphrpc%2Fcribble-DFD3EC?style=flat&logo=github&logoColor=6E4C5E&labelColor=F5E4EA" height="24"></picture></a>
  <a href="https://crates.io/crates/cribble"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/crates/v/cribble?style=flat&logo=rust&logoColor=FADBE4&label=crates.io&labelColor=362A35&color=C87F9B"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/crates/v/cribble?style=flat&logo=rust&logoColor=6E4C5E&label=crates.io&labelColor=F5E4EA&color=F3C8D7"><img alt="Crates.io" src="https://img.shields.io/crates/v/cribble?style=flat&logo=rust&logoColor=6E4C5E&label=crates.io&labelColor=F5E4EA&color=F3C8D7" height="24"></picture></a>
  <a href="https://docs.rs/cribble"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/docsrs/cribble?style=flat&logo=docsdotrs&logoColor=FADBE4&label=docs.rs&labelColor=362A35&color=6F97BC"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/docsrs/cribble?style=flat&logo=docsdotrs&logoColor=6E4C5E&label=docs.rs&labelColor=F5E4EA&color=CEE2F2"><img alt="Docs.rs" src="https://img.shields.io/docsrs/cribble?style=flat&logo=docsdotrs&logoColor=6E4C5E&label=docs.rs&labelColor=F5E4EA&color=CEE2F2" height="24"></picture></a>
  <a href="https://github.com/graphrpc/cribble/actions/workflows/ci.yml"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/github/actions/workflow/status/graphrpc/cribble/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=FADBE4&label=ci&labelColor=362A35"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/github/actions/workflow/status/graphrpc/cribble/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=6E4C5E&label=ci&labelColor=F5E4EA"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/graphrpc/cribble/ci.yml?branch=main&style=flat&logo=githubactions&logoColor=6E4C5E&label=ci&labelColor=F5E4EA" height="24"></picture></a>
  <a href="#license"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-BC917C?style=flat&labelColor=362A35"><source media="(prefers-color-scheme: light)" srcset="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-F1DFD2?style=flat&labelColor=F5E4EA"><img alt="License" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-F1DFD2?style=flat&labelColor=F5E4EA" height="24"></picture></a>
</p>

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
