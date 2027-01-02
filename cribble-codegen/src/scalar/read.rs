//! A scalar's model out of a type with `#[cribble(..)]` on it.
use super::{EnumParts, NewtypeParts, write_enum, write_newtype};
use crate::{
  attribute::{EARLIER, Errors, Place, Said, earlier, entries, number, one_of, text, value},
  head::replace_in_type,
  shared::Shared,
};
use cribble_model::{
  CatchAll, EnumModel, EnumValue, Flag, ModelError, NewtypeModel, Ops, Store, Words,
};
use proc_macro2::{Span, TokenStream};
use quote::ToTokens;
use syn::{
  Data, DataEnum, DeriveInput, Error, Fields, GenericParam, Ident, LitInt, LitStr, Member, Result,
  Type, ext::IdentExt, meta::ParseNestedMeta,
};

/// `#[derive(cribble::Scalar)]`: the items of an enum, of a type over one other, or of a set of
/// flags.
///
/// The words are those that `cribble::Scalar` describes. An error stands at the word, the variant or
/// the field that is wrong.
pub fn derive_scalar(input: &DeriveInput) -> Result<TokenStream> {
  match &input.data {
    Data::Enum(data) => enumeration(input, data),
    Data::Struct(data) => newtype(input, &data.fields),
    Data::Union(data) => Err(Error::new_spanned(
      data.union_token,
      "a union is no scalar: cribble cannot tell which of its fields is there",
    )),
  }
}

/// All of its places.
#[cfg(test)]
pub(crate) const PLACES: &[Place] = &[ENUM, VARIANT, HELD, NEWTYPE, FIELD];

// ---- an enum

const ENUM: Place = Place {
  on: "an enum",
  words: &["allocator", "crate", "name", "ops", "store", "was"],
  again: &["was"],
};

const VARIANT: Place = Place {
  on: "a variant",
  words: &["name", "number", "unknown", "was"],
  again: &["was"],
};

const HELD: Place = Place {
  on: "the value of a catch-all",
  words: &[],
  again: &[],
};

/// What the user wrote for a value, for the errors about it.
struct Spot {
  /// Where its name stands.
  name: Span,
  /// Its earlier names.
  was: Vec<LitStr>,
  /// Where its number stands.
  number: Span,
  /// Its discriminant, which is not taken for the number: whoever orders the variants anew would
  /// change what is stored.
  discriminant: Option<String>,
}

fn enumeration(input: &DeriveInput, data: &DataEnum) -> Result<TokenStream> {
  let (mut shared, mut errors) = (Shared::new(), Errors::default());
  let (mut name, mut was, mut store) = (None, vec![], None);
  let said = errors.keep(ENUM.read(&input.attrs, |word, meta| {
    match word {
      "name" => name = Some(text(meta, "name = \"State\"")?),
      "was" => was.push(text(meta, "was = \"Status\"")?),
      "store" => {
        let written = "`store = name` or `store = number`";
        let known = [("name", Store::Name), ("number", Store::Number)];
        store = Some(one_of(meta, written, &known)?);
      }
      _ => shared.take(input, word, meta)?,
    }
    Ok(())
  }));
  let of_name = name.as_ref().map_or(input.ident.span(), LitStr::span);

  let (mut values, mut variants, mut spots) = (vec![], vec![], vec![]);
  let mut unknown: Option<(Ident, Type)> = None;
  for variant in &data.variants {
    let Some(read) = errors.keep(read_variant(variant)) else {
      continue;
    };
    match read {
      Variant::Value(value, spot) => {
        values.push(value);
        variants.push(variant.ident.clone());
        spots.push(spot);
      }
      Variant::Unknown(_) if unknown.is_some() => {
        errors.add(Error::new_spanned(
          &variant.ident,
          "an enum has one catch-all, and this is the second",
        ));
      }
      Variant::Unknown(ty) => unknown = Some((variant.ident.clone(), ty)),
    }
  }
  let memory = shared.allocator.as_ref().map(|a| &a.0);
  for param in &input.generics.params {
    if !matches!(param, GenericParam::Type(p) if Some(&p.ident) == memory) {
      errors.add(Error::new_spanned(
        param,
        "an enum that is a scalar takes no parameter, but for the one that `allocator = A` names: its names stand once",
      ));
    }
  }
  errors.tell()?;

  let rust = input.ident.unraw().to_string();
  let named = name.map_or_else(|| rust.clone(), |n| n.value());
  let mut model = EnumModel::new(named, "", values)
    .with_was(was.iter().map(LitStr::value).collect())
    .with_ops(shared.ops.unwrap_or(Ops::Equal))
    .with_rust(input.ident.to_string());
  if let Some(store) = store {
    model = model.with_store(store);
  }
  if let Some((variant, ty)) = &unknown {
    let ty = ty.to_token_stream().to_string();
    model = model.with_unknown(CatchAll::new(variant.to_string(), ty));
  }
  if let Some(param) = shared.param() {
    model = model.with_allocator(param);
  }
  model.check().map_err(|why| {
    let ops = said.as_ref().and_then(|s| s.at("ops"));
    match why {
      ModelError::Operators(_) => Error::new(
        ops.unwrap_or(of_name),
        format!("{why}: it has `opaque`, `equal` or `ordered`"),
      ),
      _ => wrong(&model, &why, &spots, &was, of_name, input.ident.span()),
    }
  })?;
  let parts = EnumParts {
    head: shared.head(input),
    variants,
    unknown,
  };
  Ok(write_enum(&model, &parts, &shared.cribble()))
}

