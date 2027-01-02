//! The conversion of a client's order input: `#[derive(cribble::OrderInput)]` and `order_input`.
use crate::{
  CodegenError, Items, NotRust,
  attribute::{Errors, Place, ended, one_of, value},
  head::{Head, cribble, fresh_ident, placed, pointing, raw_ident, rust},
  shared::Shared,
};
use cribble_model::{NullPlace, Options, OrderModel, constant};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, quote, quote_spanned};
use std::collections::BTreeMap;
use syn::{
  Attribute, Data, DeriveInput, Error, Expr, Fields, Ident, Path, Variant, ext::IdentExt,
  meta::ParseNestedMeta, spanned::Spanned,
};

#[cfg(test)]
mod tests;

const ORDER_ENUM: Place = Place {
  on: "an order enum",
  words: &["crate", "fields", "of"],
  again: &[],
};

const ORDER_VARIANT: Place = Place {
  on: "a variant of an order",
  words: &["at", "desc", "nulls"],
  again: &[],
};

const ORDER_STRUCT: Place = Place {
  on: "an order",
  words: &["crate", "of"],
  again: &[],
};

const ORDER_FIELD: Place = Place {
  on: "a field of an order",
  words: &["skip"],
  again: &[],
};

/// All of its places.
#[cfg(test)]
pub(crate) const PLACES: &[Place] = &[ORDER_ENUM, ORDER_VARIANT, ORDER_STRUCT, ORDER_FIELD];

struct EnumParts {
  head: Head,
  of: Path,
  arms: Vec<OrderArm>,
}

struct OrderArm {
  cfgs: Vec<Attribute>,
  variant: Ident,
  at: TokenStream,
  at_span: Span,
  desc: bool,
  nulls: Option<NullPlace>,
}

struct StructParts {
  head: Head,
  of: Path,
  field: Ident,
  direction: Option<Ident>,
  nulls: Option<Ident>,
}

/// `#[derive(cribble::OrderInput)]`: implements `From<Self> for cribble::SortKey<Of>` for an order
/// enum or an order struct.
///
/// The words are those that `cribble::OrderInput` describes. An error stands at the type, the word,
/// the variant or the field that is wrong.
pub fn derive_order_input(input: &DeriveInput) -> syn::Result<TokenStream> {
  match &input.data {
    Data::Enum(data) => derive_enum(input, &data.variants),
    Data::Struct(data) => derive_struct(input, &data.fields),
    Data::Union(_) => Err(Error::new_spanned(
      &input.ident,
      "an order is an enum of variants without data, or a struct with `field`, `direction` and `nulls`",
    )),
  }
}

/// Both `From<Enum> for SortKey<Of>` and `From<Struct> for SortKey<Of>`, from an [`OrderModel`].
pub fn order_input(model: &OrderModel, options: &Options) -> Result<Items, CodegenError> {
  let def = model.name();
  let of: Path = rust(def, "the path of a type", model.of())?;
  let enum_head = Head::new(model.field_enum(), &model.field_enum_path(), None)?;
  let struct_head = Head::new(def, &model.path(), None)?;
  let cribble = cribble(def, options)?;

  let mut arms = Vec::with_capacity(model.variants().len());
  for variant in model.variants() {
    let ident = raw_ident(model.field_enum(), "the name of a variant", variant.rust())?;
    let expr: Expr = rust(
      model.field_enum(),
      "a path expression",
      &variant.expression(),
    )?;
    arms.push(OrderArm {
      cfgs: Vec::new(),
      variant: ident,
      at: expr.to_token_stream(),
      at_span: Span::call_site(),
      desc: variant.is_descending(),
      nulls: variant.nulls(),
    });
  }

  let enum_tokens = write_enum(
    &EnumParts {
      head: enum_head,
      of: of.clone(),
      arms,
    },
    &cribble,
  );

  let (mut field, mut direction, mut nulls) = (None, None, None);
  for f in model.fields() {
    let ident = raw_ident(def, "the name of a field", f.rust())?;
    match f.rust() {
      "field" => field = Some(ident),
      "direction" => direction = Some(ident),
      "nulls" => nulls = Some(ident),
      other => {
        return Err(CodegenError::Rust(NotRust::new(
          def.to_owned(),
          "a field of an order",
          other.to_owned(),
        )));
      }
    }
  }
  let field = field.ok_or_else(|| {
    CodegenError::Rust(NotRust::new(
      def.to_owned(),
      "the `field` of an order",
      String::new(),
    ))
  })?;
  let struct_tokens = write_struct(
    &StructParts {
      head: struct_head,
      of,
      field,
      direction,
      nulls,
    },
    &cribble,
  );

  Ok(Items::new(
    quote! {
      #enum_tokens
      #struct_tokens
    },
    Vec::new(),
    Vec::new(),
  ))
}

