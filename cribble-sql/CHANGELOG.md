# Changelog

## Unreleased

- The forms in which a value lies in its column, `Storage`, each with one word that never changes; what is bound to a placeholder, `Param`; and one value as its column keeps it, `Encoded`. What does not fit is refused with a `Misfit`, and never rounded, cut or made a null. A text with a NUL is refused too: SQLite would keep it, and its own dump would cut it there. A number as text has at most 65,538 bytes, which is room for each scale.
- A `u64` lies in SQLite's `INTEGER`, which has no room above 2^63 - 1: a larger one is refused. A negative number there is an error, and never read as a large one. As `Storage::unsigned(64)` it is eight bytes, which hold each `u64` and sort as the numbers do.