enum Variant {
  Value(EnumValue, Spot),
  Unknown(Type),
}

fn read_variant(variant: &syn::Variant) -> Result<Variant> {
  let (mut name, mut was, mut stated) = (None, vec![], None);
  let said = VARIANT.read(&variant.attrs, |word, meta| {
    match word {
      "name" => name = Some(text(meta, "name = \"todo\"")?),
      "was" => was.push(text(meta, "was = \"open\"")?),
      "number" => stated = Some(value::<LitInt>(meta, "number = 1")?),
      _ => {}
    }
    Ok(())
  })?;
  if said.at("unknown").is_some() {
    said.none_of(
      &["name", "number", "was"],
      "says nothing of a catch-all: what it holds has the name or the number",
    )?;
    return match &variant.fields {
      Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
        let held = &fields.unnamed[0];
        HELD.read(&held.attrs, |_, _| Ok(()))?;
        Ok(Variant::Unknown(held.ty.clone()))
      }
      _ => Err(Error::new_spanned(
        &variant.ident,
        format!(
          "a catch-all holds one value: `{0}(u32)` for a number, `{0}(String)` for a name",
          variant.ident
        ),
      )),
    };
  }
  if !matches!(variant.fields, Fields::Unit) {
    return Err(Error::new_spanned(
      &variant.ident,
      format!(
        "`{}` holds a value, and a scalar's variants hold none; if it is the catch-all, write `#[cribble(unknown)]` on it",
        variant.ident
      ),
    ));
  }
  let earlier = was.iter().map(LitStr::value).collect();
  let mut value = EnumValue::new(variant.ident.to_string()).with_was(earlier);
  if let Some(name) = &name {
    value = value.with_name(name.value());
  }
  if let Some(stated) = &stated {
    let told = "a value's number is a whole number from 0 to 4294967295, without a suffix";
    value = value.with_number(number(stated, told)?);
  }
  let discriminant = variant.discriminant.as_ref();
  let spot = Spot {
    name: name.as_ref().map_or(variant.ident.span(), LitStr::span),
    was,
    number: stated.as_ref().map_or(variant.ident.span(), LitInt::span),
    discriminant: discriminant.map(|(_, v)| v.to_token_stream().to_string()),
  };
  Ok(Variant::Value(value, spot))
}

