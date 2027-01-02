//! The words of `#[cribble(..)]`, and where each stands.
use proc_macro2::{Delimiter, Span};
use std::collections::BTreeMap;
use syn::{
  Attribute, Error, Ident, LitInt, LitStr, Meta, Result, Token,
  ext::IdentExt,
  meta::ParseNestedMeta,
  parse::{Parse, ParseStream},
};

#[cfg(test)]
mod tests;

/// Every word of cribble's derives, and what it stands on.
const WORDS: &[(&str, &str)] = &[
  ("all_bits", "a member or a type over one other"),
  ("allocator", "a type"),
  ("as", "a field"),
  ("at", "a field of a filter or a variant of an order"),
  ("backref", "an entity"),
  ("borrows", "a type over one other"),
  ("bytes", "a field"),
  ("client_nulls", "a member"),
  ("closed", "an entity or a composite"),
  ("context", "a composite"),
  ("crate", "a type"),
  ("derived", "a member"),
  ("desc", "a variant of an order"),
  ("fields", "an entity, a composite, a filter or an order"),
  ("filter", "an entity or a composite"),
  ("flags", "a type over an integer"),
  ("guarded", "an entity"),
  ("join", "an entity or a composite"),
  ("key", "an entity or its member"),
  ("list", "a member"),
  ("max", "a member"),
  (
    "name",
    "an entity, a composite, an enum, a member or a variant",
  ),
  ("nullable", "a member"),
  ("nulls", "a member or a variant of an order"),
  ("number", "a variant"),
  ("of", "a filter or an order"),
  ("open", "a member"),
  ("ops", "a scalar or a composite"),
  ("order", "an entity"),
  ("range", "a composite"),
  ("ref", "an entity, a composite or a member"),
  ("restricted", "a member"),
  ("revision", "an entity"),
  ("set", "a member"),
  ("skip", "a field"),
  ("store", "an enum"),
  ("unguarded", "an entity"),
  ("unique", "an entity or its member"),
  ("unknown", "a variant"),
  (
    "was",
    "an entity, a composite, an enum, a member or a variant",
  ),
  ("with", "a field of a filter"),
];

/// Words that a message of cribble's names, and that nothing takes yet.
const LATER: &[&str] = &["regex"];

/// A place where the attribute may stand.
pub(crate) struct Place {
  /// The place, as a message names it.
  pub(crate) on: &'static str,
  /// The words that it takes.
  pub(crate) words: &'static [&'static str],
  /// Those that may stand several times: each time they name one thing more.
  pub(crate) again: &'static [&'static str],
}

/// The words that stand at a place, each with its position.
#[derive(Default)]
pub(crate) struct Said(BTreeMap<String, Span>);

impl Said {
  /// Where that word stands, if it was said.
  pub(crate) fn at(&self, word: &str) -> Option<Span> {
    self.0.get(word).copied()
  }

  /// Refuses the first of `words` that was said.
  pub(crate) fn none_of(&self, words: &[&str], why: &str) -> Result<()> {
    match words.iter().find_map(|w| Some((w, self.at(w)?))) {
      Some((word, at)) => Err(Error::new(at, format!("`{word}` {why}"))),
      None => Ok(()),
    }
  }
}

