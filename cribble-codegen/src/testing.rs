//! What the tests of the derives begin with.
use crate::Items;
use proc_macro2::{Spacing, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::BTreeSet;
use syn::{DeriveInput, Expr, File, Ident, ImplItem, Item, Path, Result, Stmt, parse::Parser};

/// A derive of this crate.
type Derive = fn(&DeriveInput) -> Result<TokenStream>;

/// The `crate = <path>` prefix in a fixture's `#[cribble(..)]` attributes, or `::cribble`.
fn crate_prefix(input: &DeriveInput) -> Path {
  let mut prefix = None;
  for attr in &input.attrs {
    if !attr.path().is_ident("cribble") {
      continue;
    }
    let Ok(list) = attr.meta.require_list() else {
      continue;
    };
    let trees: Vec<TokenTree> = list.tokens.clone().into_iter().collect();
    for piece in trees.split(|t| matches!(t, TokenTree::Punct(p) if p.as_char() == ',')) {
      let [TokenTree::Ident(word), TokenTree::Punct(eq), rest @ ..] = piece else {
        continue;
      };
      if word == "crate" && eq.as_char() == '=' {
        let tokens: TokenStream = rest.iter().cloned().collect();
        if let Ok(path) = Path::parse_mod_style.parse2(tokens) {
          prefix = Some(path);
        }
      }
    }
  }
  prefix.unwrap_or_else(|| syn::parse_str("::cribble").unwrap())
}

/// What a derive gives for that text, checking by tokens that every emitted crate path goes
/// through `__private`.
pub(crate) fn items(derive: Derive, source: &str) -> Result<TokenStream> {
  let input: DeriveInput = syn::parse_str(source).unwrap();
  let tokens = derive(&input)?;
  let prefix = crate_prefix(&input);
  let (count, _) = private_paths(&tokens, &prefix);
  assert!(
    count > 0,
    "expected at least one `{}::__private::` path: {tokens}",
    prefix.to_token_stream()
  );
  Ok(tokens)
}

/// Each error of a derive over that text, behind the piece of it at which it points.
pub(crate) fn told(derive: Derive, source: &str) -> Vec<(String, String)> {
  let Err(why) = items(derive, source) else {
    panic!("nothing is wrong with {source}");
  };
  why
    .into_iter()
    .map(|e| (e.span().source_text().unwrap(), e.to_string()))
    .collect()
}

/// Texts with one error each: the piece at which it points, and the message. `told` stands there.
macro_rules! points {
  ($($source:expr => $at:literal, $message:literal;)*) => { $(
    let want = vec![($at.to_owned(), $message.to_owned())];
    assert_eq!(told($source), want, "{}", $source);
  )* };
}
pub(crate) use points;

/// The constants that an item puts on a type.
fn constants(item: &Item) -> Vec<Ident> {
  let name = |of: &ImplItem| match of {
    ImplItem::Const(of) => of.ident.clone(),
    _ => panic!("{} is no constant", of.to_token_stream()),
  };
  match item {
    Item::Impl(of) if of.trait_.is_none() => of.items.iter().map(name).collect(),
    _ => Vec::new(),
  }
}

/// The items in `const _: () = { .. };`. One that only calls a check has none.
fn inside(of: &Expr) -> impl Iterator<Item = &Item> {
  let statements = match of {
    Expr::Block(of) => &*of.block.stmts,
    Expr::Call(_) => &[],
    _ => panic!("{} is no block and no call", of.to_token_stream()),
  };
  statements.iter().filter_map(|of| match of {
    Stmt::Item(item) => Some(item),
    _ => None,
  })
}

fn is_double_colon(trees: &[TokenTree], at: usize) -> bool {
  matches!(
    (trees.get(at), trees.get(at + 1)),
    (Some(TokenTree::Punct(a)), Some(TokenTree::Punct(b)))
      if a.as_char() == ':' && a.spacing() == Spacing::Joint && b.as_char() == ':'
  )
}

fn match_prefix(trees: &[TokenTree], start: usize, prefix: &Path) -> Option<usize> {
  let mut pos = start;
  if prefix.leading_colon.is_some() {
    if !is_double_colon(trees, pos) {
      return None;
    }
    pos += 2;
  }
  for (idx, seg) in prefix.segments.iter().enumerate() {
    if idx > 0 {
      if !is_double_colon(trees, pos) {
        return None;
      }
      pos += 2;
    }
    let Some(TokenTree::Ident(id)) = trees.get(pos) else {
      return None;
    };
    if *id != seg.ident {
      return None;
    }
    pos += 1;
  }
  Some(pos)
}

fn walk_private_paths(
  tokens: TokenStream,
  prefix: &Path,
  count: &mut usize,
  names: &mut BTreeSet<String>,
  text: &str,
) {
  let trees: Vec<TokenTree> = tokens.into_iter().collect();
  let mut i = 0;
  while i < trees.len() {
    if let TokenTree::Group(group) = &trees[i] {
      walk_private_paths(group.stream(), prefix, count, names, text);
      i += 1;
      continue;
    }
    if let Some(after) = match_prefix(&trees, i, prefix)
      && is_double_colon(&trees, after)
    {
      let next = match trees.get(after + 2) {
        Some(TokenTree::Ident(id)) => id,
        other => panic!(
          "crate path `{}` is not followed by an identifier (saw {other:?}): {text}",
          prefix.to_token_stream()
        ),
      };
      assert_eq!(
        next,
        "__private",
        "crate path `{}` bypasses `__private` (saw `{next}`): {text}",
        prefix.to_token_stream()
      );
      assert!(
        is_double_colon(&trees, after + 3),
        "crate path `{}::__private` is not followed by `::`: {text}",
        prefix.to_token_stream()
      );
      let item = match trees.get(after + 5) {
        Some(TokenTree::Ident(id)) => id,
        other => panic!(
          "crate path `{}::__private::` is not followed by an identifier (saw {other:?}): {text}",
          prefix.to_token_stream()
        ),
      };
      *count += 1;
      names.insert(item.to_string());
      i = after + 6;
      continue;
    }
    if let TokenTree::Ident(id) = &trees[i]
      && id == "cribble"
      && is_double_colon(&trees, i + 1)
    {
      panic!(
        "unexpected `cribble::` path outside `{}`: {text}",
        prefix.to_token_stream()
      );
    }
    i += 1;
  }
}

/// Checks by tokens that every path beginning with `prefix` continues with `__private::<item>` and
/// no unprefixed `cribble::` path leaks, returning `(path_count, item_names)`.
pub(crate) fn private_paths(tokens: &TokenStream, prefix: &Path) -> (usize, BTreeSet<String>) {
  let text = tokens.to_string();
  let (mut count, mut names) = (0, BTreeSet::new());
  walk_private_paths(tokens.clone(), prefix, &mut count, &mut names, &text);
  (count, names)
}

/// What a generator hands on: items, for a crate of any edition, that bring the names that it says
/// and no others, and no path to cribble but `<cribble>::__private`.
pub(crate) fn holds_items(items: &Items, cribble: &str) {
  let tokens = items.to_token_stream();
  let text = tokens.to_string();
  let file: File = syn::parse2(tokens.clone()).unwrap();
  let (mut types, mut found) = (Vec::new(), Vec::new());
  for item in &file.items {
    match item {
      Item::Const(of) if of.ident == "_" => found.extend(inside(&of.expr).flat_map(constants)),
      Item::Impl(_) => found.extend(constants(item)),
      Item::Enum(of) => types.push(of.ident.clone()),
      _ => panic!("{text}"),
    }
  }
  assert_eq!((items.types(), items.constants()), (&*types, &*found));
  assert!(!text.contains("&& let"), "only one edition has it: {text}");
  let prefix: Path = syn::parse_str(cribble).unwrap();
  let (count, _) = private_paths(&tokens, &prefix);
  assert!(
    count > 0,
    "expected at least one `{cribble}::__private::` path: {text}"
  );
}
