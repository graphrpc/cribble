//! What is written of a model, and what it is called.
use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::Ident;
use vitrina::View;

/// The items of a model, and the names that they bring. `quote!(#items)` puts them among others.
#[derive(Clone, Debug, View)]
#[view(new(vis = pub(crate)), view = none)]
pub struct Items {
  #[view(skip(get))]
  tokens: TokenStream,
  /// The types among them, which stand where the items are put.
  types: Vec<Ident>,
  /// The constants, on the type itself or on the one of [`types`](Self::types) that is made for
  /// them: in the order of the model's members and then its relations, or of its flags.
  constants: Vec<Ident>,
}

impl ToTokens for Items {
  fn to_tokens(&self, tokens: &mut TokenStream) {
    self.tokens.to_tokens(tokens);
  }
}

impl From<Items> for TokenStream {
  fn from(items: Items) -> Self {
    items.tokens
  }
}
