# Changelog

## Unreleased

- The forms in which a value lies in its column, `Storage`, each with one word that never changes; what is bound to a placeholder, `Param`; and one value as its column keeps it, `Encoded`. What does not fit is refused with a `Misfit`, and never rounded, cut or made a null. A text with a NUL is refused too: SQLite would keep it, and its own dump would cut it there. A number as text has at most 65,538 bytes, which is room for each scale.
- A `u64` lies in SQLite's `INTEGER`, which has no room above 2^63 - 1: a larger one is refused. A negative number there is an error, and never read as a large one. As `Storage::unsigned(64)` it is eight bytes, which hold each `u64` and sort as the numbers do.
- Which table an entity lies in, and how: `Table`, `Elements` for the table of a collection, and `Index`. What a mapping does not say is cribble's default, and what has none must be said: the unit of an instant, and how a null is told that no column shows. A `Name<E>` is a constant that says which table a query reads.
- `Tables::builder(Sqlite).with(..).build()` holds the mappings against one another. It tells everything at once that is wrong with them, table by table, each with the way out: two sides of a relation that are not stored alike, a table that is said to be in cents while its view is not, two tables that would have one for their elements.
- `Tables::encode` and `encode_element` give one value as its table keeps it, for SQL of your own.
- `Tables::needs` gives the tables, columns, keys and indexes that the mappings need of a database: a `Schema`, which is a text to keep beside the code. It also says what no database can tell: earlier names, units, what a type holds where its column holds more, and the names and numbers of enums. A later cribble writes the same for a service that uses nothing new.
- `text.parse::<Schema>()` reads one back. One set has one text, and what is spelled otherwise than cribble does, or names a column or a table that is not there, is refused with the number of its line.
