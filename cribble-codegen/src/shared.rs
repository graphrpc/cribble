//! The words that a type of any sort may have.
use crate::{
  attribute::{ended, one_of, value},
  head::{Head, private_path, replace_self},
};
use cribble_model::{AllocatorParam, Ops};
use proc_macro2::Span;
use quote::ToTokens;
use syn::{DeriveInput, Error, Ident, Path, Result, Type, meta::ParseNestedMeta, parse_quote};

const OPERATORS: &[(&str, Ops)] = &[
  ("opaque", Ops::Opaque),
  ("equal", Ops::Equal),
  ("ordered", Ops::Ordered),
  ("textual", Ops::Textual),
];

/// `crate`, `ops` and `allocator`.
pub(crate) struct Shared {
  /// Where cribble is.
  cribble: Path,
  /// What a value may be asked.
  pub(crate) ops: Option<Ops>,
  /// The parameter that names the type's memory, and its default.
  pub(crate) allocator: Option<(Ident, Type)>,
  /// Where the word `allocator` stood.
  pub(crate) allocator_at: Option<Span>,
}

impl Shared {
  pub(crate) fn new() -> Self {
    Self {
      cribble: parse_quote!(::cribble),
      ops: None,
      allocator: None,
      allocator_at: None,
    }
  }

  /// The path that generated items reach cribble through.
  pub(crate) fn cribble(&self) -> Path {
    private_path(self.cribble.clone())
  }

  /// Reads one of them. Another word is left alone.
  pub(crate) fn take(
    &mut self,
    input: &DeriveInput,
    word: &str,
    meta: &ParseNestedMeta<'_>,
  ) -> Result<()> {
    match word {
      "crate" => {
        let path = Path::parse_mod_style;
        let told = "this is written `crate = path::to::cribble`";
        let value = meta
          .value()
          .map_err(|_| Error::new_spanned(&meta.path, told))?;
        self.cribble = value.call(path).map_err(|e| Error::new(e.span(), told))?;
        ended(value, told)?;
      }
      "ops" => {
        let written = "`ops = equal`; the others are `opaque`, `ordered` and `textual`";
        self.ops = Some(one_of(meta, written, OPERATORS)?);
      }
      "allocator" => {
        self.allocator = Some(allocator(input, meta)?);
        self.allocator_at = meta.path.get_ident().map(Ident::span);
      }
      _ => {}
    }
    Ok(())
  }

  /// The parameter, as a model has it.
  pub(crate) fn param(&self) -> Option<AllocatorParam> {
    let (name, default) = self.allocator.as_ref()?;
    let default = default.to_token_stream().to_string();
    Some(AllocatorParam::new(name.to_string(), default))
  }

  /// The type that the items are written for.
  pub(crate) fn head(&self, input: &DeriveInput) -> Head {
    let mut generics = input.generics.clone();
    let ident = &input.ident;
    let (_, args, _) = input.generics.split_for_impl();
    let own: Type = parse_quote!(#ident #args);
    replace_self(&mut generics, &own);
    Head {
      path: input.ident.clone().into(),
      generics,
      allocator: self.allocator.clone(),
      allocator_at: self.allocator_at,
    }
  }
}

/// `allocator = A`: a parameter of the type, which needs a default.
fn allocator(input: &DeriveInput, meta: &ParseNestedMeta<'_>) -> Result<(Ident, Type)> {
  let name: Ident = value(meta, "allocator = A")?;
  let Some(param) = input.generics.type_params().find(|p| p.ident == name) else {
    let told =
      format!("`{name}` is no parameter of this type: write `{name}: Allocator = Global` there");
    return Err(Error::new(name.span(), told));
  };
  match &param.default {
    Some((_, default)) => Ok((name, default.clone())),
    None => Err(Error::new_spanned(
      param,
      format!(
        "`{name}` needs a default, `{name}: Allocator = Global`: the names of a type stand once, at it"
      ),
    )),
  }
}
