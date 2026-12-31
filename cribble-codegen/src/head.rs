//! The type that items are written for: how it is named, and its parameters.
use crate::{CodegenError, NotRust};
use cribble_model::{AllocatorParam, Options};
use proc_macro2::{Group, Span, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::{
  GenericParam, Generics, Ident, Path, Type, TypePath,
  parse::{Parse, Parser},
  parse_quote,
};

/// Reads one text of a model as Rust.
pub(crate) fn rust<T: Parse>(
  definition: &str,
  place: &'static str,
  text: &str,
) -> Result<T, CodegenError> {
  syn::parse_str(text)
    .map_err(|_| CodegenError::Rust(NotRust::new(definition.to_owned(), place, text.to_owned())))
}

/// Where what is written points, if a mistake in it is one of what the user wrote there. Its names
/// are the derive's own still: a type that a macro hands on does not see the names in that macro.
pub(crate) fn pointing(at: Span) -> Span {
  Span::call_site().located_at(at)
}

/// The same tokens, as if they stood there: then every part of what is written with them points at
/// that one place, and the compiler tells a mistake there once.
pub(crate) fn placed(what: &impl ToTokens, at: Span) -> TokenStream {
  let there = |mut token: TokenTree| {
    token.set_span(token.span().located_at(at));
    token
  };
  what.to_token_stream().into_iter().map(there).collect()
}

/// The same tokens with `name` in place of `own`, at the place of each. A group without one is left
/// as it is, with its own place.
pub(crate) fn renamed(tokens: TokenStream, own: &str, name: &Ident) -> TokenStream {
  let there = |token: TokenTree| match token {
    TokenTree::Ident(of) if of == own => {
      let mut name = name.clone();
      name.set_span(name.span().located_at(of.span()));
      name.into()
    }
    TokenTree::Group(of) if of.to_string().contains(own) => {
      let mut named = Group::new(of.delimiter(), renamed(of.stream(), own, name));
      named.set_span(of.span());
      named.into()
    }
    token => token,
  };
  tokens.into_iter().map(there).collect()
}

/// The path that cribble's items are written with.
pub(crate) fn cribble(definition: &str, options: &Options) -> Result<Path, CodegenError> {
  Path::parse_mod_style
    .parse_str(options.cribble())
    .map_err(|_| {
      let text = options.cribble().to_owned();
      CodegenError::Rust(NotRust::new(definition.to_owned(), "a path", text))
    })
}

/// A type's name and parameters.
pub(crate) struct Head {
  /// The name, or a path to it, without parameters.
  pub(crate) path: Path,
  /// The parameters, as the type declares them.
  pub(crate) generics: Generics,
  /// The one that names its memory, with its default.
  pub(crate) allocator: Option<(Ident, Type)>,
}

impl Head {
  /// Of a model's texts.
  pub(crate) fn new(
    definition: &str,
    path: &str,
    allocator: Option<&AllocatorParam>,
  ) -> Result<Self, CodegenError> {
    let mut generics = Generics::default();
    let allocator = match allocator {
      None => None,
      Some(of) => {
        let name: Ident = rust(definition, "the name of a parameter", of.name())?;
        let default: Type = rust(definition, "a type", of.default())?;
        generics
          .params
          .push(parse_quote!(#name: ::core::alloc::Allocator = #default));
        Some((name, default))
      }
    };
    Ok(Self {
      path: rust(definition, "the path of a type", path)?,
      generics,
      allocator,
    })
  }

  /// Whether it has no parameter but the one that names its memory: then its path alone is a type,
  /// at that one's default.
  pub(crate) fn is_one(&self) -> bool {
    self.generics.params.len() == usize::from(self.allocator.is_some())
  }

  /// The type, with its own parameters.
  pub(crate) fn ty(&self) -> TokenStream {
    let (_, args, _) = self.generics.split_for_impl();
    let path = &self.path;
    quote!(#path #args)
  }

  /// Whether that type is one of the parameters, or what a trait names for one: then the compiler does
  /// not know which traits it has not.
  pub(crate) fn is_open(&self, ty: &Type) -> bool {
    match ty {
      Type::Group(of) => self.is_open(&of.elem),
      Type::Paren(of) => self.is_open(&of.elem),
      Type::Path(TypePath {
        qself: Some(of), ..
      }) => self.is_open(&of.ty),
      Type::Path(TypePath { path, .. }) => {
        let first = path.segments.first().map(|s| &s.ident);
        self.generics.type_params().any(|p| Some(&p.ident) == first)
      }
      _ => false,
    }
  }

  /// The parameters of an `impl` that makes values in the memory of some allocator, and its name:
  /// the type's own one, which can then be cloned, or one more.
  pub(crate) fn making(&self) -> (Generics, Ident) {
    let mut generics = self.generics.clone();
    match &self.allocator {
      Some((name, _)) => {
        for p in generics.type_params_mut().filter(|p| p.ident == *name) {
          p.bounds.push(parse_quote!(::core::clone::Clone));
        }
        (generics, name.clone())
      }
      None => {
        let name = format_ident!("__A");
        generics.params.push(parse_quote!(#name));
        (generics, name)
      }
    }
  }

  /// The parameters of an `impl` over two memories, and the type in the second one, which every
  /// bound on the first holds for too. `None` where the type names no memory.
  pub(crate) fn twice(&self) -> Option<(Generics, TokenStream)> {
    let (name, _) = self.allocator.as_ref()?;
    let other = format_ident!("__B");
    let mut generics = self.generics.clone();
    generics.params.push(parse_quote!(#other));
    let bounded = self.generics.type_params().filter(|p| !p.bounds.is_empty());
    let of_types = bounded.map(|p| {
      let (ty, bounds) = (&p.ident, &p.bounds);
      quote!(#ty: #bounds)
    });
    let clause = self.generics.where_clause.iter();
    let of_clause = clause.flat_map(|clause| clause.predicates.iter().map(|p| quote!(#p)));
    let clause = generics.make_where_clause();
    for bound in of_types.chain(of_clause) {
      let there = renamed(bound.clone(), &name.to_string(), &other);
      if there.to_string() != bound.to_string() {
        clause.predicates.push(parse_quote!(#there));
      }
    }
    let args = self.generics.params.iter().map(|p| match p {
      GenericParam::Type(p) if p.ident == *name => other.to_token_stream(),
      GenericParam::Type(p) => p.ident.to_token_stream(),
      GenericParam::Const(p) => p.ident.to_token_stream(),
      GenericParam::Lifetime(p) => p.lifetime.to_token_stream(),
    });
    let path = &self.path;
    Some((generics, quote!(#path<#(#args),*>)))
  }

  /// `type A = Global;`, for what stands once for every memory: a type inside may name the
  /// parameter as it is written.
  pub(crate) fn alias(&self) -> Option<TokenStream> {
    let (name, default) = self.allocator.as_ref()?;
    Some(quote! {
      #[allow(dead_code)]
      type #name = #default;
    })
  }
}
