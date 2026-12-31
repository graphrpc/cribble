use super::*;
use crate::testing::{self, holds_items, points};
use cribble_model::{AllocatorParam, CatchAll, Flag};

fn items(source: &str) -> TokenStream {
  testing::items(derive_scalar, source).unwrap()
}

fn told(source: &str) -> Vec<(String, String)> {
  testing::told(derive_scalar, source)
}

#[test]
fn an_error_points_at_the_word_that_is_wrong() {
  points! {
    "#[cribble] enum State { Todo }" => "cribble", "the words stand in parentheses: `#[cribble(..)]`";
    "#[cribble = 1] enum State { Todo }" => "cribble = 1", "the words stand in parentheses: `#[cribble(..)]`";
    "#[cribble(nmae = \"a\")] enum State { Todo }" => "nmae",
      "cribble has no such word; on an enum stand `allocator`, `crate`, `name`, `ops`, `store`, `was`";
    "#[cribble(a::b)] enum State { Todo }" => "a::b",
      "cribble has no such word; on an enum stand `allocator`, `crate`, `name`, `ops`, `store`, `was`";
    "#[cribble(unknown)] enum State { Todo }" => "unknown",
      "`unknown` stands on a variant; on an enum stand `allocator`, `crate`, `name`, `ops`, `store`, `was`";
    "enum State { #[cribble(store = name)] Todo }" => "store",
      "`store` stands on an enum; on a variant stand `name`, `number`, `unknown`, `was`";
    "#[cribble(name = \"a\")] struct Id(i64);" => "name",
      "`name` stands on an entity, a composite, an enum, a member or a variant; on a type over one other stand `all_bits`, `allocator`, `borrows`, `crate`, `flags`, `ops`";
    "#[cribble(all_bits)] enum State { Todo }" => "all_bits",
      "`all_bits` stands on a member or a type over one other; on an enum stand `allocator`, `crate`, `name`, `ops`, `store`, `was`";
    "#[cribble(all_bits = true)] struct Hash(u64);" => "=", "this is written `all_bits`";
    "struct Id(#[cribble(list)] i64);" => "list",
      "`list` stands on a member; on a scalar's field stand `as`, `bytes`, `skip`";
    "#[cribble(name = \"a\")] #[cribble(name = \"b\")] enum State { Todo }" => "name", "`name` is said twice";
    "#[cribble(name)] enum State { Todo }" => "name", "this is written `name = \"State\"`";
    "#[cribble(name = state)] enum State { Todo }" => "state", "this is written `name = \"State\"`";
    "#[cribble(store = text)] enum State { Todo }" => "text", "this is written `store = name` or `store = number`";
    "#[cribble(store)] enum State { Todo }" => "store", "this is written `store = name` or `store = number`";
    "#[cribble(ops = sorted)] enum State { Todo }" => "sorted",
      "this is written `ops = equal`; the others are `opaque`, `ordered` and `textual`";
    "#[cribble(borrows = all)] struct Id(i64);" => "all", "this is written `borrows = inner`";
    "#[cribble(crate = 1)] struct Id(i64);" => "1", "this is written `crate = path::to::cribble`";
    "enum State { #[cribble(number = -1)] Todo }" => "-1",
      "a value's number is a whole number from 0 to 4294967295, without a suffix";
    "enum State { #[cribble(number = \"1\")] Todo }" => "\"1\"", "this is written `number = 1`";
    "enum State { #[cribble(number = 4294967296)] Todo }" => "4294967296",
      "a value's number is a whole number from 0 to 4294967295, without a suffix";
    "enum State { #[cribble(number = 1u32)] Todo }" => "1u32",
      "a value's number is a whole number from 0 to 4294967295, without a suffix";
    "#[cribble(ops = textual, regex)] struct Id(String);" => "regex",
      "cribble does not have `regex` yet; on a type over one other stand `all_bits`, `allocator`, `borrows`, `crate`, `flags`, `ops`";
  }
}

