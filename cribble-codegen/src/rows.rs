//! The items of a type with members: an entity or a composite.
use crate::{
  CodegenError, Items,
  head::{Head, cribble, fresh_ident, placed, pointing, replace_infer, rust},
  scalar::operators,
};
use cribble_model::{
  Access, Guarding, Member, Model, NullPlace, Ops, Options, Place, PolicyWord, Relation, Role,
  Sort, Tie, Words, names,
};
use proc_macro2::{Literal, Span, TokenStream};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use std::collections::BTreeMap;
use syn::{Ident, Path, Type, Visibility, parse_quote, spanned::Spanned};

mod read;
#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use read::PLACES;
pub use read::{derive_composite, derive_entity};

/// What a type's items are written with, beside its model.
struct RowParts {
  head: Head,
  /// Who sees the constants.
  vis: Visibility,
  /// The type that holds them, if they do not stand on the type itself.
  beside: Option<Ident>,
  /// The filter type named by `filter = ..`, if any.
  filter: Option<Type>,
  /// The order type named by `order = ..`, if any.
  order: Option<Type>,
  /// What the guards of its references are made from: `Inside`'s type.
  context: Option<Type>,
  /// Where the word stands that says whether a guard is needed, or what may be asked.
  asked: Span,
  /// Where the word stands that names the key.
  key: Span,
  /// Where the member of each name stands.
  places: Places,
  /// In the order of the model's.
  members: Vec<MemberParts>,
  /// In the order of the model's.
  relations: Vec<RelationParts>,
}

/// The place of each member among the model's, by its name.
type Places = BTreeMap<String, usize>;

struct MemberParts {
  constant: Ident,
  /// `&self.title`, or `self.title()`.
  read: TokenStream,
  /// Whether `Row::cell` and `Row::each` hold the value to `ty`.
  typed: bool,
  ty: Type,
  words: Option<Layer>,
}

/// The words of a member, read as Rust.
#[derive(Clone)]
enum Layer {
  As(Box<Type>),
  Bytes,
  List(Box<Layer>),
  Set(Box<Layer>),
  Nullable(Box<Layer>),
}

struct RelationParts {
  constant: Ident,
  target: Type,
  tie: TieParts,
}

/// What ties a relation's two sides, as Rust. A member is its place among the model's.
enum TieParts {
  /// One member holds the whole key of the target, or a list of such keys.
  Held(usize),
  /// One member holds the whole key of the target, fixed to `One`.
  HeldOne(usize),
  /// One member holds a list of the target's keys, fixed to `Many`.
  HeldMany(usize),
  /// Several members hold it, part by part.
  Reference(Vec<usize>),
  /// The reference that is read backward.
  Back { of: TokenStream, one: bool },
  /// Equal members, mine and theirs.
  Join {
    on: Vec<(usize, TokenStream)>,
    one: bool,
  },
}

/// The items that make a type an entity or a composite, by its model's sort: a constant for each
/// member and each relation, `Row`, `Members`, `Entity` or `Composite`, and a line that checks all of
/// it when it is compiled. A composite gets `Field` too, so that a row can hold it.
///
/// Nothing is needed on the type but that its fields, or the methods that read them, are in reach.
/// The constants stand on a type of their own, unless the options say that they stand on the type.
pub fn members(model: &Model, options: &Options) -> Result<Items, CodegenError> {
  model.check()?;
  let of = model.definition().name();
  let named = names(model.definition(), options);
  let beside = match options.constants() {
    Place::Beside => named.get(Role::Fields),
    _ => None,
  };
  let context = match model.guarding() {
    Guarding::Inside(by) => Some(rust(of, "a type", by)?),
    _ => None,
  };
  let places = places(model);
  let relations = model.relations().iter();
  let relations = relations.map(|r| RelationParts::new(of, &places, r));
  let parts = RowParts {
    head: Head::new(of, &model.path(), model.allocator())?,
    vis: if options.private() {
      parse_quote!(pub(crate))
    } else {
      parse_quote!(pub)
    },
    beside: beside
      .map(|name| rust(of, "the name of a type", name))
      .transpose()?,
    filter: None,
    order: None,
    context,
    asked: Span::call_site(),
    key: Span::call_site(),
    members: model
      .members()
      .iter()
      .map(|m| MemberParts::new(of, m))
      .collect::<Result<_, _>>()?,
    relations: relations.collect::<Result<_, _>>()?,
    places,
  };
  let tokens = write(model, &parts, &cribble(of, options)?);
  let relations = parts.relations.into_iter().map(|r| r.constant);
  let constants = parts.members.into_iter().map(|m| m.constant);
  let constants = constants.chain(relations).collect();
  Ok(Items::new(
    tokens,
    parts.beside.into_iter().collect(),
    constants,
  ))
}

