//! What cannot be written as Rust.
use cribble_model::ModelError;
use std::fmt;
use vitrina::View;

/// Why no items were made of a model.
#[vitrina::variants(prefix = Not, view(new(vis = pub(crate))))]
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(unwrap, try_unwrap)]
#[non_exhaustive]
pub enum CodegenError {
  /// The model is wrong.
  Model(ModelError),
  /// A text of the model is not the piece of Rust that has to stand there.
  Rust {
    /// The definition.
    definition: String,
    /// What has to stand there: `the name of a variant`, `a type`.
    place: &'static str,
    /// The text.
    text: String,
  },
}

impl From<ModelError> for CodegenError {
  fn from(why: ModelError) -> Self {
    Self::Model(why)
  }
}

impl fmt::Display for CodegenError {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Model(why) => why.fmt(f),
      Self::Rust(NotRust {
        definition,
        place,
        text,
      }) => write!(f, "`{definition}`: {text:?} is not {place} in Rust"),
    }
  }
}

impl core::error::Error for CodegenError {
  fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
    match self {
      Self::Model(why) => Some(why),
      Self::Rust(_) => None,
    }
  }
}
