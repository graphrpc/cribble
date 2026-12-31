# Changelog

## Unreleased

- Values: kinds and their operators, numbers of any width, what a type holds, scalars, enums, and the bytes of stored numbers.
- Paths, relations and metadata, checked when they are compiled; filters over members, composites, collections and relations; limits.
- Requests, and what a service brings for them: a policy, what its backend answers, a seal for its page tokens.
- The order of a list, which leaves no two rows level, and page tokens, which hold a row's place in it. One place has one token, and an order says how long its tokens can be.
- A page goes one way by its type: `Take::first` offers `after`, and `Take::last` offers `before`. What a client says of a page is a `Paging`, and `Gate::read_page` makes a page of it.
- Every public enum offers `is_<variant>`, with `unwrap_<variant>` and `try_unwrap_<variant>` where a variant holds a value.
- Values in the memory of a caller's allocator: `LiftIn` makes them there, and `OutOfMemory` says that no room was left.
- Filters and requests ask before they grow: one that found no room says `OutOfMemory`, and is never a shorter one.
- Filters in the memory of a caller's allocator: `within` on a path or a relation names it, and `copy_in` takes a filter into another.
- Requests in the memory of a caller's allocator: `list_in`, `by_id_in`, `by_ids_in` and `targets_in` begin them there. A guard by `GuardIn` asks nothing of the heap.
- Operands that are only borrowed: `borrowed` on a path takes a `&str` where a text is asked for, by `Borrows`. `by_rows` asks for rows by the keys of others.
- The keys of a request are held to a limit of their own, `Limit::KeyBytes`, and each part of one to that of an operand.
- A limit is said before the memory for what it forbids: for a page that is too long, the last node of a filter, each part of a key or a range, and a stretch that is a step too deep. Such a stretch no longer panics.
- A group counts the filters that it is given, and ends with the first `None` of an iterator.
- A scale is a `u16` everywhere, as in the bytes of a decimal: `Number::over`, `Holds::decimal`, and what they give back. `NumberBuf::parse` says `BadNumber::Digits` for more digits after the point.
- An input may write a value of an enum in any ASCII case. An enum that is stored by name beside a catch-all is read as it is written: there every spelling is a name of its own.
- A comparison of numbers takes at most 32 KiB of the stack, and the size of a number of any count of limbs does not overflow.
- A name that a catch-all holds is a name, whatever it is: `"\0"` is refused no more where it stands in a row.
- `Meta::id` gives a `MetaId`, which says whether two types are one and nothing else. A function that gives metadata is no longer public.
- A gate checks a request: against its types, a policy, limits, and what a data source answers. No query is read before its guard is given.
- A query tells of a row in memory whether it is in the answer: `Checked::matcher`.
- What a guard is made from need not be `Send` or `Sync`, so a server with a thread for each core may hold an `Rc` in it. A query can be sent to another thread, or shared with one, where its context and its memory can.
- `#[derive(cribble::Scalar)]`, with the feature `derive`: an enum, a type over one other, a set of flags.
- `Blob<T>` goes by the type that holds the bytes, packvec's `Bytes` where none is named: `Blob<[u8; 32]>` has one length, and `Blob<Vec<u8>>` keeps a row's own vector. `Octets` and `OctetsIn` say what can be read so.
- A `u8` may hold flags, like every other integer.
- `#[derive(cribble::Entity)]` and `#[derive(cribble::Composite)]`. `Field` says which type of a field speaks for itself, and with packvec's vectors, sets and pointers it goes through every layer.
- `check_row` holds what a row gives against what its type says, for the tests of rows that are written by hand.
- What a client sends: a struct of the service's own that implements `FilterInput`, with one of `cribble::input` for each member. `Gate::read` makes a request of it, under the gate's limits and before any memory is asked.
- The same out of a message, piece by piece and without a struct: `Gate::read_with`, and `cribble::read` with the `Reader` that it hands over.
- `InputFor`, `Filterable` and `Sortable` name the input of a field's type, the filter of an entity or a composite, and the order of an entity.
- `SortKey::sorted` turns a sort key as a client says, and `Request::order` takes whatever becomes one.
- An input is filled by the names of its fields, and so is a `Paging`: `default()` says nothing, and each field has a `with_` and a `set_`.
- Every codec here lends its own values, in each tier. One that is written by hand says so by `Borrows`, if a client may send its values.
