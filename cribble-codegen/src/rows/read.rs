//! The model of a type with members, out of the `#[cribble(..)]` on it.
use super::{Layer, MemberParts, RelationParts, RowParts, TieParts, places, write};
use crate::{
  attribute::{EARLIER, Errors, Place, Said, earlier, entries, number, one_of, text, value},
  head::{pointing, renamed, replace_in_type},
  shared::Shared,
};
use cribble_model::{
  Access, BackTie, Guarding, JoinTie, Member, Model, ModelError, NullPlace, Ops, Pair, PolicyWord,
  ReferenceTie, Relation, Tie, constant,
};
use proc_macro2::{Span, TokenStream};
use quote::{ToTokens, format_ident, quote, quote_spanned};
use std::{
  collections::{BTreeMap, BTreeSet},
  mem::take,
};
use syn::{
  Attribute, Data, DeriveInput, Error, Expr, ExprLit, ExprPath, Fields, GenericParam, Ident, Lit,
  LitInt, LitStr, Meta, Result, Type,
  ext::IdentExt,
  meta::ParseNestedMeta,
  parenthesized,
  parse::{Nothing, Parse},
  parse2,
  spanned::Spanned,
  token::Paren,
};

/// `#[derive(cribble::Entity)]`: the items of a type whose values are rows with a key.
///
/// The words are those that `cribble::Entity` describes. An error stands at the word or the member
/// that is wrong.
pub fn derive_entity(input: &DeriveInput) -> Result<TokenStream> {
  derive(input, true)
}

/// `#[derive(cribble::Composite)]`: the items of a type with members that is a value of a row.
///
/// The words are those that `cribble::Composite` describes. An error stands at the word or the member
/// that is wrong.
pub fn derive_composite(input: &DeriveInput) -> Result<TokenStream> {
  derive(input, false)
}

const ENTITY: Place = Place {
  on: "an entity",
  words: &[
    "allocator",
    "backref",
    "closed",
    "crate",
    "fields",
    "filter",
    "guarded",
    "join",
    "key",
    "name",
    "order",
    "ref",
    "revision",
    "unguarded",
    "unique",
    "was",
  ],
  again: &["backref", "join", "ref", "unique", "was"],
};

const COMPOSITE: Place = Place {
  on: "a composite",
  words: &[
    "allocator",
    "closed",
    "context",
    "crate",
    "fields",
    "filter",
    "join",
    "name",
    "ops",
    "range",
    "ref",
    "was",
  ],
  again: &["join", "ref", "was"],
};

const OF_AN_ENTITY: Place = Place {
  on: "a member of an entity",
  words: &[
    "all_bits",
    "as",
    "bytes",
    "client_nulls",
    "derived",
    "key",
    "list",
    "max",
    "name",
    "nullable",
    "nulls",
    "open",
    "ref",
    "restricted",
    "set",
    "skip",
    "unique",
    "was",
  ],
  again: &["ref", "was"],
};

const OF_A_COMPOSITE: Place = Place {
  on: "a member of a composite",
  words: &[
    "all_bits",
    "as",
    "bytes",
    "client_nulls",
    "derived",
    "list",
    "max",
    "name",
    "nullable",
    "nulls",
    "open",
    "ref",
    "restricted",
    "set",
    "skip",
    "was",
  ],
  again: &["ref", "was"],
};

/// All of them.
#[cfg(test)]
pub(crate) const PLACES: &[Place] = &[ENTITY, COMPOSITE, OF_AN_ENTITY, OF_A_COMPOSITE];

/// The words that say how a field is read, one for each layer.
const LAYERS: &[&str] = &["as", "bytes", "list", "nullable", "set"];

/// Members that one word names, `key(project_id, no)`.
struct Named {
  word: &'static str,
  at: Span,
  members: Vec<Ident>,
}

impl Named {
  fn new(word: &'static str, at: Span, members: Vec<Ident>) -> Self {
    Self { word, at, members }
  }
}

/// What stands on the type.
struct OnType {
  shared: Shared,
  name: Option<LitStr>,
  was: Vec<LitStr>,
  revision: u32,
  context: Option<Type>,
  filter: Option<Type>,
  order: Option<Type>,
  key: Option<Named>,
  unique: Vec<Named>,
  range: Option<Named>,
  relations: Vec<OnRelation>,
}