/// What is wrong, and what to write, where the user wrote it. Of two alike it is the second.
fn wrong(
  model: &EnumModel,
  why: &ModelError,
  spots: &[Spot],
  own: &[LitStr],
  name: Span,
  ty: Span,
) -> Error {
  let last = |is: &dyn Fn(&EnumValue) -> bool| spots.get(model.values().iter().rposition(is)?);
  let named = |n: &str| last(&|v| v.name() == n);
  let was = || spots.iter().flat_map(|s| &s.was);
  let another = "write `#[cribble(name = \"..\")]` on one";
  let (at, more) = match why {
    ModelError::Name(e) if e.name() == model.name() => (Some(name), None),
    ModelError::Name(e) => {
      let earlier = || own.iter().chain(was()).find(|w| w.value() == e.name());
      let at = named(e.name()).map(|s| s.name);
      (at.or_else(|| earlier().map(LitStr::span)), None)
    }
    ModelError::Twice(e) => {
      let now = model.values().iter().filter(|v| v.name() == e.name());
      match earlier(e.name(), now.count(), was(), own) {
        Some(at) => (Some(at), Some(EARLIER.to_owned())),
        None => (named(e.name()).map(|s| s.name), Some(another.to_owned())),
      }
    }
    // of an open one the whole enum is meant, and otherwise its numbers
    ModelError::Unstored(e) if !e.is_open() => {
      let first = model.values().iter().position(|v| v.number().is_some());
      (first.map(|i| spots[i].number), None)
    }
    ModelError::Folded(e) => match named(e.second()) {
      Some(s) => (Some(s.name), Some(another.to_owned())),
      None => (
        was().rfind(|w| w.value() == e.second()).map(LitStr::span),
        Some(EARLIER.to_owned()),
      ),
    },
    ModelError::SameNumber(e) => {
      let spot = last(&|v| v.number() == Some(e.number()));
      (spot.map(|s| s.number), None)
    }
    ModelError::NoNumber(e) => {
      let spot = named(e.value());
      let more = match spot.and_then(|s| s.discriminant.as_ref()) {
        Some(n) => format!("write `#[cribble(number = {n})]` on it"),
        None => "write `#[cribble(number = 1)]` on it, with a number of its own".to_owned(),
      };
      (spot.map(|s| s.name), Some(more))
    }
    ModelError::NoValue(_) => (None, Some("a scalar has one at least".to_owned())),
    _ => (None, None),
  };
  let told = more.map_or_else(|| why.to_string(), |more| format!("{why}: {more}"));
  Error::new(at.unwrap_or(ty), told)
}

// ---- a type over one other

const NEWTYPE: Place = Place {
  on: "a type over one other",
  words: &["all_bits", "allocator", "borrows", "crate", "flags", "ops"],
  again: &[],
};

const FIELD: Place = Place {
  on: "a scalar's field",
  words: &["as", "bytes", "skip"],
  again: &[],
};