impl Place {
  /// Hands each word of cribble's attributes to `take`, in order. A word that does not stand here is
  /// refused, and so is one that is said twice. Another crate's attributes are left alone.
  pub(crate) fn read(
    &self,
    attributes: &[Attribute],
    mut take: impl FnMut(&str, &ParseNestedMeta<'_>) -> Result<()>,
  ) -> Result<Said> {
    let mut said = BTreeMap::new();
    for attribute in attributes
      .iter()
      .filter(|a| a.path().get_ident().is_some_and(|w| w.unraw() == "cribble"))
    {
      if !matches!(attribute.meta, Meta::List(_)) {
        return Err(Error::new_spanned(
          &attribute.meta,
          "the words stand in parentheses: `#[cribble(..)]`",
        ));
      }
      attribute.parse_nested_meta(|meta| {
        let word = meta.path.get_ident().map(|w| w.unraw().to_string());
        let word = word.unwrap_or_default();
        if !self.words.contains(&&*word) {
          return Err(Error::new_spanned(&meta.path, self.refuses(&word)));
        }
        if said.contains_key(&word) && !self.again.contains(&&*word) {
          return Err(Error::new_spanned(
            &meta.path,
            format!("`{word}` is said twice"),
          ));
        }
        take(&word, &meta)?;
        // a word with something behind it has read that by now, and looked for the end itself
        ended(meta.input, &format!("this is written `{word}`"))?;
        let at = meta
          .path
          .get_ident()
          .map_or_else(Span::call_site, Ident::span);
        said.insert(word, at);
        Ok(())
      })?;
    }
    Ok(Said(said))
  }

  fn refuses(&self, word: &str) -> String {
    let told = match WORDS.iter().find(|w| w.0 == word) {
      Some((_, on)) => format!("`{word}` stands on {on}"),
      None if LATER.contains(&word) => format!("cribble does not have `{word}` yet"),
      None => "cribble has no such word".to_owned(),
    };
    if self.words.is_empty() {
      return format!("{told}; on {} stands none", self.on);
    }
    let here: Vec<String> = self.words.iter().map(|w| format!("`{w}`")).collect();
    format!("{told}; on {} stand {}", self.on, here.join(", "))
  }
}

/// Refuses what stands behind a word that is whole: a comma stands there, or nothing.
pub(crate) fn ended(input: ParseStream<'_>, told: &str) -> Result<()> {
  if input.is_empty() || input.peek(Token![,]) {
    return Ok(());
  }
  Err(input.error(told))
}

/// What stands behind `word =`. Where it is missing or is something else, the message shows how the
/// whole is written.
pub(crate) fn value<T: Parse>(meta: &ParseNestedMeta<'_>, written: &str) -> Result<T> {
  let told = format!("this is written `{written}`");
  let value = meta
    .value()
    .map_err(|_| Error::new_spanned(&meta.path, &told))?;
  let read = value.parse().map_err(|e| Error::new(e.span(), &told))?;
  ended(value, &told).map(|()| read)
}

/// What stands in the parentheses behind a word, `flags(READ = 1)`. There is one entry at least.
pub(crate) fn entries(
  meta: &ParseNestedMeta<'_>,
  written: &str,
  mut take: impl FnMut(&ParseNestedMeta<'_>) -> Result<()>,
) -> Result<()> {
  let told = format!("this is written `{written}`");
  match meta.input.cursor().group(Delimiter::Parenthesis) {
    Some((inside, ..)) if !inside.eof() => {
      meta.parse_nested_meta(|entry| {
        take(&entry)?;
        ended(entry.input, &told)
      })?;
      ended(meta.input, &told)
    }
    _ => Err(Error::new_spanned(&meta.path, told)),
  }
}

/// A name, `name = "todo"`.
pub(crate) fn text(meta: &ParseNestedMeta<'_>, written: &str) -> Result<LitStr> {
  let lit: LitStr = value(meta, written)?;
  if !lit.suffix().is_empty() {
    return Err(Error::new(
      lit.span(),
      format!("this is written `{written}`"),
    ));
  }
  Ok(lit)
}

/// One word of a few, `store = name`.
pub(crate) fn one_of<T: Copy>(
  meta: &ParseNestedMeta<'_>,
  written: &str,
  known: &[(&str, T)],
) -> Result<T> {
  let word = Ident::parse_any;
  let told = format!("this is written {written}");
  let value = meta
    .value()
    .map_err(|_| Error::new_spanned(&meta.path, &told))?;
  let word = value.call(word).map_err(|e| Error::new(e.span(), &told))?;
  let known = known.iter().find(|k| word == k.0);
  let (_, of) = known.ok_or_else(|| Error::new(word.span(), &told))?;
  ended(value, &told).map(|()| *of)
}

/// A whole number, `number = 3`.
pub(crate) fn number<N>(literal: &LitInt, told: &str) -> Result<N>
where
  N: core::str::FromStr<Err: core::fmt::Display>,
{
  if !literal.suffix().is_empty() {
    return Err(Error::new(literal.span(), told));
  }
  literal
    .base10_parse()
    .map_err(|_| Error::new(literal.span(), told))
}

/// What to do about an earlier name that stands twice.
pub(crate) const EARLIER: &str = "an earlier name stands once, and is nobody's name now";

/// Which earlier name gives a name the second time, if it is an earlier one. `now` many have the
/// name, `inside` are the earlier ones of the same members or values, and `own` those of the type,
/// which stand apart from them.
pub(crate) fn earlier<'a>(
  name: &str,
  now: usize,
  inside: impl Iterator<Item = &'a LitStr>,
  own: &'a [LitStr],
) -> Option<Span> {
  let same = |of: &&LitStr| of.value() == name;
  let inside: Vec<&LitStr> = inside.filter(same).collect();
  let of = match now + inside.len() {
    _ if now > 1 => None,
    0 | 1 => own.iter().rfind(same),
    _ => inside.last().copied(),
  };
  of.map(LitStr::span)
}

/// Several errors of one item, told together.
#[derive(Default)]
pub(crate) struct Errors(Option<Error>);

impl Errors {
  /// Adds one.
  pub(crate) fn add(&mut self, why: Error) {
    match &mut self.0 {
      Some(all) => all.combine(why),
      None => self.0 = Some(why),
    }
  }

  /// Keeps an error, and gives what was right.
  pub(crate) fn keep<T>(&mut self, of: Result<T>) -> Option<T> {
    of.map_err(|why| self.add(why)).ok()
  }

  /// Whether there is none so far.
  pub(crate) fn is_empty(&self) -> bool {
    self.0.is_none()
  }

  /// All of them, if there is one.
  pub(crate) fn tell(self) -> Result<()> {
    self.0.map_or(Ok(()), Err)
  }
}