/// What stands on a field that is a member.
struct OnMember {
  field: Ident,
  ty: Type,
  doc: Option<String>,
  /// Its layers, and where their word stands.
  words: Option<(Layer, Span)>,
  name: Option<LitStr>,
  was: Vec<LitStr>,
  policy: PolicyWord,
  max: Option<u32>,
  all_bits: bool,
  nulls: Option<NullPlace>,
  client_nulls: bool,
  derived: Option<Named>,
  key: Option<Span>,
  unique: Option<Span>,
  relations: Vec<OnRelation>,
}

/// What a relation's word says.
struct OnRelation {
  name: Ident,
  target: Type,
  tie: Tied,
  policy: PolicyWord,
}

enum Tied {
  /// `ref`: the members that hold the target's key.
  By(Named),
  /// `backref`: the reference that is read backward.
  Back { of: Expr, one: bool },
  /// `join`: equal members, mine and the constants of theirs.
  On {
    on: Vec<(Ident, TokenStream)>,
    one: bool,
  },
}

fn derive(input: &DeriveInput, entity: bool) -> Result<TokenStream> {
  let input = &by_its_name(input)?;
  let mut errors = Errors::default();
  let fields = errors.keep(fields_of(input, entity));
  let mut on = OnType::new();
  let place = if entity { &ENTITY } else { &COMPOSITE };
  let said = errors.keep(on.read(input, place));

  let place = if entity {
    &OF_AN_ENTITY
  } else {
    &OF_A_COMPOSITE
  };
  let fields = fields.into_iter().flatten();
  let members: Vec<OnMember> = fields
    .filter_map(|field| errors.keep(OnMember::read(field, place)).flatten())
    .collect();

  let memory = on.shared.allocator.as_ref().map(|a| &a.0);
  for param in &input.generics.params {
    if !matches!(param, GenericParam::Type(p) if Some(&p.ident) == memory) {
      errors.add(Error::new_spanned(
        param,
        "a row takes no parameter, but for the one that `allocator = A` names: its constants stand once",
      ));
    }
  }
  if entity && errors.is_empty() {
    errors.keep(one_key(input, &on, &members));
    errors.keep(said.as_ref().map_or(Ok(()), |said| one_guard(input, said)));
  }
  errors.tell()?;
  let places = members.iter().zip(0..);
  let places = places.map(|(m, place)| (m.field.unraw().to_string(), place));
  let rows = Rows {
    input,
    said: said.unwrap_or_default(),
    on,
    places: places.collect(),
    members,
  };
  rows.items(entity)
}

