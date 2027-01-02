//! Which field of a derived filter is about which member.
use crate::{
  AllocatorParam, Model, ModelError, Options, Pick, Place, Role, SharedPick, Skip, Sort,
  error::SameFieldError, model::path, names, pick, pick_relation, snake,
};
use std::{
  borrow::ToOwned, boxed::Box, collections::BTreeMap, format, string::String, vec, vec::Vec,
};
use vitrina::View;

#[cfg(test)]
mod tests;

/// What a field of a derived filter asks about.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(unwrap, try_unwrap)]
#[non_exhaustive]
pub enum FilterFieldKind {
  /// One of `and`, `or` and `not`.
  Group,
  /// An operator on a composite as a whole: `is_null`, `differs_from`, `eq`, `ne`, `is_in`,
  /// `not_in`, `overlaps`, `encloses` or `enclosed_by`.
  Operator,
  /// A member of the entity or composite, by the path of its constant.
  Member(String),
  /// A relation, by the path of its constant.
  Relation(String),
}

/// A field of a derived filter, in the order of the struct.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(new(vis = pub(crate)))]
pub struct FilterField {
  /// Its name in Rust, in snake case.
  #[view(new(into))]
  rust: String,
  /// Its name on the wire.
  #[view(new(into))]
  wire: String,
  /// What it asks about.
  kind: FilterFieldKind,
  /// The input that it takes.
  input: Pick,
}

impl FilterField {
  /// The path of the constant, for a member or a relation: `Issue::TITLE` or `IssueFields::TITLE`.
  pub fn constant(&self) -> Option<&str> {
    match &self.kind {
      FilterFieldKind::Member(path) | FilterFieldKind::Relation(path) => Some(path),
      _ => None,
    }
  }
}

/// A member that gets no field in a derived filter, and why.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(new(vis = pub(crate)))]
pub struct SkippedMember {
  /// The member's neutral name.
  #[view(new(into))]
  member: String,
  /// Why it gets no field.
  why: Skip,
}

/// Every field of a derived filter, in its order, so a generator prints the struct and its reader
/// from this alone.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(
  new(vis = pub(crate)),
  skip(push, extend, insert, remove, pop, retain, truncate, take)
)]
pub struct FilterModel {
  /// The filter's name: `IssueFilter`, or what the options gave it.
  #[view(new(into))]
  name: String,
  /// The module that holds the filter's Rust struct. Empty: the `impl` stands beside it.
  #[view(new(into), with(into))]
  module: String,
  /// The path of the entity or composite that it asks about.
  #[view(new(into))]
  of: String,
  /// The parameter that names the memory of the filter's own values, if it has one.
  #[view(default, option, with, skip(ref, ref_mut))]
  allocator: Option<AllocatorParam>,
  /// Every field of the filter, in order: `and`, `or`, `not`; a composite's own operators; then
  /// each member and each relation.
  fields: Vec<FilterField>,
  /// Every member that gets no field, with the reason why.
  skipped: Vec<SkippedMember>,
}

impl FilterModel {
  /// The path of the filter's Rust struct.
  pub fn path(&self) -> String {
    path(&self.module, &self.name)
  }
}

