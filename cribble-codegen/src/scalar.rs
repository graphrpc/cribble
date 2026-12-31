//! The items of a scalar: an enum, a type over one other, a set of flags.
use crate::{
  CodegenError, Items,
  head::{Head, cribble, placed, pointing, rust},
};
use cribble_model::{EnumModel, EnumValue, NewtypeModel, Ops, Options, Store, Words};
use proc_macro2::{Literal, Span, TokenStream};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use syn::{Ident, Member, Path, Type, Visibility, parse_quote, spanned::Spanned};

mod read;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use read::PLACES;
pub use read::derive_scalar;

/// What an enum's items are written with, beside its model.
struct EnumParts {
  head: Head,
  /// The variants, in the order of the model's values.
  variants: Vec<Ident>,
  /// The catch-all, and the type inside it.
  unknown: Option<(Ident, Type)>,
}

/// What a newtype's items are written with, beside its model.
struct NewtypeParts {
  head: Head,
  /// The field that holds the value, and its type.
  field: (Member, Type),
  /// The type that speaks for it, `as = Path`.
  codec: Option<Type>,
  /// The other fields, and where it is said that they are left out.
  skipped: Vec<(Member, Span)>,
  /// The constants of its flags: who sees them, their names.
  flags: (Visibility, Vec<Ident>),
  /// Where the word stands that says what may be asked.
  asked: Span,
  /// Where the word stands that says that all bits are used.
  all_bits: Span,
}

impl NewtypeParts {
  /// Where the type stands that speaks for the value.
  fn at(&self) -> Span {
    pointing(self.codec.as_ref().unwrap_or(&self.field.1).span())
  }
}

/// The items that make an enum a scalar: `Scalar`, with the enum's names and numbers, and `LiftIn`.
pub fn scalar_enum(model: &EnumModel, options: &Options) -> Result<Items, CodegenError> {
  model.check()?;
  let of = model.name();
  let variant = |v: &EnumValue| rust(of, "the name of a variant", v.variant());
  let unknown = match model.unknown() {
    None => None,
    Some(u) => Some((
      rust(of, "the name of a variant", u.variant())?,
      rust(of, "a type", u.rust())?,
    )),
  };
  let parts = EnumParts {
    head: Head::new(of, &model.path(), model.allocator())?,
    variants: model
      .values()
      .iter()
      .map(variant)
      .collect::<Result<_, _>>()?,
    unknown,
  };
  let tokens = write_enum(model, &parts, &cribble(of, options)?);
  Ok(Items::new(tokens, Vec::new(), Vec::new()))
}

/// The items that make a type over one other a scalar: `Scalar`, `LiftIn`, and `Borrows` where it
/// says so. A set of flags has a constant for each flag too.
pub fn scalar_newtype(model: &NewtypeModel, options: &Options) -> Result<Items, CodegenError> {
  model.check()?;
  let of = model.name();
  let skipped = |text: &String| Ok((rust(of, "the name of a field", text)?, Span::call_site()));
  let codec = match model.words() {
    Some(Words::As(codec)) => Some(rust(of, "a type", codec)?),
    _ => None,
  };
  let vis = if options.private() {
    parse_quote!(pub(crate))
  } else {
    parse_quote!(pub)
  };
  let flags = model.flags().iter();
  let flags = flags.map(|f| rust(of, "the name of a constant", f.name()));
  let parts = NewtypeParts {
    head: Head::new(of, &model.path(), model.allocator())?,
    field: (
      rust(of, "the name of a field", model.field())?,
      rust(of, "a type", model.inside())?,
    ),
    codec,
    skipped: model
      .skipped()
      .iter()
      .map(skipped)
      .collect::<Result<_, CodegenError>>()?,
    flags: (vis, flags.collect::<Result<_, _>>()?),
    asked: Span::call_site(),
    all_bits: Span::call_site(),
  };
  let tokens = write_newtype(model, &parts, &cribble(of, options)?);
  Ok(Items::new(tokens, Vec::new(), parts.flags.1))
}