fn derive_enum(
  input: &DeriveInput,
  variants: &syn::punctuated::Punctuated<Variant, syn::Token![,]>,
) -> syn::Result<TokenStream> {
  let (mut shared, mut errors) = (Shared::new(), Errors::default());
  let (mut of, mut holder) = (None, None);
  errors.keep(ORDER_ENUM.read(&input.attrs, |word, meta| {
    match word {
      "of" => of = Some(mod_path(meta, "of = Issue")?),
      "fields" => holder = Some(mod_path(meta, "fields = IssueFields")?),
      _ => shared.take(input, word, meta)?,
    }
    Ok(())
  }));
  if of.is_none() && errors.is_empty() {
    errors.add(Error::new_spanned(
      &input.ident,
      "an order names the entity it sorts: write `#[cribble(of = Issue)]`",
    ));
  }

  let mut raw_variants = Vec::new();
  let mut by_constant: BTreeMap<String, String> = BTreeMap::new();
  for variant in variants {
    if let Some(read) = errors.keep(read_variant(variant)) {
      if read.at.is_none() {
        let name = read.ident.unraw().to_string();
        let target = constant(&name);
        match by_constant.get(&target) {
          Some(first) if first != &name => errors.add(Error::new_spanned(
            &read.ident,
            format!(
              "`{name}` and `{first}` both look for `{target}`; write `#[cribble(at = ..)]` on one of them"
            ),
          )),
          Some(_) => {}
          None => {
            by_constant.insert(target, name);
          }
        }
      }
      raw_variants.push(read);
    }
  }
  errors.tell()?;

  let of = of.ok_or_else(|| {
    Error::new_spanned(
      &input.ident,
      "an order names the entity it sorts: write `#[cribble(of = Issue)]`",
    )
  })?;
  let holder = holder.unwrap_or_else(|| of.clone());
  let arms = raw_variants
    .into_iter()
    .map(|v| v.into_arm(&holder))
    .collect();
  Ok(write_enum(
    &EnumParts {
      head: shared.head(input),
      of,
      arms,
    },
    &shared.cribble(),
  ))
}

fn derive_struct(input: &DeriveInput, fields: &Fields) -> syn::Result<TokenStream> {
  let (mut shared, mut errors) = (Shared::new(), Errors::default());
  let mut of = None;
  errors.keep(ORDER_STRUCT.read(&input.attrs, |word, meta| {
    match word {
      "of" => of = Some(mod_path(meta, "of = Issue")?),
      _ => shared.take(input, word, meta)?,
    }
    Ok(())
  }));

  let named = match fields {
    Fields::Named(named) => Some(named),
    _ => {
      errors.add(Error::new_spanned(
        &input.ident,
        "an order is a struct with named fields: `field`, and `direction` and `nulls` if the client may say them",
      ));
      None
    }
  };

  if of.is_none() && errors.is_empty() {
    errors.add(Error::new_spanned(
      &input.ident,
      "an order names the entity it sorts: write `#[cribble(of = Issue)]`",
    ));
  }

  let (mut field_ident, mut direction, mut nulls) = (None, None, None);
  if let Some(named) = named {
    for f in &named.named {
      let ident = f
        .ident
        .clone()
        .expect("named fields always have an identifier");
      let Some(said) = errors.keep(ORDER_FIELD.read(&f.attrs, |_, _| Ok(()))) else {
        continue;
      };
      let name = ident.unraw().to_string();
      if let Some(at) = said.at("skip") {
        if matches!(name.as_str(), "field" | "direction" | "nulls") {
          errors.add(Error::new(
            at,
            format!("`skip` is for fields other than `{name}`"),
          ));
        }
        continue;
      }
      match name.as_str() {
        "field" => field_ident = Some(ident),
        "direction" => direction = Some(ident),
        "nulls" => nulls = Some(ident),
        _ => errors.add(Error::new_spanned(
          &ident,
          "an order takes `field`, `direction` and `nulls`; put `#[cribble(skip)]` on any other field",
        )),
      }
    }
    if field_ident.is_none() && errors.is_empty() {
      errors.add(Error::new_spanned(
        &input.ident,
        "an order needs a `field` naming what to sort by",
      ));
    }
  }
  errors.tell()?;

  let of = of.ok_or_else(|| {
    Error::new_spanned(
      &input.ident,
      "an order names the entity it sorts: write `#[cribble(of = Issue)]`",
    )
  })?;
  let field = field_ident.ok_or_else(|| {
    Error::new_spanned(
      &input.ident,
      "an order needs a `field` naming what to sort by",
    )
  })?;
  Ok(write_struct(
    &StructParts {
      head: shared.head(input),
      of,
      field,
      direction,
      nulls,
    },
    &shared.cribble(),
  ))
}

struct ReadVariant {
  ident: Ident,
  cfgs: Vec<Attribute>,
  at: Option<Expr>,
  desc: bool,
  nulls: Option<NullPlace>,
}