/// Step two for a filter as a whole: every field of `entity`'s filter, in order, and every member
/// that gets no field.
///
/// Under [`Place::Beside`], each member and relation names its holder by its bare type name (such
/// as `IssueFields::ID`), assuming the generated items of all definitions stand in one module or
/// are brought into scope there.
///
/// Returns `Ok(None)` where the options leave filters out. Returns an error where the model is
/// wrong, where a relation leads to a target without a filter, or where two fields would share a
/// name in Rust or on the wire.
pub fn filter_model(entity: &Model, options: &Options) -> Result<Option<FilterModel>, ModelError> {
  entity.check()?;
  let definition = entity.definition();
  let named = names(definition, options);
  let Some(filter_name) = named.filter() else {
    return Ok(None);
  };
  let filter_name = filter_name.to_owned();
  let of = entity.path();
  let holder = match options.constants() {
    Place::Beside => named.get(Role::Fields).map(ToOwned::to_owned),
    _ => None,
  }
  .unwrap_or_else(|| of.clone());

  let own_filter = || Pick::Own(filter_name.clone());
  let mut fields = Vec::new();
  let mut by_rust: BTreeMap<String, usize> = BTreeMap::new();
  let mut by_wire: BTreeMap<String, usize> = BTreeMap::new();
  let mut push = |field: FilterField| -> Result<(), ModelError> {
    if let Some(&earlier) = by_rust.get(field.rust()) {
      return Err(clash(
        definition.name(),
        &filter_name,
        field.rust(),
        &fields[earlier],
        &field,
      ));
    }
    if let Some(&earlier) = by_wire.get(field.wire()) {
      return Err(clash(
        definition.name(),
        &filter_name,
        field.wire(),
        &fields[earlier],
        &field,
      ));
    }
    let idx = fields.len();
    by_rust.insert(field.rust().to_owned(), idx);
    by_wire.insert(field.wire().to_owned(), idx);
    fields.push(field);
    Ok(())
  };

  push(FilterField::new(
    "and",
    "and",
    FilterFieldKind::Group,
    Pick::List(Box::new(own_filter())),
  ))?;
  push(FilterField::new(
    "or",
    "or",
    FilterFieldKind::Group,
    Pick::List(Box::new(own_filter())),
  ))?;
  push(FilterField::new(
    "not",
    "not",
    FilterFieldKind::Group,
    own_filter(),
  ))?;

  if let Sort::Composite(comp) = definition.sort() {
    push(FilterField::new(
      "is_null",
      "isNull",
      FilterFieldKind::Operator,
      Pick::Flag,
    ))?;
    if comp.operand() {
      let operand = named
        .get(Role::Operand)
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| definition.name().to_owned());
      let one = || Pick::Own(operand.clone());
      let many = || Pick::List(Box::new(one()));
      for field in [
        FilterField::new(
          "differs_from",
          "differsFrom",
          FilterFieldKind::Operator,
          one(),
        ),
        FilterField::new("eq", "eq", FilterFieldKind::Operator, one()),
        FilterField::new("ne", "ne", FilterFieldKind::Operator, one()),
        FilterField::new("is_in", "in", FilterFieldKind::Operator, many()),
        FilterField::new("not_in", "notIn", FilterFieldKind::Operator, many()),
      ] {
        push(field)?;
      }
    }
    if let Some((start_name, _)) = entity.range() {
      let start = entity
        .members()
        .iter()
        .find(|m| m.name() == start_name)
        .map(|m| m.asked().map_or_else(|| m.rust(), |a| a.said()))
        .unwrap_or_default();
      let span = || {
        Pick::Shared(SharedPick::new(
          "Span",
          vec![Pick::Scalar(start.to_owned())],
        ))
      };
      for field in [
        FilterField::new("overlaps", "overlaps", FilterFieldKind::Operator, span()),
        FilterField::new("encloses", "encloses", FilterFieldKind::Operator, span()),
        FilterField::new(
          "enclosed_by",
          "enclosedBy",
          FilterFieldKind::Operator,
          span(),
        ),
      ] {
        push(field)?;
      }
    }
  }

  let mut skipped = Vec::new();
  for member in entity.members() {
    match pick(member, options) {
      Pick::Skipped(why) => skipped.push(SkippedMember::new(member.name(), why)),
      input => {
        let constant = format!("{holder}::{}", member.constant());
        push(FilterField::new(
          snake(member.name()),
          member.name(),
          FilterFieldKind::Member(constant),
          input,
        ))?;
      }
    }
  }

  for relation in entity.relations() {
    let input = pick_relation(definition, relation, options)?;
    let constant = format!("{holder}::{}", relation.constant());
    push(FilterField::new(
      snake(relation.name()),
      relation.name(),
      FilterFieldKind::Relation(constant),
      input,
    ))?;
  }

  Ok(Some(FilterModel::new(
    filter_name,
    entity.module(),
    of,
    fields,
    skipped,
  )))
}

fn clash(
  definition: &str,
  input: &str,
  name: &str,
  first: &FilterField,
  second: &FilterField,
) -> ModelError {
  let mend = match (&first.kind, &second.kind) {
    (FilterFieldKind::Member(_), FilterFieldKind::Member(_)) => {
      "write `name = \"..\"` on one of the members"
    }
    (_, FilterFieldKind::Member(_)) => "write `name = \"..\"` on the member",
    _ => "give the relation another name",
  };
  ModelError::SameField(SameFieldError::new(
    definition,
    input,
    name,
    describe(first),
    describe(second),
    mend,
  ))
}

fn describe(field: &FilterField) -> String {
  match &field.kind {
    FilterFieldKind::Group => format!("group `{}`", field.rust()),
    FilterFieldKind::Operator if field.rust() == field.wire() => {
      format!("operator `{}`", field.rust())
    }
    FilterFieldKind::Operator => format!("operator `{}` (wire `{}`)", field.rust(), field.wire()),
    FilterFieldKind::Member(_) => format!("member `{}`", field.wire()),
    FilterFieldKind::Relation(_) => format!("relation `{}`", field.wire()),
  }
}