/// The type in `cribble::ops` for a word that stands there.
pub(crate) fn operators(ops: Ops, cribble: &Path, at: Span) -> TokenStream {
  let name = match ops {
    Ops::Opaque => "Opaque",
    Ops::Equal => "Equal",
    Ops::Ordered => "Ordered",
    Ops::Textual => "Textual",
    _ => "Flags",
  };
  let at = pointing(at);
  let (cribble, name) = (placed(cribble, at), Ident::new(name, at));
  quote_spanned!(at=> #cribble::ops::#name)
}

fn write_enum(model: &EnumModel, parts: &EnumParts, cribble: &Path) -> TokenStream {
  let check = parts.head.allocator_check();
  let meta = enum_meta(model, parts, cribble);
  let scalar = enum_scalar(model, parts, cribble);
  let lift = enum_lift(model, parts, cribble);
  let own = own_values(&parts.head, cribble);
  quote! {
    #[allow(deprecated)]
    const _: () = {
      #check
      #meta
      #scalar
      #lift
      #own
    };
  }
}

/// What stands once: the names and the numbers.
fn enum_meta(model: &EnumModel, parts: &EnumParts, cribble: &Path) -> TokenStream {
  let was = |names: &[String]| (!names.is_empty()).then(|| quote!(.with_was(&[#(#names),*])));
  let values = model.values().iter().map(|v| {
    let (name, was) = (v.name(), was(v.was()));
    let number = v.number().map(|n| quote!(.with_number(#n)));
    quote!(#cribble::enums::EnumValue::new(#name) #was #number)
  });
  let make = match model.store() {
    Some(Store::Number) => quote!(by_number),
    _ => quote!(by_name),
  };
  let (name, was, alias) = (model.name(), was(model.was()), parts.head.alias());
  let open = parts.unknown.as_ref();
  let open = open.map(|(_, ty)| quote_spanned!(pointing(ty.span())=> .with_unknown::<#ty>()));
  quote! {
    const __NAMES: &#cribble::EnumMeta = {
      #alias
      &#cribble::EnumMeta::#make(#name, &[#(#values),*]) #was #open
    };
  }
}

/// Out of a value.
fn enum_scalar(model: &EnumModel, parts: &EnumParts, cribble: &Path) -> TokenStream {
  let by_number = model.store() == Some(Store::Number);
  let (kind, lent) = if by_number {
    (quote!(Number), quote!(#cribble::Number<'_>))
  } else {
    (quote!(Text), quote!(&str))
  };
  let ops = operators(model.ops(), cribble, Span::call_site());
  let known = parts
    .variants
    .iter()
    .zip(model.values())
    .map(|(variant, v)| {
      let lowered = match v.number().filter(|_| by_number) {
        Some(n) => {
          let n = Literal::i128_unsuffixed(n.into());
          quote!(#cribble::Number::int(#n))
        }
        None => {
          let name = v.name();
          quote!(#name)
        }
      };
      quote!(Self::#variant => #lowered,)
    });
  let (unknown, storable) = match &parts.unknown {
    None => (None, None),
    Some((variant, ty)) => {
      let (lowered, storable) = catch_all(model, variant, ty, cribble);
      (Some(lowered), storable)
    }
  };
  // the numbers of its values, and of a catch-all, are a `u32`
  let holds =
    by_number.then(|| quote!(const HOLDS: #cribble::Holds = #cribble::Holds::unsigned(32);));
  let ty = parts.head.ty();
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  quote! {
    #[automatically_derived]
    impl #params #cribble::Scalar for #ty #bounds {
      type Value = Self;
      type Kind = #cribble::kind::#kind;
      type Ops = #ops;
      const LENGTH: #cribble::Length = __NAMES.length();
      #holds
      const ENUM: ::core::option::Option<&'static #cribble::EnumMeta> =
        ::core::option::Option::Some(__NAMES);

      fn lower(__value: &Self) -> #lent {
        match __value {
          #(#known)*
          #unknown
        }
      }

      #storable
    }
  }
}

/// A catch-all in its two places: what `lower` gives for it, and why it cannot be stored.
fn catch_all(
  model: &EnumModel,
  variant: &Ident,
  ty: &Type,
  cribble: &Path,
) -> (TokenStream, Option<TokenStream>) {
  let (name, at) = (model.name(), pointing(ty.span()));
  let cribble = placed(cribble, at);
  if model.store() == Some(Store::Number) {
    let lowered = quote_spanned! {at=>
      Self::#variant(__held) => {
        let __number = <#ty as #cribble::enums::UnknownNumber>::number(__held);
        #cribble::Number::int(__number as i128)
      }
    };
    let storable = quote_spanned! {at=>
      fn storable(__value: &Self) -> ::core::result::Result<(), #cribble::Unstorable> {
        match __value {
          Self::#variant(__held) => {
            let __number = <#ty as #cribble::enums::UnknownNumber>::number(__held);
            match __NAMES.lift(#cribble::ValueRef::Number(#cribble::Number::int(__number as i128))) {
              ::core::result::Result::Ok(#cribble::enums::Meant::Value(__i)) => {
                ::core::result::Result::Err(#cribble::Unstorable::known(
                  #name,
                  __NAMES.values()[__i].name(),
                ))
              }
              _ => ::core::result::Result::Ok(()),
            }
          }
          _ => ::core::result::Result::Ok(()),
        }
      }
    };
    return (lowered, Some(storable));
  }
  let lowered = quote_spanned! {at=>
    Self::#variant(__held) => match <#ty as #cribble::enums::Unknown>::held(__held) {
      #cribble::enums::Held::Name(__name) => __name,
      #cribble::enums::Held::Number(_) => #cribble::enums::NO_NAME,
    },
  };
  let storable = quote_spanned! {at=>
    fn storable(__value: &Self) -> ::core::result::Result<(), #cribble::Unstorable> {
      match __value {
        Self::#variant(__held) => match <#ty as #cribble::enums::Unknown>::held(__held) {
          #cribble::enums::Held::Name(__held) => {
            match __NAMES.read(#cribble::ValueRef::Text(__held)) {
              ::core::result::Result::Ok(#cribble::enums::Meant::Value(__i)) => {
                ::core::result::Result::Err(#cribble::Unstorable::known(
                  #name,
                  __NAMES.values()[__i].name(),
                ))
              }
              _ => ::core::result::Result::Ok(()),
            }
          }
          #cribble::enums::Held::Number(__number) => {
            ::core::result::Result::Err(#cribble::Unstorable::no_name(#name, __number))
          }
        },
        _ => ::core::result::Result::Ok(()),
      }
    }
  };
  (lowered, Some(storable))
}

/// And back.
fn enum_lift(model: &EnumModel, parts: &EnumParts, cribble: &Path) -> TokenStream {
  let ty = parts.head.ty();
  let (mut generics, alloc) = parts.head.making();
  let unknown = parts.unknown.as_ref().map(|(variant, inside)| {
    let at = pointing(inside.span());
    let cribble = placed(cribble, at);
    if model.store() == Some(Store::Number) {
      return quote_spanned! {at=>
        #cribble::enums::Meant::Unknown(#cribble::enums::Held::Number(__number)) => {
          let __held = <#inside as #cribble::enums::UnknownNumber>::from_number(__number);
          ::core::result::Result::Ok(<#ty>::#variant(__held))
        }
      };
    }
    if parts.head.allocator.is_none() {
      let bound = quote_spanned!(at=> #inside: #cribble::enums::UnknownIn<#alloc>);
      let bounds = generics.make_where_clause();
      bounds.predicates.push(parse_quote!(#bound));
    }
    quote_spanned! {at=>
      #cribble::enums::Meant::Unknown(#cribble::enums::Held::Name(__name)) => {
        <#inside as #cribble::enums::UnknownIn<#alloc>>::from_name_in(__name, __alloc)?
          .map(<#ty>::#variant)
          .ok_or(#cribble::BadValue::Unknown(__NAMES))
      }
    }
  });
  let known = parts.variants.iter().enumerate().map(|(i, variant)| {
    let i = Literal::usize_unsuffixed(i);
    quote!(#cribble::enums::Meant::Value(#i) => ::core::result::Result::Ok(<#ty>::#variant),)
  });
  let (params, _, bounds) = generics.split_for_impl();
  let made = quote!(::core::result::Result<#ty, #cribble::BadValue>);
  quote! {
    fn __made #params(
      __meant: #cribble::enums::Meant<'_>,
      __alloc: &#alloc,
    ) -> #made #bounds {
      match __meant {
        #(#known)*
        #unknown
        _ => ::core::result::Result::Err(#cribble::BadValue::Unknown(__NAMES)),
      }
    }

    #[automatically_derived]
    impl #params #cribble::LiftIn<#alloc> for #ty #bounds {
      fn lift_in(__v: #cribble::ValueRef<'_>, __alloc: &#alloc) -> #made {
        __made(__NAMES.lift(__v)?, __alloc)
      }

      fn read_in(__v: #cribble::ValueRef<'_>, __alloc: &#alloc) -> #made {
        __made(__NAMES.read(__v)?, __alloc)
      }
    }
  }
}

/// A scalar borrows its own values, and one over an allocator from any other memory.
fn own_values(head: &Head, cribble: &Path) -> TokenStream {
  let ty = head.ty();
  let own = || (head.generics.clone(), ty.clone());
  let (generics, other) = head.twice().unwrap_or_else(own);
  let (params, _, bounds) = generics.split_for_impl();
  quote! {
    #[automatically_derived]
    #[allow(deprecated)]
    impl #params #cribble::Borrows<#other> for #ty #bounds {
      fn lower_borrowed(__v: &#other) -> <Self::Kind as #cribble::Kind>::Ref<'_> {
        <#other as #cribble::Scalar>::lower(__v)
      }

      fn storable_borrowed(__v: &#other) -> ::core::result::Result<(), #cribble::Unstorable> {
        <#other as #cribble::Scalar>::storable(__v)
      }
    }
  }
}

fn write_newtype(model: &NewtypeModel, parts: &NewtypeParts, cribble: &Path) -> TokenStream {
  let (field, inside) = &parts.field;
  let at = parts.at();
  let (near, head) = (placed(cribble, at), &parts.head);
  // who speaks for the value inside: its own type, cribble's `Blob`, or the type that `as` names
  let (speaks, open) = match (&parts.codec, model.words()) {
    (Some(codec), _) => (quote!(#codec), head.is_open(codec)),
    (None, Some(Words::Bytes)) => (quote_spanned!(at=> #near::Blob<#inside>), false),
    _ => (quote!(#inside), head.is_open(inside)),
  };
  let flags = write_flags(model, parts);
  let scalar = newtype_scalar(model, parts, cribble, &speaks);
  let all_bits = model.uses_all_bits().then(|| read_once(head, cribble));

  let ty = head.ty();
  let (mut generics, alloc) = head.making();
  if head.allocator.is_none() {
    let bound = quote_spanned!(at=> #speaks: #near::LiftIn<#alloc, Value = #inside>);
    let bounds = generics.make_where_clause();
    bounds.predicates.push(parse_quote!(#bound));
  }
  let (params, _, bounds) = generics.split_for_impl();
  let of = quote_spanned!(at=> <#speaks as #near::Scalar>);
  let back = ["lift_in", "read_in"].map(|name| {
    let name = format_ident!("{name}");
    let made = quote_spanned!(at=> <#speaks as #near::LiftIn<#alloc>>::#name(__v, __alloc)?);
    let body = if model.flags().is_empty() {
      construct(field, &made, &parts.skipped)
    } else {
      let check = within_mask(&of, quote!(&__raw), model.mask(), cribble, at);
      let built = construct(field, &quote!(__raw), &parts.skipped);
      quote! {
        let __raw = #made;
        if !#check {
          return ::core::result::Result::Err(#cribble::BadValue::Range);
        }
        #built
      }
    };
    quote! {
      fn #name(
        __v: #cribble::ValueRef<'_>,
        __alloc: &#alloc,
      ) -> ::core::result::Result<Self, #cribble::BadValue> {
        #body
      }
    }
  });
  // what a parameter borrows may be the type itself, for all that the compiler can tell
  let both = open && model.borrows_inner();
  let own = (!both).then(|| own_values(head, cribble));
  let inner = model
    .borrows_inner()
    .then(|| inner_values(head, cribble, &speaks));
  let check = head
    .allocator_check()
    .map(|check| quote!(const _: () = { #check };));
  quote! {
    #check
    #flags
    #scalar
    #all_bits

    #[automatically_derived]
    #[allow(deprecated)]
    impl #params #cribble::LiftIn<#alloc> for #ty #bounds {
      #(#back)*
    }

    #own
    #inner
  }
}

/// Reads what a type holds beside it, so that a wrong word is told there and not where a row holds the
/// type. Of one with a parameter only a row can tell.
fn read_once(head: &Head, cribble: &Path) -> Option<TokenStream> {
  let (path, alias) = (&head.path, head.alias());
  head.is_one().then(|| {
    quote! {
      #[allow(deprecated)]
      const _: #cribble::Holds = {
        #alias
        <#path as #cribble::Scalar>::HOLDS
      };
    }
  })
}

/// Out of a value: what its inside says, but where its own words say less.
fn newtype_scalar(
  model: &NewtypeModel,
  parts: &NewtypeParts,
  cribble: &Path,
  speaks: &TokenStream,
) -> TokenStream {
  let (field, at) = (&parts.field.0, parts.at());
  let near = placed(cribble, at);
  let of = quote_spanned!(at=> <#speaks as #near::Scalar>);
  let lowered = quote_spanned!(at=> #of::lower(&__value.#field));
  let (ops, holds, storable) = if model.flags().is_empty() {
    let ops = model.ops().map(|ops| operators(ops, cribble, parts.asked));
    let mut holds = quote!(#of::HOLDS);
    if model.uses_all_bits() {
      // a call by its path, which stands at the word as a whole
      let at = pointing(parts.all_bits);
      let cribble = placed(cribble, at);
      holds = quote_spanned!(at=> #cribble::Holds::with_all_bits(#holds))
    }
    (
      ops.unwrap_or_else(|| quote!(#of::Ops)),
      holds,
      quote_spanned!(at=> #of::storable(&__value.#field)),
    )
  } else {
    let mask = model.mask();
    let name = model.name().strip_prefix("r#").unwrap_or(model.name());
    let check = within_mask(&of, quote!(&__value.#field), mask, cribble, at);
    (
      operators(Ops::Flags, cribble, parts.asked),
      quote!(#cribble::Holds::flags(#mask)),
      quote_spanned! {at=>
        #of::storable(&__value.#field)?;
        if #check {
          ::core::result::Result::Ok(())
        } else {
          ::core::result::Result::Err(#cribble::Unstorable::undeclared_bits(#name))
        }
      },
    )
  };
  let (fewer, names) = held(model, parts, cribble, speaks, quote!(#of::ENUM));
  let ty = parts.head.ty();
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  quote! {
    #fewer

    #[automatically_derived]
    #[allow(deprecated)]
    impl #params #cribble::Scalar for #ty #bounds {
      type Value = Self;
      type Kind = #of::Kind;
      type Ops = #ops;
      const HOLDS: #cribble::Holds = #holds;
      const LENGTH: #cribble::Length = #of::LENGTH;
      const ENUM: ::core::option::Option<&'static #cribble::EnumMeta> = #names;

      fn lower(__value: &Self) -> <Self::Kind as #cribble::Kind>::Ref<'_> {
        #lowered
      }

      fn storable(__value: &Self) -> ::core::result::Result<(), #cribble::Unstorable> {
        #storable
      }
    }
  }
}

/// Whether the lowered integer has no bit outside `mask`. Zero is always within any mask.
fn within_mask(
  of: &TokenStream,
  value: TokenStream,
  mask: u64,
  cribble: &Path,
  at: Span,
) -> TokenStream {
  let near = placed(cribble, at);
  let forbidden = !mask;
  quote_spanned! {at=>
    match ::core::convert::Into::<#near::ValueRef<'_>>::into(#of::lower(#value)) {
      #near::ValueRef::Number(__n) => __n
        .integer()
        .and_then(|__bits| <u64 as ::core::convert::TryFrom<i128>>::try_from(__bits).ok())
        .is_some_and(|__bits| __bits & #forbidden == 0),
      _ => false,
    }
  }
}

/// `ops` says what the inside has, or fewer. That is told once, beside the type, or, where the type
/// has a parameter, with its `names`, which its metadata is made of.
fn held(
  model: &NewtypeModel,
  parts: &NewtypeParts,
  cribble: &Path,
  speaks: &TokenStream,
  names: TokenStream,
) -> (Option<TokenStream>, TokenStream) {
  if model.ops().is_none() {
    return (None, names);
  }
  let (head, at) = (&parts.head, pointing(parts.asked));
  let near = placed(cribble, at);
  let fewer = |ty: TokenStream| quote_spanned!(at=> #near::ops::fewer::<#ty, #speaks>());
  if !head.is_one() {
    let fewer = fewer(quote!(Self));
    return (None, quote!({ #fewer; #names }));
  }
  let fewer = fewer(head.path.to_token_stream());
  let fewer = match head.alias() {
    Some(alias) => quote!({ #alias #fewer }),
    None => fewer,
  };
  let once = quote! {
    #[allow(deprecated)]
    const _: () = #fewer;
  };
  (Some(once), names)
}

/// Builds `Self` from the lifted value and any skipped fields.
///
/// Contiguous unnamed fields (`0..n`) use tuple syntax `Self(..)` so generated files stay free of
/// `clippy::init_numbered_fields`. With skipped fields, the lifted value is bound first so `?`
/// still returns before any `Default::default()` runs.
fn construct(field: &Member, made: &TokenStream, skipped: &[(Member, Span)]) -> TokenStream {
  let mut indexed = Vec::new();
  if let Member::Unnamed(at) = field {
    indexed.push((at.index, None));
    for (member, span) in skipped {
      if let Member::Unnamed(at) = member {
        indexed.push((at.index, Some(*span)));
      } else {
        indexed.clear();
        break;
      }
    }
  }
  indexed.sort_by_key(|(i, _)| *i);
  let contiguous = !indexed.is_empty()
    && indexed
      .iter()
      .enumerate()
      .all(|(place, (index, _))| usize::try_from(*index) == Ok(place));
  if contiguous {
    if skipped.is_empty() {
      return quote!(::core::result::Result::Ok(Self(#made)));
    }
    let args = indexed.into_iter().map(|(_, at)| match at {
      None => quote!(__value),
      Some(at) => quote_spanned!(pointing(at)=> ::core::default::Default::default()),
    });
    return quote! {
      let __value = #made;
      ::core::result::Result::Ok(Self(#(#args),*))
    };
  }
  let skipped = skipped.iter().map(|(field, at)| {
    let default = quote_spanned!(pointing(*at)=> ::core::default::Default::default());
    quote!(#field: #default,)
  });
  quote! {
    ::core::result::Result::Ok(Self {
      #field: #made,
      #(#skipped)*
    })
  }
}

/// A constant for each flag.
fn write_flags(model: &NewtypeModel, parts: &NewtypeParts) -> Option<TokenStream> {
  let (vis, names) = &parts.flags;
  if names.is_empty() {
    return None;
  }
  let (field, _) = &parts.field;
  let ty = parts.head.ty();
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  let constants = names.iter().zip(model.flags()).map(|(name, flag)| {
    let doc = format!("The flag `{}`, `{:#x}`.", flag.name(), flag.bits());
    let mut bits = Literal::u64_unsuffixed(flag.bits());
    bits.set_span(name.span());
    let value = match field {
      Member::Unnamed(at) if at.index == 0 => quote!(Self(#bits)),
      _ => quote!(Self { #field: #bits }),
    };
    quote! {
      #[doc = #doc]
      #vis const #name: Self = #value;
    }
  });
  // whoever declares a flag need not name it in code
  Some(quote! {
    #[allow(dead_code, deprecated)]
    impl #params #ty #bounds {
      #(#constants)*
    }
  })
}

/// `borrows = inner`: what is borrowed for the inside stands for a value of the type.
fn inner_values(head: &Head, cribble: &Path, speaks: &TokenStream) -> TokenStream {
  let ty = head.ty();
  let mut generics = head.generics.clone();
  let of = format_ident!("__V");
  generics
    .params
    .push(parse_quote!(#of: ?::core::marker::Sized));
  let bounds = generics.make_where_clause();
  bounds
    .predicates
    .push(parse_quote!(#speaks: #cribble::Borrows<#of>));
  let (params, _, bounds) = generics.split_for_impl();
  quote! {
    #[automatically_derived]
    #[allow(deprecated)]
    impl #params #cribble::Borrows<#of> for #ty #bounds {
      fn lower_borrowed(__v: &#of) -> <Self::Kind as #cribble::Kind>::Ref<'_> {
        <#speaks as #cribble::Borrows<#of>>::lower_borrowed(__v)
      }

      fn storable_borrowed(__v: &#of) -> ::core::result::Result<(), #cribble::Unstorable> {
        <#speaks as #cribble::Borrows<#of>>::storable_borrowed(__v)
      }
    }
  }
}