fn read_variant(variant: &Variant) -> syn::Result<ReadVariant> {
  if !matches!(variant.fields, Fields::Unit) {
    return Err(Error::new_spanned(
      &variant.fields,
      "a variant of an order holds no data: it names one member to sort by",
    ));
  }
  let cfgs: Vec<Attribute> = variant
    .attrs
    .iter()
    .filter(|a| a.path().is_ident("cfg"))
    .cloned()
    .collect();
  let (mut at, mut desc, mut nulls) = (None, false, None);
  ORDER_VARIANT.read(&variant.attrs, |word, meta| {
    match word {
      "at" => at = Some(value(meta, "at = Issue::TITLE")?),
      "desc" => desc = true,
      "nulls" => {
        let known = [("first", NullPlace::First), ("last", NullPlace::Last)];
        nulls = Some(one_of(meta, "`nulls = first` or `nulls = last`", &known)?);
      }
      _ => {}
    }
    Ok(())
  })?;
  Ok(ReadVariant {
    ident: variant.ident.clone(),
    cfgs,
    at,
    desc,
    nulls,
  })
}

impl ReadVariant {
  fn into_arm(self, holder: &Path) -> OrderArm {
    let Self {
      ident,
      cfgs,
      at,
      desc,
      nulls,
    } = self;
    let (at, at_span) = match at {
      Some(expr) => {
        let span = expr.span();
        (expr.to_token_stream(), span)
      }
      None => {
        let raw = ident.unraw().to_string();
        let span = pointing(ident.span());
        let name = Ident::new(&constant(&raw), span);
        let holder = placed(holder, span);
        (quote_spanned!(span=> #holder::#name), ident.span())
      }
    };
    OrderArm {
      cfgs,
      variant: ident,
      at,
      at_span,
      desc,
      nulls,
    }
  }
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

fn write_enum(parts: &EnumParts, cribble: &Path) -> TokenStream {
  let mut avoid = TokenStream::new();
  parts.head.path.to_tokens(&mut avoid);
  parts.head.generics.to_tokens(&mut avoid);
  parts.of.to_tokens(&mut avoid);
  cribble.to_tokens(&mut avoid);
  for arm in &parts.arms {
    arm.at.to_tokens(&mut avoid);
  }
  let by = fresh_ident("__by", &avoid);
  let path = &parts.head.path;
  let ty = parts.head.ty();
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  let of = &parts.of;
  let at = pointing(of.span());
  let (near, here) = (placed(cribble, at), placed(of, at));
  let check = quote_spanned!(at=>
    let _ = ::core::marker::PhantomData::<<#here as #near::Entity>::Key>;
  );
  let arms = parts.arms.iter().map(|arm| {
    let cfgs = &arm.cfgs;
    let variant = &arm.variant;
    let at = &arm.at;
    let span = pointing(arm.at_span);
    let dir = Ident::new(if arm.desc { "desc" } else { "asc" }, span);
    let key = quote_spanned!(span=> #at.#dir());
    let key = match arm.nulls {
      Some(NullPlace::First) => {
        let method = Ident::new("nulls_first", span);
        quote_spanned!(span=> #key.#method())
      }
      Some(NullPlace::Last) => {
        let method = Ident::new("nulls_last", span);
        quote_spanned!(span=> #key.#method())
      }
      _ => key,
    };
    quote! {
      #(#cfgs)*
      #path::#variant => #key,
    }
  });
  quote! {
    #[allow(deprecated)]
    const _: () = {
      #[automatically_derived]
      impl #params ::core::convert::From<#ty> for #cribble::SortKey<#of> #bounds {
        fn from(#by: #ty) -> Self {
          #check
          match #by {
            #(#arms)*
          }
        }
      }
    };
  }
}

fn write_struct(parts: &StructParts, cribble: &Path) -> TokenStream {
  let mut avoid = TokenStream::new();
  parts.head.path.to_tokens(&mut avoid);
  parts.head.generics.to_tokens(&mut avoid);
  parts.of.to_tokens(&mut avoid);
  cribble.to_tokens(&mut avoid);
  let by = fresh_ident("__by", &avoid);
  let ty = parts.head.ty();
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  let of = &parts.of;
  let at = pointing(of.span());
  let (near, here) = (placed(cribble, at), placed(of, at));
  let check = quote_spanned!(at=>
    let _ = ::core::marker::PhantomData::<<#here as #near::Entity>::Key>;
  );
  let field = &parts.field;
  let field_span = pointing(field.span());
  let by_field = placed(&by, field_span);
  let key = quote_spanned!(field_span=> <#cribble::SortKey<#of> as ::core::convert::From<_>>::from(#by_field.#field));
  let direction = match &parts.direction {
    Some(ident) => {
      let span = pointing(ident.span());
      let by = placed(&by, span);
      quote_spanned!(span=> #by.#ident)
    }
    None => quote!(#cribble::input::Presence::Absent),
  };
  let nulls = match &parts.nulls {
    Some(ident) => {
      let span = pointing(ident.span());
      let by = placed(&by, span);
      quote_spanned!(span=> #by.#ident)
    }
    None => quote!(#cribble::input::Presence::Absent),
  };
  quote! {
    #[allow(deprecated)]
    const _: () = {
      #[automatically_derived]
      impl #params ::core::convert::From<#ty> for #cribble::SortKey<#of> #bounds {
        fn from(#by: #ty) -> Self {
          #check
          #key.sorted(#direction, #nulls)
        }
      }
    };
  }
}
