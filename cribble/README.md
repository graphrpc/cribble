# cribble

Typed queries over your own structs: filter, order and page, in memory or in a database.

> **Status:** early version (`0.0.1`); the interface changes without notice.
>
> Today `cribble` provides filters, orders, pages, policies, guards, in-memory evaluation, optional `serde_1` input serialization, and the derives (`derive` feature). SQL query generation is planned.

## Example

Enable the `derive` feature (it is not on by default):

```toml
[dependencies]
cribble = { version = "0.0.1", features = ["derive"] }
```

```rust
use cribble::{Entity, Filter, Gate, Guarded, Rejection, Settings};

#[derive(Entity)]
#[cribble(guarded)]
struct Issue {
  #[cribble(key)]
  id: i64,
  tenant: i64,
  archived: bool,
}

#[derive(Clone)]
struct Viewer {
  tenant: i64,
}

impl Guarded for Issue {
  type By = Viewer;

  fn guard(by: &Viewer) -> Filter<Self> {
    Issue::TENANT.eq(by.tenant)
  }
}

fn main() -> Result<(), Rejection> {
  let settings = Settings::new();
  let gate = Gate::untrusted(&settings);
  let query = gate
    .check(Issue::ARCHIVED.eq(false))?
    .guard(&Viewer { tenant: 7 })?;
  let matcher = query.matcher()?;

  let rows = [
    Issue { id: 1, tenant: 7, archived: false },
    Issue { id: 2, tenant: 7, archived: true },
    Issue { id: 3, tenant: 8, archived: false },
  ];

  let kept: Vec<i64> = rows
    .iter()
    .filter(|row| matcher.matches(*row))
    .map(|row| row.id)
    .collect();
  assert_eq!(kept, [1]);

  let page = matcher.page(&gate, &rows)?;
  assert_eq!(page.items()[0].id, 1);
  assert!(page.after().is_no() && page.end().is_some());
  Ok(())
}
```

See the [repository](https://github.com/graphrpc/cribble) and [API documentation](https://docs.rs/cribble).

## License

Dual-licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](https://github.com/graphrpc/cribble/blob/main/LICENSE-APACHE))
- MIT License ([LICENSE-MIT](https://github.com/graphrpc/cribble/blob/main/LICENSE-MIT))

at your option.
