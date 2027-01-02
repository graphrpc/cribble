//! The reader of a client's filter input: `#[derive(cribble::FilterInput)]` and `filter_input`.
use crate::{
  CodegenError, Items, NotRust,
  attribute::{Errors, Place, ended, value},
  head::{Head, cribble, fresh_ident, placed, pointing, raw_ident, rust},
  shared::Shared,
};
use cribble_model::{FilterFieldKind, FilterModel, Options, constant};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use syn::{
  Attribute, Data, DeriveInput, Error, Expr, ExprPath, Fields, Ident, Path, ext::IdentExt,
  meta::ParseNestedMeta, spanned::Spanned,
};

#[cfg(test)]
mod tests;

const FILTER_STRUCT: Place = Place {
  on: "a filter",
  words: &["allocator", "crate", "fields", "of"],
  again: &[],
};

const FILTER_FIELD: Place = Place {
  on: "a field of a filter",
  words: &["at", "skip", "with"],
  again: &[],
};

/// All of its places.
#[cfg(test)]
pub(crate) const PLACES: &[Place] = &[FILTER_STRUCT, FILTER_FIELD];

/// Field names that call a method of `Reader` directly rather than `r.member(..)`.
const READER_METHODS: &[&str] = &[
  "and",
  "or",
  "not",
  "eq",
  "ne",
  "is_in",
  "not_in",
  "is_null",
  "differs_from",
  "overlaps",
  "encloses",
  "enclosed_by",
];

struct FilterParts {
  head: Head,
  of: Path,
  calls: Vec<FilterCall>,
}

enum FilterCall {
  /// `__r.<method>(&self.<field>);`
  Method {
    cfgs: Vec<Attribute>,
    method: Ident,
    field: Ident,
  },
  /// `__r.member(<at>, &self.<field>);`
  Member {
    cfgs: Vec<Attribute>,
    at: TokenStream,
    at_span: Span,
    field: Ident,
  },
  /// `<path>(&self.<field>, __r);`
  With {
    cfgs: Vec<Attribute>,
    path: ExprPath,
    field: Ident,
  },
}

/// `#[derive(cribble::FilterInput)]`: implements `cribble::FilterInput` for a filter struct.
///
/// The words are those that `cribble::FilterInput` describes. An error stands at the struct, the
/// word or the field that is wrong.
pub fn derive_filter_input(input: &DeriveInput) -> syn::Result<TokenStream> {
  let (mut shared, mut errors) = (Shared::new(), Errors::default());
  let (mut of, mut holder) = (None, None);
  errors.keep(FILTER_STRUCT.read(&input.attrs, |word, meta| {
    match word {
      "of" => of = Some(mod_path(meta, "of = Issue")?),
      "fields" => holder = Some(mod_path(meta, "fields = IssueFields")?),
      _ => shared.take(input, word, meta)?,
    }
    Ok(())
  }));

  let fields = errors.keep(fields_of(input));
  if of.is_none() && errors.is_empty() {
    errors.add(Error::new_spanned(
      &input.ident,
      "a filter names the entity or composite it is about: write `#[cribble(of = Issue)]`",
    ));
  }

  let mut raw_fields = Vec::new();
  for field in fields.into_iter().flatten() {
    if let Some(read) = errors.keep(read_field(field)) {
      raw_fields.push(read);
    }
  }
  errors.tell()?;

  let of = of.ok_or_else(|| {
    Error::new_spanned(
      &input.ident,
      "a filter names the entity or composite it is about: write `#[cribble(of = Issue)]`",
    )
  })?;
  let holder = holder.unwrap_or_else(|| of.clone());
  let calls = raw_fields
    .into_iter()
    .filter_map(|field| field.into_call(&holder))
    .collect();

  let parts = FilterParts {
    head: shared.head(input),
    of,
    calls,
  };
  Ok(write(&parts, &shared.cribble()))
}

/// The `impl FilterInput` for a derived filter, from its [`FilterModel`].
pub fn filter_input(model: &FilterModel, options: &Options) -> Result<Items, CodegenError> {
  let def = model.name();
  let of: Path = rust(def, "the path of a type", model.of())?;
  let head = Head::new(def, &model.path(), model.allocator())?;
  let cribble = cribble(def, options)?;
  let mut calls = Vec::with_capacity(model.fields().len());
  for field in model.fields() {
    let ident = field_ident(def, field.rust())?;
    let call = match field.kind() {
      FilterFieldKind::Group | FilterFieldKind::Operator => {
        let method: Ident = rust(def, "the name of a method", field.rust())?;
        FilterCall::Method {
          cfgs: Vec::new(),
          method,
          field: ident,
        }
      }
      FilterFieldKind::Member(constant) | FilterFieldKind::Relation(constant) => {
        let path: Path = rust(def, "a constant", constant)?;
        FilterCall::Member {
          cfgs: Vec::new(),
          at: path.to_token_stream(),
          at_span: Span::call_site(),
          field: ident,
        }
      }
      _ => {
        return Err(CodegenError::Rust(NotRust::new(
          def.to_owned(),
          "a field of a filter",
          field.rust().to_owned(),
        )));
      }
    };
    calls.push(call);
  }
  let parts = FilterParts { head, of, calls };
  let tokens = write(&parts, &cribble);
  Ok(Items::new(tokens, Vec::new(), Vec::new()))
}

fn mod_path(meta: &ParseNestedMeta<'_>, written: &str) -> syn::Result<Path> {
  let told = format!("this is written `{written}`");
  let value = meta
    .value()
    .map_err(|_| Error::new_spanned(&meta.path, &told))?;
  let path = value
    .call(Path::parse_mod_style)
    .map_err(|e| Error::new(e.span(), &told))?;
  ended(value, &told).map(|()| path)
}