#[test]
fn what_stands_behind_a_word_is_told_with_the_word() {
  points! {
    "#[cribble(name = \"a\" \"b\")] enum State { Todo }" => "\"b\"", "this is written `name = \"State\"`";
    "#[cribble(store = name number)] enum State { Todo }" => "number", "this is written `store = name` or `store = number`";
    "#[cribble(crate = a::b = c)] struct Id(i64);" => "=", "this is written `crate = path::to::cribble`";
    "enum State { #[cribble(unknown = true)] Other(u32) }" => "=", "this is written `unknown`";
    "struct Id(#[cribble(bytes(4))] [u8; 4]);" => "(", "this is written `bytes`";
    "#[cribble(flags(READ = 1 WRITE = 2))] struct Rights(u32);" => "WRITE", "this is written `READ = 1`";
    "#[cribble(flags(READ = 1) = 1)] struct Rights(u32);" => "=", "this is written `flags(READ = 1, WRITE = 2)`";
  }
}

#[test]
fn an_error_points_at_the_variant_that_is_wrong() {
  points! {
    "enum State { Todo, Done(u32) }" => "Done",
      "`Done` holds a value, and a scalar's variants hold none; if it is the catch-all, write `#[cribble(unknown)]` on it";
    "#[cribble(store = name)] enum State { Todo, #[cribble(unknown)] Other }" => "Other",
      "a catch-all holds one value: `Other(u32)` for a number, `Other(String)` for a name";
    "#[cribble(store = name)] enum State { Todo, #[cribble(unknown)] Other { name: String } }" => "Other",
      "a catch-all holds one value: `Other(u32)` for a number, `Other(String)` for a name";
    "#[cribble(store = name)] enum State { Todo, #[cribble(unknown)] A(u32), #[cribble(unknown)] B(u32) }" => "B",
      "an enum has one catch-all, and this is the second";
    "#[cribble(store = name)] enum State { Todo, #[cribble(unknown, number = 1)] Other(u32) }" => "number",
      "`number` says nothing of a catch-all: what it holds has the name or the number";
    "#[cribble(store = name)] enum State { Todo, #[cribble(unknown)] Other(#[cribble(as = Codec)] u32) }" => "as",
      "`as` stands on a field; on the value of a catch-all stands none";
    "enum State { Todo, #[cribble(number = 7)] Done }" => "7",
      "`State` has numbers and does not say how it is stored. Write one of:\n  #[cribble(store = number)]  the column holds numbers, and every variant states its own\n  #[cribble(store = name)]    the column holds names, and the numbers stand in the metadata alone\nChanging it later converts the column.";
    "#[cribble(store = number)] enum State { #[cribble(number = 1)] Todo, Done }" => "Done",
      "`State.done` has no number, and `State` is stored by number: write `#[cribble(number = 1)]` on it, with a number of its own";
    "#[cribble(store = number)] enum State { Todo = 3, #[cribble(number = 1)] Done }" => "Todo",
      "`State.todo` has no number, and `State` is stored by number: write `#[cribble(number = 3)]` on it";
    "#[cribble(store = number)] enum State { #[cribble(number = 1)] Todo, #[cribble(number = 0x1)] Done }" => "0x1",
      "`State` gives the number 1 twice";
    "enum State { Todo, #[cribble(name = \"todo\")] Done }" => "\"todo\"",
      "`State.todo` is there twice: write `#[cribble(name = \"..\")]` on one";
    "enum State { #[cribble(name = \"TODO\")] Done, Todo }" => "Todo",
      "`State`: `TODO` and `todo` differ in case alone, and an input may write a name in any case: write `#[cribble(name = \"..\")]` on one";
    "#[cribble(store = number)] enum State { #[cribble(number = 1)] Todo, #[cribble(name = \"TODO\", number = 2)] Done, #[cribble(unknown)] Other(u32) }" => "\"TODO\"",
      "`State`: `todo` and `TODO` differ in case alone, and an input may write a name in any case: write `#[cribble(name = \"..\")]` on one";
    "enum State { Todo, #[cribble(name = \"\")] Done }" => "\"\"",
      "`State`: \"\" is no name: a name is not empty and has no control character";
    "enum State { Todo, #[cribble(was = \"a\\n\")] Done }" => "\"a\\n\"",
      "`State`: \"a\\n\" is no name: a name is not empty and has no control character";
    "#[cribble(name = \"\")] enum State { Todo }" => "\"\"",
      "\"\" is no name: a name is not empty and has no control character";
    "enum State {}" => "State", "`State` has no value: a scalar has one at least";
    "#[cribble(ops = textual)] enum State { Todo }" => "ops",
      "`State` is an enum, which has no operators `textual`: it has `opaque`, `equal` or `ordered`";
  }
  // an enum with a catch-all that does not say how it is stored is told both ways, at its name
  let [(at, why)] = &told("enum State { Todo, #[cribble(unknown)] Other(u32) }")[..] else {
    panic!("one error");
  };
  assert!(
    at == "State"
      && why.contains("#[cribble(store = number)]")
      && why.contains("#[cribble(store = name)]")
  );
}

