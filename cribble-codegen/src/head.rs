//! The type that items are written for: how it is named, and its parameters.
use crate::{CodegenError, NotRust};
use cribble_model::{AllocatorParam, Options};
use proc_macro2::{Group, Spacing, Span, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use std::collections::BTreeSet;
use syn::{
  AngleBracketedGenericArguments, Expr, GenericArgument, GenericParam, Generics, Ident, Path,
  PathArguments, PathSegment, QSelf, ReturnType, Type, TypeParamBound, TypePath, WherePredicate,
  ext::IdentExt,
  parse::{Parse, Parser},
  parse_quote, parse_quote_spanned, parse2,
};

#[cfg(test)]
mod tests;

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

/// Replaces `own` with `with` in type positions of `ty`, leaving associated type names untouched.
pub(crate) fn replace_in_type(ty: &mut Type, own: &str, with: &Type) -> bool {
  match ty {
    Type::Path(_) => replace_in_type_path(ty, own, with),
    Type::Reference(of) => replace_in_type(&mut of.elem, own, with),
    Type::Ptr(of) => replace_in_type(&mut of.elem, own, with),
    Type::Slice(of) => replace_in_type(&mut of.elem, own, with),
    Type::Array(of) => {
      let a = replace_in_type(&mut of.elem, own, with);
      let b = replace_in_const(&mut of.len, own, with);
      a || b
    }
    Type::FnPtr(of) => {
      let mut hit = of.inputs.iter_mut().fold(false, |hit, arg| {
        replace_in_type(&mut arg.ty, own, with) | hit
      });
      if let ReturnType::Type(_, out) = &mut of.output {
        hit |= replace_in_type(out, own, with);
      }
      hit
    }
    Type::Paren(of) => replace_in_type(&mut of.elem, own, with),
    Type::Group(of) => replace_in_type(&mut of.elem, own, with),
    Type::Tuple(of) => of
      .elems
      .iter_mut()
      .fold(false, |hit, elem| replace_in_type(elem, own, with) | hit),
    Type::TraitObject(of) => of
      .bounds
      .iter_mut()
      .fold(false, |hit, b| replace_in_bound(b, own, with) | hit),
    Type::ImplTrait(of) => of
      .bounds
      .iter_mut()
      .fold(false, |hit, b| replace_in_bound(b, own, with) | hit),
    _ => false,
  }
}

fn placed_type(ty: &Type, at: Span) -> Type {
  parse2(placed(ty, at)).unwrap_or_else(|_| ty.clone())
}

fn bare_ident(ty: &Type) -> Option<&Ident> {
  let Type::Path(tp) = ty else {
    return None;
  };
  if tp.qself.is_none()
    && tp.path.leading_colon.is_none()
    && tp.path.segments.len() == 1
    && matches!(tp.path.segments[0].arguments, PathArguments::None)
  {
    Some(&tp.path.segments[0].ident)
  } else {
    None
  }
}

fn replace_in_type_path(ty: &mut Type, own: &str, with: &Type) -> bool {
  let Type::Path(tp) = ty else {
    return false;
  };
  let leads = tp.qself.is_none()
    && tp.path.leading_colon.is_none()
    && tp
      .path
      .segments
      .first()
      .is_some_and(|s| s.ident == own && matches!(s.arguments, PathArguments::None));
  if leads && tp.path.segments.len() == 1 {
    let span = tp.path.segments[0].ident.span();
    *ty = placed_type(with, span);
    return true;
  }
  if leads {
    let span = tp.path.segments[0].ident.span();
    for seg in tp.path.segments.iter_mut().skip(1) {
      replace_in_path_args(&mut seg.arguments, own, with);
    }
    if let Some(ident) = bare_ident(with) {
      let mut ident = ident.clone();
      ident.set_span(ident.span().located_at(span));
      tp.path.segments[0].ident = ident;
    } else {
      let rest = tp.path.segments.iter().skip(1).cloned().collect();
      tp.path.segments = rest;
      tp.path.leading_colon = Some(Default::default());
      tp.qself = Some(QSelf {
        lt_token: Default::default(),
        ty: Box::new(placed_type(with, span)),
        position: 0,
        as_token: None,
        gt_token: Default::default(),
      });
    }
    return true;
  }
  let mut hit = false;
  if let Some(qself) = &mut tp.qself {
    hit |= replace_in_type(&mut qself.ty, own, with);
  }
  for seg in &mut tp.path.segments {
    hit |= replace_in_path_args(&mut seg.arguments, own, with);
  }
  hit
}

/// Replaces `own` with `with` across a constant expression's tokens, leaving identifiers after
/// `.` or `::` untouched; `Self` in a const block names the outer type.
fn replace_in_const(expr: &mut Expr, own: &str, with: &Type) -> bool {
  if matches!(expr, Expr::Lit(_)) {
    return false;
  }
  let (tokens, hit) = replace_tokens(expr.to_token_stream(), own, with);
  if hit {
    *expr = parse2(tokens.clone()).unwrap_or(Expr::Verbatim(tokens));
  }
  hit
}

fn replace_tokens(tokens: TokenStream, own: &str, with: &Type) -> (TokenStream, bool) {
  let trees: Vec<TokenTree> = tokens.into_iter().collect();
  let (mut out, mut hit, mut skip, mut i) = (TokenStream::new(), false, false, 0);
  while i < trees.len() {
    match &trees[i] {
      TokenTree::Ident(id) if !skip && id == own => {
        let path_next = matches!(
          (trees.get(i + 1), trees.get(i + 2)),
          (Some(TokenTree::Punct(a)), Some(TokenTree::Punct(b)))
            if a.as_char() == ':' && a.spacing() == Spacing::Joint && b.as_char() == ':'
        );
        let span = id.span();
        if path_next && bare_ident(with).is_none() {
          let ty = placed(with, span);
          out.extend(quote_spanned!(span=> <#ty>));
        } else {
          out.extend(placed(with, span));
        }
        (hit, skip, i) = (true, false, i + 1);
      }
      TokenTree::Group(g) => {
        let (inner, sub) = replace_tokens(g.stream(), own, with);
        let mut rebuilt = Group::new(g.delimiter(), inner);
        rebuilt.set_span(g.span());
        out.extend([TokenTree::Group(rebuilt)]);
        (hit, skip, i) = (hit | sub, false, i + 1);
      }
      TokenTree::Punct(p)
        if p.as_char() == ':'
          && p.spacing() == Spacing::Joint
          && matches!(trees.get(i + 1), Some(TokenTree::Punct(b)) if b.as_char() == ':') =>
      {
        out.extend([trees[i].clone(), trees[i + 1].clone()]);
        (skip, i) = (true, i + 2);
      }
      token => {
        skip = matches!(token, TokenTree::Punct(p) if p.as_char() == '.');
        out.extend([token.clone()]);
        i += 1;
      }
    }
  }
  (out, hit)
}

fn replace_in_angle_args(
  args: &mut AngleBracketedGenericArguments,
  own: &str,
  with: &Type,
) -> bool {
  args.args.iter_mut().fold(false, |hit, arg| match arg {
    GenericArgument::Type(t) => replace_in_type(t, own, with) | hit,
    GenericArgument::Const(expr) => replace_in_const(expr, own, with) | hit,
    GenericArgument::AssocType(assoc) => {
      let a = assoc
        .generics
        .as_mut()
        .is_some_and(|g| replace_in_angle_args(g, own, with));
      let b = replace_in_type(&mut assoc.ty, own, with);
      hit | a | b
    }
    GenericArgument::AssocConst(assoc) => {
      let a = assoc
        .generics
        .as_mut()
        .is_some_and(|g| replace_in_angle_args(g, own, with));
      let b = replace_in_const(&mut assoc.value, own, with);
      hit | a | b
    }
    GenericArgument::Constraint(constraint) => {
      let a = constraint
        .generics
        .as_mut()
        .is_some_and(|g| replace_in_angle_args(g, own, with));
      let b = constraint
        .bounds
        .iter_mut()
        .fold(false, |acc, bound| replace_in_bound(bound, own, with) | acc);
      hit | a | b
    }
    _ => hit,
  })
}

fn replace_in_path_args(args: &mut PathArguments, own: &str, with: &Type) -> bool {
  match args {
    PathArguments::None => false,
    PathArguments::AngleBracketed(ab) => replace_in_angle_args(ab, own, with),
    PathArguments::Parenthesized(p) => {
      let mut hit = p.inputs.iter_mut().fold(false, |hit, arg| {
        replace_in_type(&mut arg.ty, own, with) | hit
      });
      if let ReturnType::Type(_, out) = &mut p.output {
        hit |= replace_in_type(out, own, with);
      }
      hit
    }
  }
}

fn replace_in_bound(bound: &mut TypeParamBound, own: &str, with: &Type) -> bool {
  let TypeParamBound::Trait(of) = bound else {
    return false;
  };
  of.path.segments.iter_mut().fold(false, |hit, seg| {
    replace_in_path_args(&mut seg.arguments, own, with) | hit
  })
}

fn replace_in_predicate(pred: &mut WherePredicate, own: &str, with: &Type) -> bool {
  let WherePredicate::Type(of) = pred else {
    return false;
  };
  let a = replace_in_type(&mut of.bounded_ty, own, with);
  let b = of
    .bounds
    .iter_mut()
    .fold(false, |hit, bound| replace_in_bound(bound, own, with) | hit);
  a || b
}

/// Replaces `Self` with the type itself in parameter bounds and the `where` clause.
pub(crate) fn replace_self(generics: &mut Generics, ty: &Type) {
  for param in &mut generics.params {
    if let GenericParam::Type(tp) = param {
      for bound in &mut tp.bounds {
        replace_in_bound(bound, "Self", ty);
      }
    }
  }
  if let Some(clause) = &mut generics.where_clause {
    for pred in &mut clause.predicates {
      replace_in_predicate(pred, "Self", ty);
    }
  }
}

/// An identifier beginning with `base` that appears nowhere in `avoid`.
pub(crate) fn fresh_ident(base: &str, avoid: &TokenStream) -> Ident {
  fn collect(tokens: TokenStream, seen: &mut BTreeSet<String>) {
    for tree in tokens {
      match tree {
        TokenTree::Ident(id) => {
          seen.insert(id.unraw().to_string());
        }
        TokenTree::Group(group) => collect(group.stream(), seen),
        _ => {}
      }
    }
  }
  let mut seen = BTreeSet::new();
  collect(avoid.clone(), &mut seen);
  if !seen.contains(base) {
    return Ident::new(base, Span::call_site());
  }
  for n in 0usize.. {
    let candidate = format!("{base}{n}");
    if !seen.contains(&candidate) {
      return Ident::new(&candidate, Span::call_site());
    }
  }
  unreachable!()
}

/// Parses an exact identifier from `text`, writing a raw identifier (`r#..`) for keywords that
/// allow one (including `gen`), and refusing blanks, `_`, and unrawable keywords.
pub(crate) fn raw_ident(
  definition: &str,
  place: &'static str,
  text: &str,
) -> Result<Ident, CodegenError> {
  if !text.is_empty() && text != "_" && text.trim() == text {
    if text != "gen"
      && let Ok(ident) = syn::parse_str::<Ident>(text)
      && ident == text
    {
      return Ok(ident);
    }
    if let Ok(ident) = Ident::parse_any.parse_str(text)
      && ident == text
      && !matches!(text, "self" | "super" | "crate" | "Self")
    {
      return Ok(Ident::new_raw(text, Span::call_site()));
    }
  }
  Err(CodegenError::Rust(NotRust::new(
    definition.to_owned(),
    place,
    text.to_owned(),
  )))
}

/// Replaces every `_` type argument inside `ty` with `with`.
pub(crate) fn replace_infer(ty: &mut Type, with: &Ident) -> bool {
  match ty {
    Type::Infer(infer) => {
      let span = infer.underscore_token.span;
      let mut name = with.clone();
      name.set_span(name.span().located_at(span));
      *ty = parse_quote_spanned!(span=> #name);
      true
    }
    Type::Path(tp) => {
      let mut hit = false;
      if let Some(qself) = &mut tp.qself {
        hit |= replace_infer(&mut qself.ty, with);
      }
      for seg in &mut tp.path.segments {
        hit |= replace_infer_in_path_args(&mut seg.arguments, with);
      }
      hit
    }
    Type::Reference(of) => replace_infer(&mut of.elem, with),
    Type::Ptr(of) => replace_infer(&mut of.elem, with),
    Type::Slice(of) => replace_infer(&mut of.elem, with),
    Type::Array(of) => replace_infer(&mut of.elem, with),
    Type::FnPtr(of) => {
      let mut hit = of
        .inputs
        .iter_mut()
        .fold(false, |hit, arg| replace_infer(&mut arg.ty, with) | hit);
      if let ReturnType::Type(_, out) = &mut of.output {
        hit |= replace_infer(out, with);
      }
      hit
    }
    Type::Paren(of) => replace_infer(&mut of.elem, with),
    Type::Group(of) => replace_infer(&mut of.elem, with),
    Type::Tuple(of) => of
      .elems
      .iter_mut()
      .fold(false, |hit, elem| replace_infer(elem, with) | hit),
    Type::TraitObject(of) => of
      .bounds
      .iter_mut()
      .fold(false, |hit, b| replace_infer_in_bound(b, with) | hit),
    Type::ImplTrait(of) => of
      .bounds
      .iter_mut()
      .fold(false, |hit, b| replace_infer_in_bound(b, with) | hit),
    _ => false,
  }
}

fn replace_infer_in_angle_args(args: &mut AngleBracketedGenericArguments, with: &Ident) -> bool {
  args.args.iter_mut().fold(false, |hit, arg| match arg {
    GenericArgument::Type(t) => replace_infer(t, with) | hit,
    GenericArgument::AssocType(assoc) => {
      let a = assoc
        .generics
        .as_mut()
        .is_some_and(|g| replace_infer_in_angle_args(g, with));
      let b = replace_infer(&mut assoc.ty, with);
      hit | a | b
    }
    GenericArgument::Constraint(constraint) => {
      let a = constraint
        .generics
        .as_mut()
        .is_some_and(|g| replace_infer_in_angle_args(g, with));
      let b = constraint.bounds.iter_mut().fold(false, |acc, bound| {
        replace_infer_in_bound(bound, with) | acc
      });
      hit | a | b
    }
    _ => hit,
  })
}

fn replace_infer_in_path_args(args: &mut PathArguments, with: &Ident) -> bool {
  match args {
    PathArguments::None => false,
    PathArguments::AngleBracketed(ab) => replace_infer_in_angle_args(ab, with),
    PathArguments::Parenthesized(p) => {
      let mut hit = p
        .inputs
        .iter_mut()
        .fold(false, |hit, arg| replace_infer(&mut arg.ty, with) | hit);
      if let ReturnType::Type(_, out) = &mut p.output {
        hit |= replace_infer(out, with);
      }
      hit
    }
  }
}

fn replace_infer_in_bound(bound: &mut TypeParamBound, with: &Ident) -> bool {
  let TypeParamBound::Trait(of) = bound else {
    return false;
  };
  of.path.segments.iter_mut().fold(false, |hit, seg| {
    replace_infer_in_path_args(&mut seg.arguments, with) | hit
  })
}

/// Appends `__private` so generated items reach cribble through `__private` alone.
pub(crate) fn private_path(mut cribble: Path) -> Path {
  cribble.segments.push(PathSegment::from(Ident::new(
    "__private",
    Span::call_site(),
  )));
  cribble
}

/// The path that cribble's items are written with.
pub(crate) fn cribble(definition: &str, options: &Options) -> Result<Path, CodegenError> {
  let path = Path::parse_mod_style
    .parse_str(options.cribble())
    .map_err(|_| {
      let text = options.cribble().to_owned();
      CodegenError::Rust(NotRust::new(definition.to_owned(), "a path", text))
    })?;
  Ok(private_path(path))
}

/// A type's name and parameters.
pub(crate) struct Head {
  /// The name, or a path to it, without parameters.
  pub(crate) path: Path,
  /// The parameters, as the type declares them.
  pub(crate) generics: Generics,
  /// The one that names its memory, with its default.
  pub(crate) allocator: Option<(Ident, Type)>,
  /// Where the word `allocator` stood in a derive attribute.
  pub(crate) allocator_at: Option<Span>,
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
    let allocator_at = allocator.as_ref().map(|_| Span::call_site());
    Ok(Self {
      path: rust(definition, "the path of a type", path)?,
      generics,
      allocator,
      allocator_at,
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
    let other_ty: Type = parse_quote!(#other);
    let own = name.to_string();
    let mut generics = self.generics.clone();
    generics.params.push(parse_quote!(#other));
    let bounded = self.generics.type_params().filter(|p| !p.bounds.is_empty());
    let of_types = bounded.map(|p| {
      let (ty, bounds) = (&p.ident, &p.bounds);
      parse_quote!(#ty: #bounds)
    });
    let clause = self.generics.where_clause.iter();
    let of_clause = clause.flat_map(|clause| clause.predicates.iter().cloned());
    let clause = generics.make_where_clause();
    for mut pred in of_types.chain(of_clause) {
      if replace_in_predicate(&mut pred, &own, &other_ty) {
        clause.predicates.push(pred);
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

  /// Proves that the `allocator = A` parameter implements `Allocator` under the type's own bounds.
  pub(crate) fn allocator_check(&self) -> Option<TokenStream> {
    let ((name, _), at) = (self.allocator.as_ref()?, pointing(self.allocator_at?));
    let (params, _, bounds) = self.generics.split_for_impl();
    let param = placed(name, at);
    let check = quote_spanned! {at=>
      fn __is<__T: ::core::alloc::Allocator + ?::core::marker::Sized>() {}
      __is::<#param>();
    };
    Some(quote! {
      #[allow(dead_code, deprecated)]
      fn __allocator #params () #bounds {
        #check
      }
    })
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
