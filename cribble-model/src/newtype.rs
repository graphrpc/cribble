//! The model of a type over one other, and what is wrong with one.
use crate::{
  AllocatorParam, ModelError, Ops, Words,
  error::{BitsError, FlagsError, LayerError, NameError, OperatorsError, TwiceError},
  is_name,
  model::{bad_name, path, repeated},
};
use std::{string::String, vec::Vec};
use vitrina::View;

#[cfg(test)]
mod tests;

/// A name for some bits.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(new)]
pub struct Flag {
  /// The name, which is also its constant's.
  #[view(new(into))]
  name: String,
  /// The bits.
  bits: u64,
}

/// A type over one other, `struct UserId(i64)`. A new one is asked what its inside is asked, and
/// holds it in the first field of a tuple struct.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(new, skip(push, extend, insert, remove, pop, retain, truncate, take))]
pub struct NewtypeModel {
  /// The Rust type's name.
  #[view(new(into))]
  name: String,
  /// The module that holds the Rust type. Empty: the items stand beside it.
  #[view(new(into))]
  module: String,
  /// The Rust type inside.
  #[view(new(into))]
  inside: String,
  /// The field that holds it: a name, or a place in a tuple struct.
  #[view(default(value = "0".into()), with(into))]
  field: String,
  /// The word for a foreign type inside: `as = Path` or `bytes`.
  #[view(default, option, with, skip(ref, ref_mut))]
  words: Option<Words>,
  /// What can be asked of it, where that is not what can be asked of its inside.
  #[view(default, option, with, skip(ref, ref_mut))]
  ops: Option<Ops>,
  /// Whether its values use all the bits of a `u64`.
  #[view(default, get(rename = uses_all_bits), with)]
  all_bits: bool,
  /// Whether an operand that is borrowed for its inside stands for a value of it.
  #[view(default, get(rename = borrows_inner), with(rename = with_borrows_inner))]
  borrows: bool,
  /// The names of its bits. With one it is a set of flags.
  #[view(default, with, vec(item = flag))]
  flags: Vec<Flag>,
  /// The fields that are no part of its value: `Default` fills them.
  #[view(default, with, vec(item = skipped_field))]
  skipped: Vec<String>,
  /// The parameter that names the memory of its inside.
  #[view(default, option, with, skip(ref, ref_mut))]
  allocator: Option<AllocatorParam>,
}

impl NewtypeModel {
  /// The path of the Rust type.
  pub fn path(&self) -> String {
    path(&self.module, &self.name)
  }

  /// The bits that its flags declare.
  pub fn mask(&self) -> u64 {
    self.flags.iter().fold(0, |mask, flag| mask | flag.bits)
  }

  /// What can be told without the Rust type.
  pub fn check(&self) -> Result<(), ModelError> {
    let definition = || self.name.clone();
    if !matches!(self.words, None | Some(Words::As(_) | Words::Bytes)) {
      return Err(ModelError::Layer(LayerError::new(definition())));
    }
    let names = || self.flags.iter().map(|f| &f.name);
    if !is_name(&self.name) {
      return Err(ModelError::Name(NameError::new(
        definition(),
        self.name.clone(),
      )));
    }
    if let Some(name) = names().find(|n| bad_name(n)) {
      return Err(ModelError::Name(NameError::new(definition(), name.clone())));
    }
    if let Some(name) = repeated(names()) {
      return Err(ModelError::Twice(TwiceError::new(
        definition(),
        name.clone(),
      )));
    }
    if let Some(flag) = self.flags.iter().find(|f| f.bits == 0 || f.bits >> 63 == 1) {
      return Err(ModelError::Bits(BitsError::new(
        definition(),
        flag.name.clone(),
        flag.bits,
      )));
    }
    let is_said = self.words.is_some() || self.borrows || self.all_bits;
    let alone = !is_said && self.skipped.is_empty();
    if !self.flags.is_empty() && !alone {
      return Err(ModelError::Flags(FlagsError::new(definition())));
    }
    match (self.ops, self.flags.is_empty()) {
      (Some(ops), false) => Err(ModelError::Operators(OperatorsError::new(
        definition(),
        ops,
        "a set of flags",
      ))),
      (Some(Ops::Flags), true) => Err(ModelError::Operators(OperatorsError::new(
        definition(),
        Ops::Flags,
        "a type without named bits",
      ))),
      _ => Ok(()),
    }
  }
}