#[test]
fn an_earlier_name_is_nobody_elses() {
  points! {
    "enum State { Todo, #[cribble(was = \"todo\")] Done }" => "\"todo\"",
      "`State.todo` is there twice: an earlier name stands once, and is nobody's name now";
    "enum State { #[cribble(was = \"todo\")] Todo, Done }" => "\"todo\"",
      "`State.todo` is there twice: an earlier name stands once, and is nobody's name now";
    "enum State { #[cribble(was = \"open\")] Todo, #[cribble(was = r\"open\")] Done }" => "r\"open\"",
      "`State.open` is there twice: an earlier name stands once, and is nobody's name now";
    "enum State { #[cribble(was = \"open\", was = r\"open\")] Todo }" => "r\"open\"",
      "`State.open` is there twice: an earlier name stands once, and is nobody's name now";
    "#[cribble(was = \"Status\", was = r\"Status\")] enum State { Todo }" => "r\"Status\"",
      "`State.Status` is there twice: an earlier name stands once, and is nobody's name now";
    "#[cribble(was = \"State\")] enum State { Todo }" => "\"State\"",
      "`State.State` is there twice: an earlier name stands once, and is nobody's name now";
    // two that have the name now are told first
    "enum State { #[cribble(was = \"todo\")] Done, Todo, #[cribble(name = r\"todo\")] Late }" => "r\"todo\"",
      "`State.todo` is there twice: write `#[cribble(name = \"..\")]` on one";
  }
}

#[test]
fn an_error_points_at_the_field_that_is_wrong() {
  points! {
    "struct Money { amount: i64, currency: String }" => "currency: String",
      "a scalar holds one value, and this is the second: `#[cribble(skip)]` leaves a field out, and a type with members derives `cribble::Composite`";
    "struct Unit;" => "Unit", "a scalar holds one value: this is written over its type, `struct UserId(i64)`";
    "struct Tag(#[cribble(skip)] i64);" => "Tag",
      "a scalar holds one value: this is written over its type, `struct UserId(i64)`";
    "struct Id(#[cribble(skip, bytes)] i64);" => "bytes", "`bytes` says nothing of a field that is left out";
    "struct Id(#[cribble(as = Codec, bytes)] i64);" => "bytes",
      "one word says how a value is read: `as = ..` or `bytes`";
    "struct Id(#[cribble(as)] i64);" => "as", "this is written `as = path::to::Codec`";
    "union Bits { a: u32, b: f32 }" => "union",
      "a union is no scalar: cribble cannot tell which of its fields is there";
  }
}

#[test]
fn an_error_points_at_the_flag_that_is_wrong() {
  points! {
    "#[cribble(flags())] struct Rights(u32);" => "flags", "this is written `flags(READ = 1, WRITE = 2)`";
    "#[cribble(flags)] struct Rights(u32);" => "flags", "this is written `flags(READ = 1, WRITE = 2)`";
    "#[cribble(flags(READ))] struct Rights(u32);" => "READ", "this is written `READ = 1`";
    "#[cribble(flags(READ = 1.5))] struct Rights(u32);" => "1.5", "this is written `READ = 1`";
    "#[cribble(flags(READ = 1u8))] struct Rights(u32);" => "1u8",
      "the bits of a flag are a whole number, such as `1`, `0x10` or `0b100`";
    "#[cribble(flags(READ = 1, NONE = 0))] struct Rights(u32);" => "0",
      "`Rights.NONE` has the bits 0x0: a flag has one bit or more, and never the 64th, where SQLite keeps a sign";
    "#[cribble(flags(READ = 1, READ = 2))] struct Rights(u32);" => "READ", "`Rights.READ` is there twice";
    "#[cribble(flags(READ = 1), ops = equal)] struct Rights(u32);" => "ops",
      "`ops` says nothing of a set of flags, which lies over an integer and has operators of its own";
    "#[cribble(flags(READ = 1), all_bits)] struct Rights(u64);" => "all_bits",
      "`all_bits` says nothing of a set of flags, which lies over an integer and has operators of its own";
    "#[cribble(flags(READ = 1))] struct Rights(#[cribble(as = Codec)] u32);" => "as",
      "a set of flags lies over an integer, which needs no word";
    "#[cribble(flags(READ = 1))] struct Rights<T>(u32, #[cribble(skip)] PhantomData<T>);" => "skip",
      "a set of flags lies over an integer, and has no other field: its constants could not fill one";
  }
}

