use super::*;
use std::{boxed::Box, format, string::ToString, vec};

fn id() -> NewtypeModel {
  NewtypeModel::new("UserId", "rows", "i64")
}

#[test]
fn a_new_one_holds_the_first_field_and_says_nothing_else() {
  let id = id();
  assert_eq!((id.check(), id.path()), (Ok(()), "rows::UserId".into()));
  assert_eq!((id.field(), id.mask(), id.borrows_inner()), ("0", 0, false));
  assert_eq!((id.words(), id.ops(), id.allocator()), (None, None, None));
  assert!(!id.uses_all_bits() && id.clone().with_all_bits(true).uses_all_bits());
  for words in [Words::As("Codec".into()), Words::Bytes] {
    assert_eq!(id.clone().with_words(words).check(), Ok(()));
  }
  for ops in [Ops::Opaque, Ops::Equal, Ops::Ordered, Ops::Textual] {
    assert_eq!(id.clone().with_ops(ops).check(), Ok(()));
  }
}

#[test]
fn a_wrong_one_is_told_by_name() {
  let why = |m: NewtypeModel| m.check().unwrap_err().to_string();
  let inside = || Box::new(Words::Bytes);
  for words in [
    Words::List(inside()),
    Words::Set(inside()),
    Words::Nullable(inside()),
  ] {
    assert_eq!(
      why(id().with_words(words)),
      "`UserId` holds one value: `as = ..` or `bytes` says how it is read, and no word for a list or a null"
    );
  }
  assert_eq!(
    why(id().with_ops(Ops::Flags)),
    "`UserId` is a type without named bits, which has no operators `flags`"
  );
  assert_eq!(
    why(NewtypeModel::new("", "rows", "i64")),
    "\"\" is no name: a name is not empty and has no control character"
  );
}

#[test]
fn a_flag_has_a_bit_and_never_the_last() {
  let rights = |flags: &[(&str, u64)]| {
    let flags = flags.iter().map(|f| Flag::new(f.0, f.1)).collect();
    NewtypeModel::new("Rights", "", "u64").with_flags(flags)
  };
  let why = |flags: &[(&str, u64)]| rights(flags).check().unwrap_err().to_string();
  let most = (1 << 63) - 1;
  let all = rights(&[("READ", 1), ("WRITE", 2), ("BOTH", 3), ("ALL", most)]);
  assert_eq!((all.check(), all.mask()), (Ok(()), most));
  assert_eq!(rights(&[("READ", 1), ("ADMIN", 0x10)]).mask(), 0x11);
  assert_eq!(
    why(&[("READ", 1), ("NONE", 0)]),
    "`Rights.NONE` has the bits 0x0: a flag has one bit or more, and never the 64th, where SQLite keeps a sign"
  );
  assert!(why(&[("LAST", 1 << 63)]).contains("`Rights.LAST` has the bits 0x8000000000000000"));
  assert_eq!(
    why(&[("READ", 1), ("READ", 2)]),
    "`Rights.READ` is there twice"
  );
  assert!(why(&[("a\u{85}", 1)]).contains("is no name"));
  assert_eq!(
    why(&[("r#READ", 1)]),
    "`Rights`: \"r#READ\" is no name: a name does not begin with `r#`"
  );
  for ops in [Ops::Equal, Ops::Flags] {
    let told = rights(&[("READ", 1)]).with_ops(ops).check().unwrap_err();
    let want = format!(
      "`Rights` is a set of flags, which has no operators `{}`",
      ops.as_str()
    );
    assert_eq!(told.to_string(), want);
  }
  let read = || rights(&[("READ", 1)]);
  for more in [
    read().with_words(Words::Bytes),
    read().with_skipped(vec!["1".into()]),
    read().with_borrows_inner(true),
    read().with_all_bits(true),
  ] {
    let told = more.check().unwrap_err().to_string();
    assert!(
      told.starts_with("`Rights` is a set of flags, which is one integer: "),
      "{told}"
    );
  }
}