fn newtype(input: &DeriveInput, fields: &Fields) -> Result<TokenStream> {
  let (mut shared, mut errors) = (Shared::new(), Errors::default());
  let (mut borrows, mut flags) = (false, vec![]);
  let said = errors.keep(NEWTYPE.read(&input.attrs, |word, meta| {
    match word {
      "all_bits" => {}
      "borrows" => borrows = one_of(meta, "`borrows = inner`", &[("inner", true)])?,
      "flags" => flags = read_flags(meta)?,
      _ => shared.take(input, word, meta)?,
    }
    Ok(())
  }));

  let (mut inside, mut skipped) = (None, vec![]);
  for (field, member) in fields.iter().zip(fields.members()) {
    let Some(words) = errors.keep(read_field(field)) else {
      continue;
    };
    match words {
      Field::Skipped(at) => skipped.push((member, at)),
      Field::Value(_) if inside.is_some() => {
        errors.add(Error::new_spanned(
          field,
          "a scalar holds one value, and this is the second: `#[cribble(skip)]` leaves a field out, and a type with members derives `cribble::Composite`",
        ));
      }
      Field::Value(codec) => inside = Some((member, field.ty.clone(), codec)),
    }
  }
  let word = |w| said.as_ref().and_then(|s| s.at(w));
  let asked = word("flags").or(word("ops"));
  let asked = asked.unwrap_or_else(Span::call_site);
  if let Some(said) = &said
    && !flags.is_empty()
  {
    let over =
      "says nothing of a set of flags, which lies over an integer and has operators of its own";
    errors.keep(said.none_of(&["all_bits", "borrows", "ops"], over));
  }
  errors.tell()?;
  let Some((member, mut ty, mut codec)) = inside else {
    return Err(Error::new_spanned(
      &input.ident,
      "a scalar holds one value: this is written over its type, `struct UserId(i64)`",
    ));
  };
  let head = shared.head(input);
  let ident = &input.ident;
  let (_, args, _) = input.generics.split_for_impl();
  let own: Type = syn::parse_quote!(#ident #args);
  replace_in_type(&mut ty, "Self", &own);
  if let Some((Some(of), _)) = &mut codec {
    replace_in_type(of, "Self", &own);
  }
  let speaks = match &codec {
    Some((codec, _)) => codec.as_deref(),
    None => Some(&ty),
  };
  let open = speaks.is_some_and(|ty| head.is_open(ty));
  if let Some(at) = word("borrows").filter(|_| open && shared.allocator.is_some()) {
    return Err(Error::new(
      at,
      "a type with `allocator` lends its own values from any memory, and the compiler cannot tell those from what a parameter borrows: leave `borrows = inner` out, or name a type in place of the parameter",
    ));
  }
  let more = match (&codec, skipped.first()) {
    (Some((_, at)), _) => Some((*at, "which needs no word")),
    (_, Some((_, at))) => Some((
      *at,
      "and has no other field: its constants could not fill one",
    )),
    _ => None,
  };
  if let Some((at, why)) = more.filter(|_| !flags.is_empty()) {
    let told = format!("a set of flags lies over an integer, {why}");
    return Err(Error::new(at, told));
  }

  let written = |m: &Member| m.to_token_stream().to_string();
  let rust = ty.to_token_stream().to_string();
  let mut model = NewtypeModel::new(input.ident.to_string(), "", rust)
    .with_field(written(&member))
    .with_all_bits(word("all_bits").is_some())
    .with_borrows_inner(borrows)
    .with_flags(flags.iter().map(|f| f.1.clone()).collect())
    .with_skipped(skipped.iter().map(|s| written(&s.0)).collect());
  let codec = match codec {
    Some((Some(codec), _)) => {
      model = model.with_words(Words::As(codec.to_token_stream().to_string()));
      Some(*codec)
    }
    Some((None, _)) => {
      model = model.with_words(Words::Bytes);
      None
    }
    None => None,
  };
  if let Some(ops) = shared.ops {
    model = model.with_ops(ops);
  }
  if let Some(param) = shared.param() {
    model = model.with_allocator(param);
  }
  model.check().map_err(|why| {
    let flag = |name: &str| flags.iter().rfind(|f| f.1.name() == name);
    let at = match &why {
      ModelError::Name(e) => flag(e.name()).map(|f| f.0.span()),
      ModelError::Twice(e) => flag(e.name()).map(|f| f.0.span()),
      ModelError::Bits(e) => flag(e.flag()).map(|f| f.2),
      _ => None,
    };
    Error::new(at.unwrap_or(input.ident.span()), &why)
  })?;
  let parts = NewtypeParts {
    head,
    field: (member, ty),
    codec,
    skipped,
    flags: (input.vis.clone(), flags.into_iter().map(|f| f.0).collect()),
    asked,
    all_bits: word("all_bits").unwrap_or_else(Span::call_site),
  };
  Ok(write_newtype(&model, &parts, &shared.cribble()))
}

/// `flags(READ = 1, WRITE = 2)`: each name, its flag, and where the bits stand.
fn read_flags(meta: &ParseNestedMeta<'_>) -> Result<Vec<(Ident, Flag, Span)>> {
  let mut flags = vec![];
  entries(meta, "flags(READ = 1, WRITE = 2)", |flag| {
    let written = "READ = 1";
    let Some(name) = flag.path.get_ident() else {
      let told = format!("this is written `{written}`");
      return Err(Error::new_spanned(&flag.path, told));
    };
    let bits: LitInt = value(flag, written)?;
    let told = "the bits of a flag are a whole number, such as `1`, `0x10` or `0b100`";
    let of = Flag::new(name.unraw().to_string(), number(&bits, told)?);
    flags.push((name.clone(), of, bits.span()));
    Ok(())
  })?;
  Ok(flags)
}

enum Field {
  /// The value, with its word and where that stands: `as = Path` or, without a path, `bytes`.
  Value(Option<(Option<Box<Type>>, Span)>),
  /// Left out, and where that is said.
  Skipped(Span),
}

fn read_field(field: &syn::Field) -> Result<Field> {
  let mut codec = None;
  let said: Said = FIELD.read(&field.attrs, |word, meta| {
    if word == "as" {
      codec = Some(value::<Type>(meta, "as = path::to::Codec")?);
    }
    Ok(())
  })?;
  if let Some(at) = said.at("skip") {
    said.none_of(&["as", "bytes"], "says nothing of a field that is left out")?;
    return Ok(Field::Skipped(at));
  }
  match (codec, said.at("as"), said.at("bytes")) {
    (_, Some(_), Some(at)) => Err(Error::new(
      at,
      "one word says how a value is read: `as = ..` or `bytes`",
    )),
    (Some(codec), Some(at), _) => Ok(Field::Value(Some((Some(Box::new(codec)), at)))),
    (_, _, Some(at)) => Ok(Field::Value(Some((None, at)))),
    _ => Ok(Field::Value(None)),
  }
}