#[test]
fn an_error_points_at_the_parameter_that_is_wrong() {
  points! {
    "#[cribble(allocator = B)] struct Id<A = Global>(Text<A>);" => "B",
      "`B` is no parameter of this type: write `B: Allocator = Global` there";
    "#[cribble(allocator = A)] struct Id<A: Allocator>(Text<A>);" => "A: Allocator",
      "`A` needs a default, `A: Allocator = Global`: the names of a type stand once, at it";
    "#[cribble(store = name)] enum State<T> { Todo, #[cribble(unknown)] Other(T) }" => "T",
      "an enum that is a scalar takes no parameter, but for the one that `allocator = A` names: its names stand once";
    "#[cribble(allocator)] struct Id<A: Allocator>(Text<A>);" => "allocator", "this is written `allocator = A`";
  }
  // a parameter, a type that a trait names for one, and one that speaks for a field
  for open in [
    "T",
    "T::Text",
    "<T as Of>::Text",
    "#[cribble(as = T)] String",
  ] {
    let source = format!(
      "#[cribble(allocator = A, borrows = inner)] struct Id<T: Of, A: Allocator = Global>({open}, #[cribble(skip)] PhantomData<A>);"
    );
    points! {
      &source => "borrows",
        "a type with `allocator` lends its own values from any memory, and the compiler cannot tell those from what a parameter borrows: leave `borrows = inner` out, or name a type in place of the parameter";
    }
  }
}

#[test]
fn every_error_of_a_type_is_told_at_once() {
  let all = told("#[cribble(stoer = name)] enum State { Todo, A(u8), B(u8) }");
  let at: Vec<&str> = all.iter().map(|e| &*e.0).collect();
  assert_eq!(at, ["stoer", "A", "B"]);
}

#[test]
fn a_word_that_names_one_thing_more_may_stand_again() {
  let once =
    items("#[cribble(was = \"A\", was = \"B\")] enum State { #[cribble(was = \"c\")] Todo }");
  let twice = items(
    "#[cribble()] #[cribble(was = \"A\")] #[cribble(was = \"B\",)] enum State { #[cribble(was = \"c\")] Todo }",
  );
  let one = items("#[cribble(was = \"A\")] enum State { #[cribble(was = \"c\")] Todo }");
  let [once, twice, one] = [once, twice, one].map(|t| t.to_string());
  assert_eq!(once, twice);
  assert_ne!(once, one);
}

fn state() -> EnumModel {
  let values = vec![
    EnumValue::new("Todo"),
    EnumValue::new("Done").with_number(7),
  ];
  EnumModel::new("State", "", values).with_store(Store::Name)
}

