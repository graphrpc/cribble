# cribble

Typed queries over your own Rust structs: filter, order and page them, in memory or in a database.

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

cribble needs Rust 1.100 or later.

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/graphrpc/cribble/blob/main/LICENSE-APACHE))
- MIT License ([LICENSE-MIT](https://github.com/graphrpc/cribble/blob/main/LICENSE-MIT))

at your option.