fn fields_of(input: &DeriveInput) -> syn::Result<Vec<&syn::Field>> {
  let told = match &input.data {
    Data::Struct(data) => match &data.fields {
      Fields::Named(fields) => return Ok(fields.named.iter().collect()),
      Fields::Unit => return Ok(Vec::new()),
      Fields::Unnamed(_) => {
        "a filter is a struct with named fields, one for each member that a client may ask"
      }
    },
    Data::Enum(_) => "a filter is a struct with named fields, not an enum",
    Data::Union(_) => "a filter is a struct with named fields, not a union",
  };
  Err(Error::new_spanned(&input.ident, told))
}

struct ReadField {
  ident: Ident,
  cfgs: Vec<Attribute>,
  action: FieldAction,
}

enum FieldAction {
  Default,
  At(Expr),
  With(ExprPath),
  Skip,
}

fn read_field(field: &syn::Field) -> syn::Result<ReadField> {
  let ident = field
    .ident
    .clone()
    .expect("named fields always have an identifier");
  let cfgs: Vec<Attribute> = field
    .attrs
    .iter()
    .filter(|a| a.path().is_ident("cfg"))
    .cloned()
    .collect();
  let mut action = FieldAction::Default;
  let mut first: Option<&'static str> = None;
  FILTER_FIELD.read(&field.attrs, |word, meta| {
    let kind = match word {
      "at" => "at",
      "with" => "with",
      "skip" => "skip",
      _ => return Ok(()),
    };
    if let Some(earlier) = first {
      return Err(Error::new_spanned(
        &meta.path,
        format!("at most one of `at`, `with` and `skip` stands on a field: `{kind}` stands beside `{earlier}`"),
      ));
    }
    first = Some(kind);
    action = match kind {
      "at" => FieldAction::At(value(meta, "at = Issue::TITLE")?),
      "with" => FieldAction::With(value(meta, "with = path::to::read")?),
      _ => FieldAction::Skip,
    };
    Ok(())
  })?;
  Ok(ReadField {
    ident,
    cfgs,
    action,
  })
}

impl ReadField {
  fn into_call(self, holder: &Path) -> Option<FilterCall> {
    let Self {
      ident,
      cfgs,
      action,
    } = self;
    match action {
      FieldAction::Skip => None,
      FieldAction::With(path) => Some(FilterCall::With {
        cfgs,
        path,
        field: ident,
      }),
      FieldAction::At(expr) => {
        let at_span = expr.span();
        Some(FilterCall::Member {
          cfgs,
          at: expr.to_token_stream(),
          at_span,
          field: ident,
        })
      }
      FieldAction::Default => {
        let raw = ident.unraw().to_string();
        let at = pointing(ident.span());
        if READER_METHODS.contains(&raw.as_str()) {
          Some(FilterCall::Method {
            cfgs,
            method: Ident::new(&raw, at),
            field: ident,
          })
        } else {
          let name = Ident::new(&constant(&raw), at);
          let holder = placed(holder, at);
          Some(FilterCall::Member {
            cfgs,
            at: quote_spanned!(at=> #holder::#name),
            at_span: ident.span(),
            field: ident,
          })
        }
      }
    }
  }
}

fn field_ident(definition: &str, text: &str) -> Result<Ident, CodegenError> {
  raw_ident(definition, "the name of a field", text)
}

fn write(parts: &FilterParts, cribble: &Path) -> TokenStream {
  let mut avoid = TokenStream::new();
  parts.head.path.to_tokens(&mut avoid);
  parts.head.generics.to_tokens(&mut avoid);
  parts.of.to_tokens(&mut avoid);
  cribble.to_tokens(&mut avoid);
  for call in &parts.calls {
    match call {
      FilterCall::Method { .. } => {}
      FilterCall::Member { at, .. } => at.to_tokens(&mut avoid),
      FilterCall::With { path, .. } => path.to_tokens(&mut avoid),
    }
  }
  let mem = fresh_ident("__A", &avoid);
  let reader = fresh_ident("__r", &avoid);
  let statements = parts.calls.iter().map(|call| match call {
    FilterCall::Method {
      cfgs,
      method,
      field,
    } => {
      let at = pointing(field.span());
      let value = quote_spanned!(at=> &self.#field);
      quote! {
        #(#cfgs)*
        #reader.#method(#value);
      }
    }
    FilterCall::Member {
      cfgs,
      at,
      at_span,
      field,
    } => {
      let call_span = pointing(*at_span);
      let field_span = pointing(field.span());
      let member = Ident::new("member", call_span);
      let value = quote_spanned!(field_span=> &self.#field);
      quote! {
        #(#cfgs)*
        #reader.#member(#at, #value);
      }
    }
    FilterCall::With { cfgs, path, field } => {
      let path_span = pointing(path.span());
      let field_span = pointing(field.span());
      let value = quote_spanned!(field_span=> &self.#field);
      let invoke = quote_spanned!(path_span=> let () = #path(#value, #reader););
      quote! {
        #(#cfgs)*
        #invoke
      }
    }
  });
  let check = parts.head.allocator_check();
  let ty = parts.head.ty();
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  let of = &parts.of;
  quote! {
    #[allow(deprecated)]
    const _: () = {
      #check
      #[automatically_derived]
      impl #params #cribble::FilterInput for #ty #bounds {
        type Of = #of;

        fn read<#mem: ::core::alloc::Allocator + ::core::clone::Clone>(
          &self,
          #reader: &mut #cribble::read::Reader<'_, Self::Of, #mem>,
        ) {
          #(#statements)*
        }
      }
    };
  }
}