#[test]
fn a_model_gives_the_items_of_the_derive() {
  let options = Options::new();
  let same = |source: &str, model: Result<Items, CodegenError>| {
    let (derived, model) = (items(source), model.unwrap());
    holds_items(&model, ":: cribble ::");
    assert_eq!(derived.to_string(), TokenStream::from(model).to_string());
  };
  same(
    "#[cribble(store = name)] enum State { Todo, #[cribble(number = 7)] Done }",
    scalar_enum(&state().with_rust("State"), &options),
  );
  let other = state().with_unknown(CatchAll::new("Other", "String"));
  same(
    "#[cribble(store = name)] enum State { Todo, #[cribble(number = 7)] Done, #[cribble(unknown)] Other(String) }",
    scalar_enum(&other, &options),
  );
  let rights = NewtypeModel::new("Rights", "", "u32").with_flags(vec![Flag::new("READ", 1)]);
  same(
    "#[cribble(flags(READ = 1))] pub struct Rights(u32);",
    scalar_newtype(&rights, &options),
  );
  let inside = "crate :: Text < A >";
  let id = NewtypeModel::new("Id", "", inside)
    .with_field("text")
    .with_borrows_inner(true)
    .with_allocator(AllocatorParam::new("A", "Global"));
  same(
    "#[cribble(allocator = A, borrows = inner)] struct Id<A: ::core::alloc::Allocator = Global> { text: crate::Text<A> }",
    scalar_newtype(&id, &options),
  );
  // what may be asked is held to the inside, at the memory of the names
  same(
    "#[cribble(allocator = A, ops = equal)] struct Id<A: ::core::alloc::Allocator = Global> { text: crate::Text<A> }",
    scalar_newtype(&id.with_borrows_inner(false).with_ops(Ops::Equal), &options),
  );
  let hash = NewtypeModel::new("Hash", "", "u64").with_all_bits(true);
  same(
    "#[cribble(all_bits)] struct Hash(u64);",
    scalar_newtype(&hash, &options),
  );
  let seen = NewtypeModel::new("Seen", "", "i64")
    .with_ops(Ops::Opaque)
    .with_skipped(vec!["1".into()]);
  same(
    "#[cribble(ops = opaque)] struct Seen(i64, #[cribble(skip)] u8);",
    scalar_newtype(&seen, &options),
  );
}

#[test]
fn a_generator_says_where_cribble_and_the_type_are() {
  let options = Options::new()
    .with_cribble("crate::kept::cribble")
    .with_private(true);
  let state = EnumModel::new("State", "crate::rows", vec![EnumValue::new("Todo")]);
  let items = scalar_enum(&state, &options).unwrap();
  holds_items(&items, "crate :: kept :: cribble ::");
  assert!(items.constants().is_empty());
  let text = TokenStream::from(items).to_string();
  assert!(text.contains("for crate :: rows :: State"), "{text}");
  let flags = vec![Flag::new("READ", 1), Flag::new("WRITE", 2)];
  let rights = NewtypeModel::new("Rights", "", "u32").with_flags(flags);
  let items = scalar_newtype(&rights, &options).unwrap();
  holds_items(&items, "crate :: kept :: cribble ::");
  assert_eq!(items.constants(), ["READ", "WRITE"]);
  let text = TokenStream::from(items).to_string();
  assert!(text.contains("pub (crate) const READ"), "{text}");
}

#[test]
fn a_text_that_is_no_rust_is_told_and_never_written() {
  let options = Options::new();
  let why = |of: Result<Items, CodegenError>| of.unwrap_err().to_string();
  let one = |variant: &str| EnumModel::new("State", "", vec![EnumValue::new(variant)]);
  for variant in ["in-review", "fn", "", "A B"] {
    let model = EnumModel::new("State", "", vec![EnumValue::new(variant).with_name("todo")]);
    let want = format!("`State`: {variant:?} is not the name of a variant in Rust");
    assert_eq!(why(scalar_enum(&model, &options)), want);
  }
  assert_eq!(
    why(scalar_enum(&one("Todo").with_rust("not a type"), &options)),
    "`State`: \"not a type\" is not the path of a type in Rust"
  );
  let id = NewtypeModel::new("Id", "", "Vec<");
  assert_eq!(
    why(scalar_newtype(&id, &options)),
    "`Id`: \"Vec<\" is not a type in Rust"
  );
  let rights = NewtypeModel::new("Rights", "", "u32").with_flags(vec![Flag::new("read-all", 1)]);
  assert_eq!(
    why(scalar_newtype(&rights, &options)),
    "`Rights`: \"read-all\" is not the name of a constant in Rust"
  );
  let nowhere = Options::new().with_cribble("not a path");
  assert_eq!(
    why(scalar_enum(&one("Todo"), &nowhere)),
    "`State`: \"not a path\" is not a path in Rust"
  );
  let not_rust = scalar_enum(&one("Todo"), &nowhere).unwrap_err();
  assert_eq!(not_rust.unwrap_rust().text(), "not a path");
  assert_eq!(
    why(scalar_enum(&EnumModel::new("State", "", vec![]), &options)),
    "`State` has no value"
  );
}