impl MemberParts {
  fn new(of: &str, member: &Member) -> Result<Self, CodegenError> {
    let read = match member.access() {
      Access::Methods(methods) => {
        let get: Ident = rust(of, "the name of a method", methods.get())?;
        quote!(self.#get())
      }
      Access::Field(field) => {
        let field: Ident = rust(of, "the name of a field", field)?;
        quote!(&self.#field)
      }
      _ => TokenStream::new(),
    };
    Ok(Self {
      constant: rust(of, "the name of a constant", &member.constant())?,
      read,
      typed: true,
      ty: rust(of, "a type", member.rust())?,
      words: member.words().map(|w| Layer::new(of, w)).transpose()?,
    })
  }

  /// Its type is where a mistake of the member stands.
  fn at(&self) -> Span {
    pointing(self.ty.span())
  }
}

impl Layer {
  fn new(of: &str, words: &Words) -> Result<Self, CodegenError> {
    let inside = |words| Self::new(of, words).map(Box::new);
    Ok(match words {
      Words::As(codec) => Self::As(Box::new(rust(of, "a type", codec)?)),
      Words::List(words) => Self::List(inside(words)?),
      Words::Set(words) => Self::Set(inside(words)?),
      Words::Nullable(words) => Self::Nullable(inside(words)?),
      _ => Self::Bytes,
    })
  }

  /// The shape that they say, of a field of the type `ty`.
  fn shape(&self, ty: &TokenStream, cribble: &TokenStream, at: Span) -> TokenStream {
    let inside = |layer: &Self| {
      let ty = quote_spanned!(at=> <#ty as #cribble::layers::Nested>::Inside);
      layer.shape(&ty, cribble, at)
    };
    match self {
      Self::As(codec) => codec.to_token_stream(),
      Self::Bytes => quote_spanned!(at=> #cribble::Blob<#ty>),
      Self::List(layer) => {
        let layer = inside(layer);
        quote_spanned!(at=> #cribble::List<#layer>)
      }
      Self::Set(layer) => {
        let layer = inside(layer);
        quote_spanned!(at=> #cribble::Set<#layer>)
      }
      Self::Nullable(layer) => {
        let layer = inside(layer);
        quote_spanned!(at=> #cribble::Nullable<#layer>)
      }
    }
  }

  /// As a model has them.
  fn words(&self) -> Words {
    let inside = |layer: &Self| Box::new(layer.words());
    match self {
      Self::As(codec) => Words::As(codec.to_token_stream().to_string()),
      Self::Bytes => Words::Bytes,
      Self::List(layer) => Words::List(inside(layer)),
      Self::Set(layer) => Words::Set(inside(layer)),
      Self::Nullable(layer) => Words::Nullable(inside(layer)),
    }
  }

  /// The type that speaks for what is innermost.
  fn codec(&self) -> Option<&Type> {
    match self {
      Self::As(codec) => Some(codec),
      Self::Bytes => None,
      Self::List(layer) | Self::Set(layer) | Self::Nullable(layer) => layer.codec(),
    }
  }

  /// Whether a collection is among them.
  fn is_many(&self) -> bool {
    match self {
      Self::As(_) | Self::Bytes => false,
      Self::List(_) | Self::Set(_) => true,
      Self::Nullable(layer) => layer.is_many(),
    }
  }
}

impl RelationParts {
  /// The type it leads to is where a mistake of the relation stands.
  fn at(&self) -> Span {
    pointing(self.target.span())
  }

  fn new(of: &str, places: &Places, relation: &Relation) -> Result<Self, CodegenError> {
    // the model is checked, so each of them is there
    let place = |name: &str| places.get(name).copied();
    let tokens = |text: &str| rust::<TokenStream>(of, "a constant", text);
    let tie = match relation.tie() {
      Tie::References(tie) => TieParts::HeldMany(place(tie.list()).unwrap_or_default()),
      Tie::Reference(tie) => match tie.by() {
        [one] => TieParts::HeldOne(place(one).unwrap_or_default()),
        by => TieParts::Reference(by.iter().filter_map(|name| place(name)).collect()),
      },
      Tie::Back(tie) => TieParts::Back {
        of: tokens(tie.of())?,
        one: tie.one(),
      },
      Tie::Join(tie) => TieParts::Join {
        on: tie
          .on()
          .iter()
          .filter_map(|pair| Some((place(pair.mine())?, tokens(pair.its()))))
          .map(|(mine, its)| Ok((mine, its?)))
          .collect::<Result<_, CodegenError>>()?,
        one: tie.one(),
      },
      _ => TieParts::Reference(Vec::new()),
    };
    Ok(Self {
      constant: rust(of, "the name of a constant", &relation.constant())?,
      target: rust(of, "a type", relation.target())?,
      tie,
    })
  }
}

impl RowParts {
  /// The type that holds the constants.
  fn holder(&self) -> Path {
    let beside = self.beside.clone().map(Path::from);
    beside.unwrap_or_else(|| self.head.path.clone())
  }

  /// Where the member of that name stands. The model is checked, so it is there.
  fn place(&self, name: &str) -> usize {
    self.places.get(name).copied().unwrap_or_default()
  }

  /// The constant of that member, for the place where it is used.
  fn member(&self, member: &MemberParts) -> TokenStream {
    self.constant(&member.constant, member.at())
  }

  /// The constant of that relation.
  fn relation(&self, relation: &RelationParts) -> TokenStream {
    self.constant(&relation.constant, relation.at())
  }

  fn constant(&self, name: &Ident, at: Span) -> TokenStream {
    let (holder, name) = (placed(&self.holder(), at), placed(name, at));
    quote_spanned!(at=> #holder::#name)
  }
}

fn write(model: &Model, parts: &RowParts, cribble: &Path) -> TokenStream {
  let beside = parts.beside.as_ref().map(|name| {
    let (vis, of) = (&parts.vis, &parts.head.path);
    let doc = format!(
      "The constants of [`{}`]: a path to each member, and each relation.",
      of.to_token_stream().to_string().replace(' ', "")
    );
    quote! {
      #[doc = #doc]
      #[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
      #vis enum #name {}
    }
  });
  let alias = parts.head.alias();
  let check = parts.head.allocator_check();
  let leaves = parts.members.iter().filter_map(|m| {
    let codec = m.words.as_ref()?.codec()?;
    let at = pointing(codec.span());
    let near = placed(cribble, at);
    Some(quote_spanned!(at=> const _: () = #near::layers::leaf::<#codec>();))
  });
  let constants = constants(model, parts, cribble);
  let row = row(parts, cribble);
  let members = says(model, parts, cribble);
  let sort = match model.definition().sort() {
    Sort::Composite(sort) => composite(model, parts, sort.ops(), cribble),
    _ => entity(model, parts, cribble),
  };
  let filterable = filterable(parts, cribble);
  let sortable = sortable(parts, cribble);
  let (ty, at) = (&parts.head.path, pointing(parts.asked));
  let (near, here) = (placed(cribble, at), placed(ty, at));
  let checked = quote_spanned!(at=> #near::Meta::check::<#here>());
  quote! {
    #beside

    #[allow(deprecated, long_running_const_eval, private_interfaces)]
    const _: () = {
      #alias
      #check
      #(#leaves)*
      #constants
      #row
      #members
      #sort
      #filterable
      #sortable
      const _: () = #checked;
    };
  }
}

/// `order = O`: `Sortable` for an entity, at the type's defaults where `Entity` stands.
fn sortable(parts: &RowParts, cribble: &Path) -> Option<TokenStream> {
  let order = parts.order.clone()?;
  let of = &parts.head.path;
  let at = pointing(order.span());
  let (near, here) = (placed(cribble, at), placed(of, at));
  Some(quote_spanned! {at=>
    #[automatically_derived]
    impl #near::Sortable for #here {
      type Order = #order;
    }
  })
}

/// `filter = F`: `Filterable<M>` for every memory `M`, at the type's defaults where `Members` stands.
fn filterable(parts: &RowParts, cribble: &Path) -> Option<TokenStream> {
  let mut filter = parts.filter.clone()?;
  let of = &parts.head.path;
  let mut avoid = TokenStream::new();
  of.to_tokens(&mut avoid);
  parts.head.generics.to_tokens(&mut avoid);
  filter.to_tokens(&mut avoid);
  cribble.to_tokens(&mut avoid);
  let mem = fresh_ident("__M", &avoid);
  let at = pointing(filter.span());
  replace_infer(&mut filter, &mem);
  let (near, here) = (placed(cribble, at), placed(of, at));
  Some(quote_spanned! {at=>
    #[automatically_derived]
    impl<#mem: ::core::alloc::Allocator> #near::Filterable<#mem> for #here {
      type Filter = #filter;
    }
  })
}

/// A path for each member, and each relation.
fn constants(model: &Model, parts: &RowParts, cribble: &Path) -> TokenStream {
  let (vis, holder, of) = (&parts.vis, parts.holder(), &parts.head.path);
  let documented = |first: Option<&str>, last: String| match first {
    Some(first) => format!("{first}\n\n{last}"),
    None => last,
  };
  let paths = (0u16..)
    .zip(parts.members.iter().zip(model.members()))
    .map(|(n, (m, said))| {
      let (at, name, ty) = (m.at(), &m.constant, &m.ty);
      let near = placed(cribble, at);
      let doc = documented(said.doc(), format!("The path to `{}`.", said.name()));
      let path = match &m.words {
        None => quote_spanned!(at=> #near::PathTo<#of, #ty>),
        Some(Layer::Nullable(inside)) => {
          let ty = quote_spanned!(at=> <#ty as #near::layers::Nested>::Inside);
          let inside = inside.shape(&ty, &near, at);
          quote_spanned!(at=> #near::Path<#of, #inside, #near::path::Maybe>)
        }
        Some(words) => {
          let words = words.shape(&ty.to_token_stream(), &near, at);
          quote_spanned!(at=> #near::Path<#of, #words>)
        }
      };
      let n = Literal::u16_unsuffixed(n);
      let new = quote_spanned!(at=> #near::Path::new(#n));
      quote! {
        #[doc = #doc]
        #vis const #name: #path = #new;
      }
    });
  let links = (0u16..)
    .zip(parts.relations.iter().zip(model.relations()))
    .map(|(n, (r, said))| {
      let (name, target) = (&r.constant, r.target.to_token_stream().to_string());
      let last = format!(
        "The relation `{}`, to `{}`.",
        said.name(),
        target.replace(' ', "")
      );
      let doc = documented(said.doc(), last);
      let (ty, link) = link(parts, r, n, said, cribble);
      quote! {
        #[doc = #doc]
        #vis const #name: #ty = #link;
      }
    });
  quote! {
    impl #holder {
      #(#paths)*
      #(#links)*
    }
  }
}

/// The type of a relation's constant, and its value.
fn link(
  parts: &RowParts,
  relation: &RelationParts,
  n: u16,
  said: &Relation,
  cribble: &Path,
) -> (TokenStream, TokenStream) {
  let (target, of, name) = (&relation.target, &parts.head.path, said.name());
  let at = relation.at();
  let near = placed(cribble, at);
  let n = Literal::u16_unsuffixed(n);
  let linked = |one: bool| {
    let ends = Ident::new(if one { "One" } else { "Many" }, at);
    quote_spanned!(at=> #near::Link<#of, #target, #near::#ends>)
  };
  let (ty, link) = match &relation.tie {
    TieParts::Held(place) => {
      let m = &parts.members[*place];
      let (holds, constant) = (&m.ty, parts.member(m));
      let ty = match &m.words {
        None => quote_spanned!(at=> #near::LinkBy<#of, #target, #holds>),
        Some(words) => {
          let (words, holds) = match words {
            Layer::Nullable(inside) => {
              let holds = quote_spanned!(at=> <#holds as #near::layers::Nested>::Inside);
              (&**inside, holds)
            }
            words => (words, holds.to_token_stream()),
          };
          let held = words.shape(&holds, &near, at);
          quote_spanned!(at=> #near::Link<#of, #target, #near::layers::Ends<#held, #target>>)
        }
      };
      (
        ty,
        quote_spanned!(at=> #near::layers::held(#n, #name, #constant)),
      )
    }
    TieParts::HeldOne(place) | TieParts::HeldMany(place) => {
      let m = &parts.members[*place];
      let constant = parts.member(m);
      let one = matches!(&relation.tie, TieParts::HeldOne(_));
      (
        linked(one),
        quote_spanned!(at=> #near::layers::held(#n, #name, #constant)),
      )
    }
    TieParts::Reference(by) => {
      let pairs = by.iter().enumerate().map(|(i, place)| {
        let mine = parts.member(&parts.members[*place]);
        let mut i = Literal::usize_unsuffixed(i);
        i.set_span(at);
        quote_spanned!(at=> #near::pair(#mine, <#target as #near::Entity>::KEY.#i))
      });
      let link = quote_spanned!(at=> #near::Link::reference(#n, #name, &[#(#pairs),*]));
      (linked(true), link)
    }
    TieParts::Back { of, one } => {
      let back = Ident::new(if *one { "back_to_one" } else { "back" }, at);
      (linked(*one), quote_spanned!(at=> #of.#back(#n, #name)))
    }
    TieParts::Join { on, one } => {
      let pairs = on.iter().map(|(place, its)| {
        let mine = parts.member(&parts.members[*place]);
        quote_spanned!(at=> #near::pair(#mine, #its))
      });
      let join = Ident::new(if *one { "join_one" } else { "join" }, at);
      let link = quote_spanned!(at=> #near::Link::#join(#n, #name, &[#(#pairs),*]));
      (linked(*one), link)
    }
  };
  let policy = match said.policy() {
    PolicyWord::Open => quote!(.open()),
    PolicyWord::Restricted => quote!(.restricted()),
    _ => TokenStream::new(),
  };
  (ty, quote!(#link #policy))
}

/// How each member is lent.
fn row(parts: &RowParts, cribble: &Path) -> TokenStream {
  let lent = |many: bool| {
    (0u16..).zip(&parts.members).filter_map(move |(n, m)| {
      let (at, ty, n) = (m.at(), &m.ty, Literal::u16_unsuffixed(n));
      let (near, read) = (placed(cribble, at), placed(&m.read, at));
      let more = many.then(|| quote!(, __f));
      let lent = match &m.words {
        Some(words) if many && !words.is_many() => return None,
        Some(words) => {
          let shape = words.shape(&ty.to_token_stream(), &near, at);
          let lend = Ident::new(if many { "worded_each" } else { "worded" }, at);
          quote_spanned!(at=> #near::layers::#lend::<#shape, _, _>(#read #more))
        }
        None => {
          let lend = Ident::new(if many { "natural_each" } else { "natural" }, at);
          let gives = m.typed.then(|| quote_spanned!(at=> ::<#ty>));
          quote_spanned!(at=> #near::layers::#lend #gives (#read #more))
        }
      };
      Some(quote!(#n => #lent,))
    })
  };
  let (cells, collections) = (lent(false), lent(true));
  let (ty, of) = (parts.head.ty(), &parts.head.path);
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  quote! {
    #[automatically_derived]
    impl #params #cribble::Row for #ty #bounds {
      type Of = #of;

      fn cell(&self, __member: u16) -> #cribble::Cell<'_> {
        match __member {
          #(#cells)*
          _ => #cribble::Cell::Null,
        }
      }

      fn each(
        &self,
        __member: u16,
        __f: &mut dyn ::core::ops::FnMut(#cribble::Cell<'_>) -> bool,
      ) -> ::core::option::Option<bool> {
        match __member {
          #(#collections)*
          _ => ::core::option::Option::None,
        }
      }
    }
  }
}

/// What the type says of itself.
fn says(model: &Model, parts: &RowParts, cribble: &Path) -> TokenStream {
  let (of, at) = (&parts.head.path, pointing(parts.asked));
  let (near, here) = (placed(cribble, at), placed(of, at));
  let guarding = match (model.guarding(), &parts.context) {
    (Guarding::Guarded, _) => {
      quote_spanned!(at=> #near::guard::NeedsGuard<<#here as #near::Guarded>::By>)
    }
    (Guarding::Unguarded, _) => quote!(#cribble::guard::Ready),
    (_, Some(by)) => quote!(#cribble::guard::Inside<#by>),
    _ => quote!(#cribble::guard::Anywhere),
  };
  let was = |names: &[String]| (!names.is_empty()).then(|| quote!(.with_was(&[#(#names),*])));
  let members = parts.members.iter().zip(model.members()).map(|(m, said)| {
    let (at, constant, name) = (m.at(), parts.member(m), said.name());
    let was = was(said.was());
    let policy = match said.policy() {
      PolicyWord::Unsaid => None,
      word => {
        let word = format_ident!("{word:?}");
        Some(quote!(.with_policy(#cribble::PolicyWord::#word)))
      }
    };
    let max = said.max().map(|max| {
      let max = Literal::u32_unsuffixed(max);
      quote_spanned!(at=> .with_max(#max))
    });
    let all_bits = said
      .uses_all_bits()
      .then(|| quote_spanned!(at=> .with_all_bits()));
    let nulls = said.nulls().map(|place| {
      let place = Ident::new(
        if place == NullPlace::First {
          "First"
        } else {
          "Last"
        },
        at,
      );
      let near = placed(cribble, at);
      quote_spanned!(at=> .with_nulls(#near::NullPlace::#place))
    });
    let client_nulls = said
      .client_nulls()
      .then(|| quote_spanned!(at=> .with_client_nulls()));
    let from = said.derived().iter();
    let from = from.map(|from| Literal::usize_unsuffixed(parts.place(from)));
    let derived = (!said.derived().is_empty()).then(|| quote!(.with_derived(&[#(#from),*])));
    quote_spanned! {at=>
      #constant.named(#name) #was #policy #max #all_bits #nulls #client_nulls #derived
    }
  });
  let relations = parts.relations.iter().map(|r| {
    let constant = parts.relation(r);
    quote_spanned!(r.at()=> #constant.raw())
  });
  let (name, was) = (model.definition().name(), was(model.was()));
  let revision = (model.revision() > 0).then(|| {
    let revision = Literal::u32_unsuffixed(model.revision());
    quote!(.with_revision(#revision))
  });
  let closed = model.closed().then(|| quote!(.closed()));
  quote! {
    #[automatically_derived]
    impl #cribble::Members for #of {
      type Guarding = #guarding;
      const PARTS: #cribble::Parts =
        #cribble::Parts::new(#name, &[#(#members),*], &[#(#relations),*]) #was #revision #closed;
    }
  }
}

/// The place of each member.
fn places(model: &Model) -> Places {
  let members = model.members().iter().zip(0..);
  members
    .map(|(m, place)| (m.name().to_owned(), place))
    .collect()
}

/// The type of the path to that member, as its constant has it.
fn path_type(parts: &RowParts, place: usize, cribble: &Path) -> TokenStream {
  let (m, of) = (&parts.members[place], &parts.head.path);
  let at = m.at();
  let (near, ty) = (placed(cribble, at), &m.ty);
  match &m.words {
    None => quote_spanned!(at=> #near::PathTo<#of, #ty>),
    Some(words) => {
      let words = words.shape(&ty.to_token_stream(), &near, at);
      quote_spanned!(at=> #near::Path<#of, #words>)
    }
  }
}

fn entity(model: &Model, parts: &RowParts, cribble: &Path) -> TokenStream {
  let of = &parts.head.path;
  let key = || model.key().iter().map(|name| parts.place(name));
  let types = key().map(|place| path_type(parts, place, cribble));
  let key = key().map(|place| parts.member(&parts.members[place]));
  let unique = (!model.unique().is_empty()).then(|| {
    let sets = model.unique().iter().map(|set| {
      let set = set
        .iter()
        .map(|name| parts.member(&parts.members[parts.place(name)]));
      quote!(&[#(#set.steps()),*])
    });
    quote!(const UNIQUE: &'static [&'static [#cribble::Steps]] = &[#(#sets),*];)
  });
  let at = pointing(parts.key);
  let near = placed(cribble, at);
  let paths = quote_spanned!(at=> (#(#types,)*));
  let value = quote_spanned!(at=> <Self::KeyPaths as #near::KeyPaths<Self>>::Value);
  quote! {
    #[automatically_derived]
    impl #cribble::Entity for #of {
      type Key = #value;
      type KeyPaths = #paths;
      const KEY: Self::KeyPaths = (#(#key,)*);
      #unique
    }
  }
}

fn composite(model: &Model, parts: &RowParts, ops: Ops, cribble: &Path) -> TokenStream {
  let (ty, of) = (parts.head.ty(), &parts.head.path);
  let (params, _, bounds) = parts.head.generics.split_for_impl();
  let ops = operators(ops, cribble, parts.asked);
  let mut boxed = parts.head.generics.clone();
  let memory = format_ident!("__B");
  boxed
    .params
    .push(parse_quote!(#memory: ::core::alloc::Allocator));
  let (boxed, ..) = boxed.split_for_impl();
  let range = model.range().map(|(start, end)| {
    let (first, last) = (parts.place(start), parts.place(end));
    let (m, last) = (&parts.members[first], &parts.members[last]);
    let (at, ty) = (m.at(), &m.ty);
    let near = placed(cribble, at);
    let point = match &m.words {
      None => quote_spanned!(at=> #near::layers::Core<#ty>),
      Some(words) => words.shape(&ty.to_token_stream(), &near, at),
    };
    let (start, end) = (parts.member(m), parts.member(last));
    quote! {
      #[automatically_derived]
      impl #cribble::Ranged for #of {
        type Point = #point;
        const START: #cribble::Path<Self, Self::Point> = #start;
        const END: #cribble::Path<Self, Self::Point> = #end;
      }
    }
  });
  quote! {
    #[automatically_derived]
    impl #cribble::Composite for #of {
      type Ops = #ops;
    }

    #range

    #[automatically_derived]
    impl #params #cribble::Field for #ty #bounds {
      type Shape = #cribble::Whole<#of>;
      type How = #cribble::layers::Here;
      type Packed = #cribble::layers::Apart;
    }

    #[automatically_derived]
    impl #boxed #cribble::Field for #cribble::layers::Boxed<#ty, #memory> #bounds {
      type Shape = #cribble::Whole<#of>;
      type How = #cribble::layers::Through<#cribble::layers::Here>;
      type Packed = #cribble::layers::Apart;
    }
  }
}
