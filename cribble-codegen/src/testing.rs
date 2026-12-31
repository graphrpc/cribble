//! What the tests of the derives begin with.
use crate::Items;
use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::{DeriveInput, Expr, File, Ident, ImplItem, Item, Result, Stmt};

/// A derive of this crate.
type Derive = fn(&DeriveInput) -> Result<TokenStream>;

/// What a derive gives for that text.
pub(crate) fn items(derive: Derive, source: &str) -> Result<TokenStream> {
  derive(&syn::parse_str(source).unwrap())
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

/// What a generator hands on: items, for a crate of any edition, that bring the names that it says
/// and no others, and no path to cribble but the one that was given.
pub(crate) fn holds_items(items: &Items, cribble: &str) {
  let tokens = items.to_token_stream();
  let text = tokens.to_string();
  let file: File = syn::parse2(tokens).unwrap();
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
  assert!(text.contains(cribble), "{text}");
  assert_eq!(
    text.matches("cribble").count(),
    text.matches(cribble).count(),
    "{text}"
  );
}