/// The type with its name for each `Self`, which would be another type where the constants stand on
/// one of their own.
fn by_its_name(input: &DeriveInput) -> Result<DeriveInput> {
  let mut input = input.clone();
  let name = input.ident.clone();
  let (_, args, _) = input.generics.split_for_impl();
  let own: Type = syn::parse_quote!(#name #args);
  let words = |attributes: &mut Vec<Attribute>| {
    for attribute in attributes {
      if let Meta::List(list) = &mut attribute.meta {
        list.tokens = renamed(take(&mut list.tokens), "Self", &name);
      }
    }
  };
  words(&mut input.attrs);
  if let Data::Struct(data) = &mut input.data {
    for field in &mut data.fields {
      words(&mut field.attrs);
      replace_in_type(&mut field.ty, "Self", &own);
    }
  }
  Ok(input)
}

/// The named fields of a struct.
fn fields_of(input: &DeriveInput, entity: bool) -> Result<impl Iterator<Item = &syn::Field>> {
  let (what, derive) = if entity {
    ("an entity", "")
  } else {
    ("a composite", ", and derives `cribble::Scalar`")
  };
  let told = match &input.data {
    Data::Struct(data) => match &data.fields {
      Fields::Named(fields) => return Ok(fields.named.iter()),
      _ => format!(
        "{what} has members, which are fields with names; a type over one other is a scalar{derive}"
      ),
    },
    Data::Enum(_) => {
      format!("{what} is a struct; an enum whose variants hold nothing is a scalar{derive}")
    }
    Data::Union(_) => format!("{what} is a struct with named fields"),
  };
  Err(Error::new_spanned(&input.ident, told))
}

fn one_guard(input: &DeriveInput, said: &Said) -> Result<()> {
  match (said.at("guarded"), said.at("unguarded")) {
    (Some(_), Some(at)) => Err(Error::new(
      at,
      "one of `guarded` and `unguarded`: a row needs a guard or needs none",
    )),
    (None, None) => Err(Error::new_spanned(
      &input.ident,
      "an entity says whether its rows need a guard: write `#[cribble(guarded)]`, and implement `cribble::Guarded`, or `#[cribble(unguarded)]`",
    )),
    _ => Ok(()),
  }
}

fn one_key(input: &DeriveInput, on: &OnType, members: &[OnMember]) -> Result<()> {
  let mut keys = members.iter().filter_map(|m| m.key);
  match (&on.key, keys.next(), keys.next()) {
    (None, None, _) => Err(Error::new_spanned(
      &input.ident,
      "an entity names its key: write `#[cribble(key)]` on the member, or `#[cribble(key(a, b))]` on the type",
    )),
    (None, Some(_), Some(second)) => Err(Error::new(
      second,
      "a key of several members stands on the type, where their order is said: `#[cribble(key(a, b))]`",
    )),
    (Some(_), Some(at), _) => Err(Error::new(at, "the type names the key already")),
    _ => Ok(()),
  }
}

impl OnType {
  fn new() -> Self {
    Self {
      shared: Shared::new(),
      name: None,
      was: vec![],
      revision: 0,
      context: None,
      filter: None,
      order: None,
      key: None,
      unique: vec![],
      range: None,
      relations: vec![],
    }
  }

  fn read(&mut self, input: &DeriveInput, place: &Place) -> Result<Said> {
    place.read(&input.attrs, |word, meta| {
      match word {
        "name" => self.name = Some(text(meta, "name = \"Issue\"")?),
        "was" => self.was.push(text(meta, "was = \"Ticket\"")?),
        "revision" => {
          let stated: LitInt = value(meta, "revision = 2")?;
          let told = "a revision is a whole number from 0 to 4294967295, without a suffix";
          self.revision = number(&stated, told)?;
        }
        "context" => self.context = Some(value(meta, "context = Viewer")?),
        "filter" => self.filter = Some(value(meta, "filter = IssueFilter")?),
        "order" => self.order = Some(value(meta, "order = IssueOrder")?),
        "key" => self.key = Some(named(meta, "key", "key(project_id, no)")?),
        "unique" => {
          let of = named(meta, "unique", "unique(project_id, title)")?;
          self.unique.push(of);
        }
        "range" => {
          let of = named(meta, "range", "range(start, end)")?;
          if of.members.len() != 2 {
            let told = "a range has two ends: this is written `range(start, end)`";
            return Err(Error::new_spanned(&meta.path, told));
          }
          self.range = Some(of);
        }
        "ref" => self.relations.push(reference(meta, None)?),
        "backref" => self.relations.push(backward(meta)?),
        "join" => self.relations.push(join(meta)?),
        _ => self.shared.take(input, word, meta)?,
      }
      Ok(())
    })
  }
}

impl OnMember {
  /// `None` is a field that is left out.
  fn read(field: &syn::Field, place: &Place) -> Result<Option<Self>> {
    let Some(ident) = field.ident.clone() else {
      return Ok(None);
    };
    let mut on = Self {
      field: ident,
      ty: field.ty.clone(),
      doc: documented(&field.attrs),
      words: None,
      name: None,
      was: vec![],
      policy: PolicyWord::Unsaid,
      max: None,
      all_bits: false,
      nulls: None,
      client_nulls: false,
      derived: None,
      key: None,
      unique: None,
      relations: vec![],
    };
    let said = place.read(&field.attrs, |word, meta| {
      match word {
        "name" => on.name = Some(text(meta, "name = \"title\"")?),
        "was" => on.was.push(text(meta, "was = \"subject\"")?),
        "max" => {
          let stated: LitInt = value(meta, "max = 200")?;
          let told = "`max` is a number of bytes, from 0 to 4294967295 and without a suffix";
          on.max = Some(number(&stated, told)?);
        }
        "nulls" => {
          let known = [("first", NullPlace::First), ("last", NullPlace::Last)];
          on.nulls = Some(one_of(meta, "`nulls = first` or `nulls = last`", &known)?);
        }
        "derived" => on.derived = Some(named(meta, "derived", "derived(price, quantity)")?),
        "ref" => on.relations.push(reference(meta, Some(&on.field))?),
        word if LAYERS.contains(&word) => {
          if on.words.is_some() {
            let told = "one word stands for the outermost layer, and those further in stand in its parentheses: `nullable(list(as = Codec))`";
            return Err(Error::new_spanned(&meta.path, told));
          }
          on.words = Some((layer(word, meta)?, meta.path.span()));
        }
        _ => {}
      }
      Ok(())
    })?;
    if said.at("skip").is_some() {
      let others: Vec<&str> = place
        .words
        .iter()
        .copied()
        .filter(|w| *w != "skip")
        .collect();
      said.none_of(&others, "says nothing of a field that is left out")?;
      return Ok(None);
    }
    on.policy = match (said.at("open"), said.at("restricted")) {
      (Some(_), Some(at)) => return Err(Error::new(at, "one of `open` and `restricted`")),
      (Some(_), _) => PolicyWord::Open,
      (_, Some(_)) => PolicyWord::Restricted,
      _ => PolicyWord::Unsaid,
    };
    on.all_bits = said.at("all_bits").is_some();
    on.client_nulls = said.at("client_nulls").is_some();
    on.key = said.at("key");
    on.unique = said.at("unique");
    Ok(Some(on))
  }

  /// The neutral name.
  fn neutral(&self) -> String {
    let own = || self.field.unraw().to_string();
    self.name.as_ref().map_or_else(own, LitStr::value)
  }

  /// Where that name stands.
  fn at(&self) -> Span {
    self.name.as_ref().map_or(self.field.span(), LitStr::span)
  }
}

/// The lines of a documentation, as they were written.
fn documented(attributes: &[Attribute]) -> Option<String> {
  let lines = attributes.iter().filter_map(|a| match &a.meta {
    Meta::NameValue(of) if of.path.is_ident("doc") => match &of.value {
      Expr::Lit(ExprLit {
        lit: Lit::Str(line),
        ..
      }) => {
        let line = line.value();
        Some(line.strip_prefix(' ').unwrap_or(&line).to_owned())
      }
      _ => None,
    },
    _ => None,
  });
  let lines = lines.collect::<Vec<_>>().join("\n");
  Some(lines).filter(|l| !l.trim().is_empty())
}

/// Members in parentheses.
fn named(meta: &ParseNestedMeta<'_>, word: &'static str, written: &str) -> Result<Named> {
  let mut members = vec![];
  entries(meta, written, |entry| {
    members.push(member(entry, written)?);
    Ok(())
  })?;
  let at = meta
    .path
    .get_ident()
    .map_or_else(Span::call_site, Ident::span);
  Ok(Named::new(word, at, members))
}

fn member(entry: &ParseNestedMeta<'_>, written: &str) -> Result<Ident> {
  let name = entry.path.get_ident().cloned();
  name.ok_or_else(|| Error::new_spanned(&entry.path, format!("this is written `{written}`")))
}

/// `as = Codec`, `bytes`, `list(..)`, `set(..)`, `nullable(..)`.
fn layer(word: &str, meta: &ParseNestedMeta<'_>) -> Result<Layer> {
  match word {
    "as" => return Ok(Layer::As(Box::new(value(meta, "as = path::to::Codec")?))),
    "bytes" => return Ok(Layer::Bytes),
    _ => {}
  }
  let written = format!("{word}(as = path::to::Codec)");
  let mut inside = None;
  entries(meta, &written, |entry| {
    let next = entry.path.get_ident().map(|w| w.unraw().to_string());
    let next = next.unwrap_or_default();
    if inside.is_some() || !LAYERS.contains(&&*next) {
      let told = format!("one word for the next layer stands here: `{written}`");
      return Err(Error::new_spanned(&entry.path, told));
    }
    inside = Some(layer(&next, entry)?);
    Ok(())
  })?;
  let inside = Box::new(inside.unwrap_or(Layer::Bytes));
  Ok(match word {
    "list" => Layer::List(inside),
    "set" => Layer::Set(inside),
    _ => Layer::Nullable(inside),
  })
}

// ---- relations

/// How `one` stands around a relation's name and what it leads to, for a sort whose `words` have it.
const AROUND: &str = "one(..)";

/// `parent = Issue, by(project_id, parent_no), open`: a name and what it leads to, then the words
/// of the relation's sort, and the word for the policy last.
fn relation<T: Parse>(
  meta: &ParseNestedMeta<'_>,
  written: &str,
  words: &[&str],
  mut take: impl FnMut(&str, &ParseNestedMeta<'_>) -> Result<()>,
) -> Result<(Ident, T, PolicyWord)> {
  let told = format!("this is written `{written}`");
  let (mut first, mut policy, mut said) = (None, PolicyWord::Unsaid, BTreeSet::new());
  let mut around = false;
  entries(meta, written, |entry| {
    let name = member(entry, written)?;
    if first.is_none() {
      if name == "one" && words.contains(&AROUND) && entry.input.peek(Paren) {
        around = true;
        let written = "backref(one(desk = Desk::OWNER))";
        entries(entry, written, |entry| {
          if first.is_some() {
            let told = "`one(..)` holds a name and a reference alone, and the other words stand behind it: `backref(one(desk = Desk::OWNER), open)`";
            return Err(Error::new_spanned(&entry.path, told));
          }
          first = Some((member(entry, written)?, value(entry, written)?));
          Ok(())
        })?;
        return take("one", entry);
      }
      first = Some((name, value(entry, written)?));
      return Ok(());
    }
    if policy != PolicyWord::Unsaid {
      let told = "`open` or `restricted` stands last, and once";
      return Err(Error::new_spanned(&entry.path, told));
    }
    match &*name.unraw().to_string() {
      "open" => policy = PolicyWord::Open,
      "restricted" => policy = PolicyWord::Restricted,
      "one" if around => {
        let told =
          "`one` is said twice, around the relation and behind it: say it at one of the two";
        return Err(Error::new_spanned(&entry.path, told));
      }
      word if words.contains(&word) => {
        if !said.insert(word.to_owned()) {
          let told = format!("`{word}` is said twice");
          return Err(Error::new_spanned(&entry.path, told));
        }
        take(word, entry)?;
      }
      _ => return Err(Error::new_spanned(&entry.path, &told)),
    }
    Ok(())
  })?;
  let (name, target) = first.ok_or_else(|| Error::new_spanned(&meta.path, &told))?;
  Ok((name, target, policy))
}

/// `ref`: on the type the members stand in it, and on a member it is that one.
fn reference(meta: &ParseNestedMeta<'_>, held: Option<&Ident>) -> Result<OnRelation> {
  let (written, words): (_, &[&str]) = match held {
    Some(_) => ("ref(project = Project)", &[]),
    None => ("ref(parent = Issue, by(project_id, parent_no))", &["by"]),
  };
  let mut by = held.map(|field| Named::new("ref", field.span(), vec![field.clone()]));
  let (name, target, policy) = relation(meta, written, words, |_, entry| {
    by = Some(named(entry, "ref", "by(project_id, parent_no)")?);
    Ok(())
  })?;
  let Some(by) = by else {
    let told = format!("the members that hold the key are named: `{written}`");
    return Err(Error::new_spanned(&meta.path, told));
  };
  Ok(OnRelation {
    name,
    target,
    tie: Tied::By(by),
    policy,
  })
}

/// `backref`: the constant names the type that holds the reference, unless `by` names the constant.
fn backward(meta: &ParseNestedMeta<'_>) -> Result<OnRelation> {
  let written = "backref(comments = Comment::ISSUE)";
  let (mut one, mut by) = (false, None);
  let words = &["by", "one", AROUND];
  let (name, of, policy) = relation::<Expr>(meta, written, words, |word, entry| {
    if word == "one" {
      one = true;
      return Ok(());
    }
    let inside;
    parenthesized!(inside in entry.input);
    by = Some(inside.parse::<Expr>()?);
    inside.parse::<Nothing>().map(|_| ())
  })?;
  let (target, of) = match by {
    Some(by) => (Some(of.to_token_stream()), by),
    None => (holder(&of), of),
  };
  let Some(target) = target else {
    let told = format!(
      "the reference that is read backward is named, on the type that holds it: `{written}`"
    );
    return Err(Error::new_spanned(of, told));
  };
  Ok(OnRelation {
    name,
    target: parse2(target)?,
    tie: Tied::Back { of, one },
    policy,
  })
}

/// The type whose constant that is: `Comment` of `Comment::ISSUE`, and `User` of
/// `User::HOME.to(Place::COUNTRY)`.
fn holder(of: &Expr) -> Option<TokenStream> {
  match of {
    Expr::MethodCall(call) => holder(&call.receiver),
    Expr::Path(ExprPath {
      qself: None, path, ..
    }) if path.segments.len() > 1 => {
      let mut path = path.clone();
      path.segments.pop();
      path.segments.pop_punct();
      Some(path.to_token_stream())
    }
    _ => None,
  }
}

/// `join`: a lone name on the right is a member of the other side.
fn join(meta: &ParseNestedMeta<'_>) -> Result<OnRelation> {
  let written = "join(beside = Comment, on(project_id = project_id))";
  let (mut one, mut on) = (false, vec![]);
  let (name, target, policy) = relation::<Type>(meta, written, &["on", "one"], |word, entry| {
    if word == "one" {
      one = true;
      return Ok(());
    }
    let written = "on(project_id = project_id)";
    entries(entry, written, |pair| {
      on.push((member(pair, written)?, value::<Expr>(pair, written)?));
      Ok(())
    })
  })?;
  if on.is_empty() {
    let told = format!("the members that are equal are named: `{written}`");
    return Err(Error::new_spanned(&meta.path, told));
  }
  let its = |its: Expr| match &its {
    Expr::Path(of) => match of.path.get_ident() {
      Some(field) => {
        let constant = constant_of(field);
        quote_spanned!(constant.span()=> <#target>::#constant)
      }
      None => its.into_token_stream(),
    },
    _ => its.into_token_stream(),
  };
  let on = on.into_iter().map(|(mine, i)| (mine, its(i))).collect();
  Ok(OnRelation {
    name,
    tie: Tied::On { on, one },
    target,
    policy,
  })
}

/// The constant of a member or a relation of that name, which points at it.
fn constant_of(name: &Ident) -> Ident {
  Ident::new(&constant(&name.to_string()), pointing(name.span()))
}

// ---- the model

/// All that was said.
struct Rows<'a> {
  input: &'a DeriveInput,
  said: Said,
  on: OnType,
  /// The place of each member, by its field.
  places: BTreeMap<String, usize>,
  members: Vec<OnMember>,
}

impl Rows<'_> {
  /// The relations, in their order: those of the members, then those of the type.
  fn relations(&self) -> impl DoubleEndedIterator<Item = &OnRelation> {
    let of = self.members.iter().flat_map(|m| &m.relations);
    of.chain(&self.on.relations)
  }

  /// The place of the member that a word names.
  fn place(&self, field: &Ident) -> Result<usize> {
    let of = self.places.get(&field.unraw().to_string());
    of.copied().ok_or_else(|| {
      let mut told = format!("`{}` has no member `{field}`", self.input.ident);
      if let Some(m) = self.members.iter().find(|m| field.unraw() == m.neutral()) {
        told = format!(
          "the words name a member by its field, which is `{}`",
          m.field
        );
      }
      Error::new(field.span(), told)
    })
  }

  /// The neutral names of the members that a word names.
  fn neutral<'n>(&self, fields: impl IntoIterator<Item = &'n Ident>) -> Result<Vec<String>> {
    let of = |field| Ok(self.members[self.place(field)?].neutral());
    fields.into_iter().map(of).collect()
  }

  fn items(self, entity: bool) -> Result<TokenStream> {
    let model = self.model(entity)?;
    model.check().map_err(|why| self.wrong(&model, &why))?;
    let ident = self.input.ident.span();
    let asked = self.said.at("guarded").or(self.said.at("ops"));
    let key = self.members.iter().find_map(|m| m.key);
    let key = self.said.at("key").or(key);
    let members = self.members.iter().map(|m| {
      let field = &m.field;
      MemberParts {
        constant: constant_of(field),
        read: quote!(&self.#field),
        typed: false,
        ty: m.ty.clone(),
        words: m.words.as_ref().map(|w| w.0.clone()),
      }
    });
    let relations = self.relations().map(|r| {
      let tie = match &r.tie {
        Tied::By(by) => match &*by.members {
          [one] => TieParts::Held(self.place(one)?),
          by => TieParts::Reference(by.iter().map(|m| self.place(m)).collect::<Result<_>>()?),
        },
        Tied::Back { of, one } => TieParts::Back {
          of: of.to_token_stream(),
          one: *one,
        },
        Tied::On { on, one } => {
          let pair = |(mine, its): &(Ident, TokenStream)| Ok((self.place(mine)?, its.clone()));
          TieParts::Join {
            on: on.iter().map(pair).collect::<Result<_>>()?,
            one: *one,
          }
        }
      };
      Ok(RelationParts {
        constant: constant_of(&r.name),
        target: r.target.clone(),
        tie,
      })
    });
    let parts = RowParts {
      head: self.on.shared.head(self.input),
      vis: self.input.vis.clone(),
      beside: self
        .said
        .at("fields")
        .map(|_| format_ident!("{}Fields", self.input.ident)),
      filter: self.on.filter.clone(),
      order: self.on.order.clone(),
      context: self.on.context.clone(),
      asked: asked.unwrap_or(ident),
      key: key.unwrap_or(ident),
      places: places(&model),
      members: members.collect(),
      relations: relations.collect::<Result<_>>()?,
    };
    Ok(write(&model, &parts, &self.on.shared.cribble()))
  }

  fn model(&self, entity: bool) -> Result<Model> {
    let on = &self.on;
    let ident = self.input.ident.unraw().to_string();
    let name = on.name.as_ref().map_or(ident, LitStr::value);
    let mut model = if entity {
      let key = match &on.key {
        Some(key) => self.neutral(&key.members)?,
        None => {
          let of = self.members.iter().filter(|m| m.key.is_some());
          of.map(OnMember::neutral).collect()
        }
      };
      let key: Vec<&str> = key.iter().map(String::as_str).collect();
      let guarding = match self.said.at("guarded") {
        Some(_) => Guarding::Guarded,
        None => Guarding::Unguarded,
      };
      Model::entity(name, "", &key, guarding)
    } else {
      let guarding = match &on.context {
        Some(by) => Guarding::Inside(by.to_token_stream().to_string()),
        None => Guarding::Anywhere,
      };
      Model::composite(name, "", on.shared.ops.unwrap_or(Ops::Opaque)).with_guarding(guarding)
    };
    let alone = self.members.iter().filter(|m| m.unique.is_some());
    let unique = on.unique.iter().map(|of| self.neutral(&of.members));
    let unique = alone.map(|m| Ok(vec![m.neutral()])).chain(unique);
    model = model
      .with_rust(self.input.ident.to_string())
      .with_was(on.was.iter().map(LitStr::value).collect())
      .with_revision(on.revision)
      .with_closed(self.said.at("closed").is_some())
      .with_unique(unique.collect::<Result<_>>()?)
      .with_members(
        self
          .members
          .iter()
          .map(|m| self.member(m))
          .collect::<Result<_>>()?,
      )
      .with_relations(
        self
          .relations()
          .map(|r| self.relation(r))
          .collect::<Result<_>>()?,
      );
    if let Some(range) = &on.range {
      let ends = self.neutral(&range.members)?;
      if let [start, end] = &*ends {
        model = model.with_range(start, end);
      }
    }
    if let Some(param) = on.shared.param() {
      model = model.with_allocator(param);
    }
    Ok(model)
  }

  fn member(&self, on: &OnMember) -> Result<Member> {
    let derived = on.derived.iter().flat_map(|of| &of.members);
    let mut member = Member::new(on.neutral(), on.ty.to_token_stream().to_string())
      .with_access(Access::Field(on.field.to_string()))
      .with_was(on.was.iter().map(LitStr::value).collect())
      .with_policy(on.policy)
      .with_all_bits(on.all_bits)
      .with_client_nulls(on.client_nulls)
      .with_derived(self.neutral(derived)?);
    if let Some(doc) = &on.doc {
      member = member.with_doc(doc);
    }
    if let Some(words) = &on.words {
      member = member.with_words(words.0.words());
    }
    if let Some(max) = on.max {
      member = member.with_max(max);
    }
    if let Some(nulls) = on.nulls {
      member = member.with_nulls(nulls);
    }
    Ok(member)
  }

  fn relation(&self, on: &OnRelation) -> Result<Relation> {
    let tie = match &on.tie {
      Tied::By(by) => Tie::Reference(ReferenceTie::new(self.neutral(&by.members)?)),
      Tied::Back { of, one } => {
        Tie::Back(BackTie::new(of.to_token_stream().to_string()).with_one(*one))
      }
      Tied::On { on, one } => {
        let mine = self.neutral(on.iter().map(|pair| &pair.0))?;
        let its = on.iter().map(|pair| pair.1.to_string());
        let on = mine.into_iter().zip(its).map(|(m, i)| Pair::new(m, i));
        Tie::Join(JoinTie::new(on.collect()).with_one(*one))
      }
    };
    let to = match &on.target {
      Type::Path(of) => of.path.segments.last().map(|s| s.ident.unraw().to_string()),
      _ => None,
    };
    let target = on.target.to_token_stream().to_string();
    let to = to.unwrap_or_else(|| target.clone());
    Ok(Relation::new(on.name.unraw().to_string(), to, target, tie).with_policy(on.policy))
  }

  /// What is wrong, and what to write, where the user wrote it. Of two alike it is the second.
  fn wrong(&self, model: &Model, why: &ModelError) -> Error {
    let member = |is: &dyn Fn(&OnMember) -> bool| self.members.iter().rfind(|m| is(m));
    let relation = |is: &dyn Fn(&OnRelation) -> bool| {
      let of = self.relations().rfind(|r| is(r));
      of.map(|r| r.name.span())
    };
    let named = |name: &str| member(&|m| m.neutral() == name).map(OnMember::at);
    let was = || self.members.iter().flat_map(|m| &m.was);
    let (at, more) = match why {
      ModelError::Name(e) if e.name() == model.definition().name() => {
        (self.on.name.as_ref().map(LitStr::span), None)
      }
      ModelError::Name(e) => {
        let earlier = || was().chain(&self.on.was).find(|w| w.value() == e.name());
        let at = named(e.name()).or_else(|| earlier().map(LitStr::span));
        (at, None)
      }
      ModelError::Twice(e) => {
        let members = self.members.iter().filter(|m| m.neutral() == e.name());
        let relations = self.relations().filter(|r| r.name.unraw() == e.name());
        let now = members.count() + relations.count();
        if let Some(at) = earlier(e.name(), now, was(), &self.on.was) {
          (Some(at), Some(EARLIER))
        } else if let Some(at) = relation(&|r| r.name.unraw() == e.name()) {
          (Some(at), Some("give the relation another name"))
        } else {
          let more = "write `#[cribble(name = \"..\")]` on one";
          (named(e.name()), Some(more))
        }
      }
      ModelError::SameConstant(e) => match relation(&|r| constant_of(&r.name) == e.constant()) {
        Some(at) => (Some(at), Some("give the relation another name")),
        None => {
          let of = member(&|m| constant_of(&m.field) == e.constant());
          (
            of.map(|m| m.field.span()),
            Some("call one of the fields something else"),
          )
        }
      },
      ModelError::KeySize(_) => {
        let of = self.on.key.as_ref().and_then(|k| k.members.last());
        (of.map(Ident::span), None)
      }
      ModelError::Repeated(e) => {
        let words = self.on.key.iter().chain(&self.on.unique);
        let words = words.chain(&self.on.range);
        let words = words.chain(self.relations().filter_map(|r| match &r.tie {
          Tied::By(by) => Some(by),
          _ => None,
        }));
        let words = words.chain(self.members.iter().filter_map(|m| m.derived.as_ref()));
        let of = words.filter(|w| w.word == e.word()).find_map(|w| {
          let same = |m: &&Ident| {
            let of = self.place(m).map(|place| self.members[place].neutral());
            of.is_ok_and(|name| name == e.member())
          };
          w.members.iter().filter(same).nth(1)
        });
        (of.map(Ident::span), None)
      }
      ModelError::SameUnique(e) => {
        let type_unique = self.on.unique.iter().rev().find(|u| {
          self
            .neutral(&u.members)
            .is_ok_and(|names| names == e.members())
        });
        let at = type_unique.map(|u| u.at).or_else(|| {
          let [only] = e.members() else {
            return None;
          };
          member(&|m| m.unique.is_some() && m.neutral() == *only).and_then(|m| m.unique)
        });
        (at, None)
      }
      ModelError::NullKey(e) => (named(e.member()), None),
      ModelError::Nested(e) => {
        let of = member(&|m| m.neutral() == e.member()).and_then(|m| m.words.as_ref());
        (
          of.map(|w| w.1),
          Some("`#[cribble(skip)]` leaves the field out"),
        )
      }
      ModelError::Derived(e) => {
        let of = member(&|m| m.neutral() == e.member()).and_then(|m| m.derived.as_ref());
        let of = of.and_then(|w| {
          w.members.iter().find(|m| {
            let of = self.place(m).map(|place| self.members[place].neutral());
            of.is_ok_and(|name| name == e.source())
          })
        });
        (of.map(Ident::span), None)
      }
      ModelError::Pairs(e) => (relation(&|r| r.name.unraw() == e.relation()), None),
      ModelError::Operators(_) => (
        self.said.at("ops"),
        Some("it has `opaque`, `equal` or `ordered`"),
      ),
      _ => (None, None),
    };
    let told = more.map_or_else(|| why.to_string(), |more| format!("{why}: {more}"));
    Error::new(at.unwrap_or(self.input.ident.span()), told)
  }
}
