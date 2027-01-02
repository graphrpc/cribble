//! Which variants and fields belong to a derived order.
use crate::{
  MAX_STEPS, Model, ModelError, NullPlace, Ops, Options, Pick, Place, Role, Shape, Sort, SortBy,
  error::{SameFieldError, SortPathError},
  model::path,
  names, snake,
};
use std::{borrow::ToOwned, collections::BTreeMap, format, string::String, vec, vec::Vec};
use vitrina::View;

#[cfg(test)]
mod tests;

/// One step of a variant's path: the type that holds the constant, and the constant's name.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(new(vis = pub(crate)))]
pub struct OrderStep {
  /// The Rust path of the type holding the constant: `Issue`, `IssueFields`, `Project`, ...
  #[view(new(into))]
  on: String,
  /// The constant's name: `PROJECT`, `NAME`, `TITLE`, ...
  #[view(new(into))]
  constant: String,
}

impl OrderStep {
  /// The constant as a Rust path: `Issue::TITLE` or `IssueFields::PROJECT`.
  pub fn path(&self) -> String {
    format!("{}::{}", self.on, self.constant)
  }
}

/// One variant of the order's enum: what a client may sort by.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(
  new(vis = pub(crate)),
  skip(push, extend, insert, remove, pop, retain, truncate, take)
)]
pub struct OrderVariant {
  /// Its neutral name: the member's, the path's own, or its steps joined by `_`.
  #[view(new(into))]
  name: String,
  /// Its name in Rust, in upper camel case: `ProjectName`, `Title`.
  #[view(new(into))]
  rust: String,
  /// Its name on the wire, in screaming snake case: `PROJECT_NAME`, `TITLE`.
  #[view(new(into))]
  wire: String,
  /// The steps of the path, from the entity to the member sorted by.
  steps: Vec<OrderStep>,
  /// Whether the largest value comes first when the client is silent.
  #[view(get(rename = is_descending))]
  desc: bool,
  /// Where nulls sort when the client is silent, if the variant says so.
  #[view(option, skip(ref, ref_mut))]
  nulls: Option<NullPlace>,
}

impl OrderVariant {
  /// The Rust expression of the path: `Issue::TITLE`, or
  /// `Issue::PROJECT.then(Project::OWNER.then(User::NAME))`.
  pub fn expression(&self) -> String {
    let mut parts = self.steps.iter().rev();
    let Some(last) = parts.next() else {
      return String::new();
    };
    let mut out = last.path();
    for step in parts {
      out = format!("{}.then({out})", step.path());
    }
    out
  }
}

/// One field of the order's struct: `field`, `direction` or `nulls`.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(new(vis = pub(crate)))]
pub struct OrderField {
  /// Its name in Rust, in snake case.
  #[view(new(into))]
  rust: String,
  /// Its name on the wire.
  #[view(new(into))]
  wire: String,
  /// The type that it takes.
  input: Pick,
}

/// Every variant and field of a derived order, so a generator prints the enum, the struct, and
/// both `From` implementations from this alone.
#[derive(Clone, Debug, PartialEq, Eq, View)]
#[view(
  new(vis = pub(crate)),
  skip(push, extend, insert, remove, pop, retain, truncate, take)
)]
pub struct OrderModel {
  /// The order struct's name: `IssueOrder`, or what the options gave it.
  #[view(new(into))]
  name: String,
  /// The order field enum's name: `IssueOrderField`, or what the options gave it.
  #[view(new(into))]
  field_enum: String,
  /// The module that holds both Rust types. Empty: the `impl`s stand beside them.
  #[view(new(into), with(into))]
  module: String,
  /// The path of the entity that it sorts.
  #[view(new(into))]
  of: String,
  /// Every variant of the enum, in order: the entity's own ordered members, then each `sort_by`
  /// path.
  variants: Vec<OrderVariant>,
  /// The three fields of the order's struct: `field`, `direction`, `nulls`.
  fields: Vec<OrderField>,
}

impl OrderModel {
  /// The path of the order struct in Rust.
  pub fn path(&self) -> String {
    path(&self.module, &self.name)
  }

  /// The path of the order field enum in Rust.
  pub fn field_enum_path(&self) -> String {
    path(&self.module, &self.field_enum)
  }

  /// Drops at most one variant matching `name`, looking in order for its Rust name, then its wire
  /// name, then its neutral name (for instance `"Title"`, `"TITLE"`, or `"title"`), and stopping at
  /// the first match.
  #[must_use]
  pub fn without(mut self, name: &str) -> Self {
    let found = self
      .variants
      .iter()
      .position(|v| v.rust == name)
      .or_else(|| self.variants.iter().position(|v| v.wire == name))
      .or_else(|| self.variants.iter().position(|v| v.name() == name));
    if let Some(idx) = found {
      self.variants.remove(idx);
    }
    self
  }
}

/// Step two for an order as a whole: every variant of `entity`'s order enum, in order, and the
/// three fields of its order struct (`field`, `direction`, `nulls`).
///
/// `others` holds every other entity or composite that a `sort_by` path may pass through (for
/// example the targets of references and the composites of nested members). The neutral name is a
/// definition's identity in a model.
///
/// Under [`Place::Beside`], each step names its holder by its bare type name (such as
/// `IssueFields::ID`), assuming the generated items of all definitions stand in one module or are
/// brought into scope there.
///
/// Returns `Ok(None)` for a composite, or where the options leave either `Role::Order` or
/// `Role::OrderField` out. Returns an error where the model is wrong, where a `sort_by` path names
/// nothing, goes over many, or ends at something without an order, or where two variants would
/// share a name in Rust or on the wire.
pub fn order_model<'a>(
  entity: &'a Model,
  options: &Options,
  others: impl IntoIterator<Item = &'a Model>,
) -> Result<Option<OrderModel>, ModelError> {
  let definition = entity.definition();
  if !matches!(definition.sort(), Sort::Entity(_)) {
    entity.check()?;
    return Ok(None);
  }
  let named = names(definition, options);
  let (Some(order_name), Some(enum_name)) = (named.get(Role::Order), named.get(Role::OrderField))
  else {
    entity.check()?;
    return Ok(None);
  };
  entity.check_parts(false)?;
  let order_name = order_name.to_owned();
  let enum_name = enum_name.to_owned();
  let of = entity.path();

  let mut by_def: BTreeMap<&str, &Model> = BTreeMap::new();
  by_def.insert(definition.name(), entity);
  for other in others {
    by_def.insert(other.definition().name(), other);
  }

  let own_holder = holder_of(entity, options);
  let mut variants: Vec<(OrderVariant, Origin)> = Vec::new();
  let mut by_rust: BTreeMap<String, usize> = BTreeMap::new();
  let mut by_wire: BTreeMap<String, usize> = BTreeMap::new();

  let mut push = |variant: OrderVariant, origin: Origin| -> Result<(), ModelError> {
    if let Some(&earlier) = by_rust.get(variant.rust()) {
      return Err(clash(
        definition.name(),
        &enum_name,
        variant.rust(),
        &variants[earlier].1,
        &origin,
      ));
    }
    if let Some(&earlier) = by_wire.get(variant.wire()) {
      return Err(clash(
        definition.name(),
        &enum_name,
        variant.wire(),
        &variants[earlier].1,
        &origin,
      ));
    }
    let idx = variants.len();
    by_rust.insert(variant.rust().to_owned(), idx);
    by_wire.insert(variant.wire().to_owned(), idx);
    variants.push((variant, origin));
    Ok(())
  };

  for member in entity.members() {
    if member
      .asked()
      .is_some_and(|a| matches!(a.shape(), Shape::One(Ops::Ordered | Ops::Textual)))
    {
      let variant = OrderVariant::new(
        member.name(),
        pascal(member.name()),
        wire_variant(member.name()),
        vec![OrderStep::new(own_holder.clone(), member.constant())],
        false,
        None,
      );
      push(variant, Origin::Member(member.name().to_owned()))?;
    }
  }

  for sort_by in entity.sort_by() {
    let variant = resolve_sort_by(entity, sort_by, options, &by_def)?;
    push(
      variant,
      Origin::Path(
        sort_by.steps().join("."),
        sort_by.name().map(ToOwned::to_owned),
      ),
    )?;
  }

  let fields = vec![
    OrderField::new("field", "field", Pick::Own(enum_name.clone())),
    OrderField::new("direction", "direction", Pick::Scalar("Direction".into())),
    OrderField::new("nulls", "nulls", Pick::Scalar("Nulls".into())),
  ];

  Ok(Some(OrderModel::new(
    order_name,
    enum_name,
    entity.module(),
    of,
    variants.into_iter().map(|(v, _)| v).collect(),
    fields,
  )))
}

enum Origin {
  Member(String),
  Path(String, Option<String>),
}

fn holder_of(model: &Model, options: &Options) -> String {
  match options.constants() {
    Place::Beside => names(model.definition(), options)
      .get(Role::Fields)
      .map(ToOwned::to_owned)
      .unwrap_or_else(|| model.path()),
    _ => model.path(),
  }
}

fn resolve_sort_by(
  entity: &Model,
  sort_by: &SortBy,
  options: &Options,
  models: &BTreeMap<&str, &Model>,
) -> Result<OrderVariant, ModelError> {
  let def = entity.definition().name();
  let steps = sort_by.steps();
  let joined = steps.join(".");
  let fail = |step: Option<&str>, why: &'static str| {
    ModelError::SortPath(SortPathError::new(
      def.to_owned(),
      joined.clone(),
      step.map(ToOwned::to_owned),
      why,
    ))
  };

  if !(2..=MAX_STEPS).contains(&steps.len()) {
    return Err(fail(
      None,
      "such a path has 2 to 8 steps, and starts at a composite or at a relation to one",
    ));
  }

  let mut cur: &Model = entity;
  let mut out_steps = Vec::with_capacity(steps.len());

  for (idx, step) in steps.iter().enumerate() {
    let is_last = idx + 1 == steps.len();
    let cur_holder = holder_of(cur, options);
    if let Some(member) = cur.members().iter().find(|m| m.name() == step) {
      out_steps.push(OrderStep::new(cur_holder, member.constant()));
      let Some(asked) = member.asked() else {
        return Err(fail(
          Some(step),
          if is_last {
            "it has no order"
          } else {
            "it is neither a composite nor a relation to one"
          },
        ));
      };
      match asked.shape() {
        Shape::Many(_) => {
          return Err(fail(Some(step), "it goes over many"));
        }
        Shape::Composite(comp) => {
          if is_last {
            return Err(fail(Some(step), "a composite has no order"));
          }
          let Some(&next) = models.get(comp.name()) else {
            return Err(fail(Some(step), "its target definition is not known"));
          };
          if !matches!(next.definition().sort(), Sort::Composite(_)) {
            return Err(fail(Some(step), "its target is no composite"));
          }
          cur = next;
        }
        Shape::One(ops) => {
          if !is_last {
            return Err(fail(
              Some(step),
              "it is neither a composite nor a relation to one",
            ));
          }
          if !matches!(ops, Ops::Ordered | Ops::Textual) {
            return Err(fail(Some(step), "it has no order"));
          }
        }
        Shape::Map => {
          return Err(fail(Some(step), "it has no order"));
        }
      }
    } else if let Some(rel) = cur.relations().iter().find(|r| r.name() == step) {
      if rel.many() {
        return Err(fail(Some(step), "it goes over many"));
      }
      out_steps.push(OrderStep::new(cur_holder, rel.constant()));
      if is_last {
        return Err(fail(Some(step), "a relation has no order"));
      }
      let Some(&next) = models.get(rel.to()) else {
        return Err(fail(Some(step), "its target definition is not known"));
      };
      if !matches!(next.definition().sort(), Sort::Entity(_)) {
        return Err(fail(Some(step), "its target is no entity"));
      }
      cur = next;
    } else {
      return Err(fail(Some(step), "there is no such member or relation"));
    }
  }

  let base = sort_by
    .name()
    .map(ToOwned::to_owned)
    .unwrap_or_else(|| steps.join("_"));
  let rust = pascal(&base);
  let wire = wire_variant(&base);
  Ok(OrderVariant::new(
    base,
    rust,
    wire,
    out_steps,
    sort_by.is_descending(),
    sort_by.nulls(),
  ))
}

fn clash(definition: &str, input: &str, name: &str, first: &Origin, second: &Origin) -> ModelError {
  let mend = match (first, second) {
    (Origin::Member(_), Origin::Member(_)) => "write `name = \"..\"` on one of the members",
    (Origin::Member(_), Origin::Path(..)) | (Origin::Path(..), Origin::Member(_)) => {
      "write `name = \"..\"` on the member, or give the path a name of its own"
    }
    (Origin::Path(..), Origin::Path(..)) => "give one of the paths a name of its own",
  };
  let describe = |origin: &Origin| match origin {
    Origin::Member(m) => format!("member `{m}`"),
    Origin::Path(p, Some(named)) => format!("path `{p}`, named `{named}`"),
    Origin::Path(p, None) => format!("path `{p}`"),
  };
  ModelError::SameField(SameFieldError::new(
    definition.to_owned(),
    input.to_owned(),
    name.to_owned(),
    describe(first),
    describe(second),
    mend,
  ))
}

/// `project_name` or `projectName` -> `ProjectName`.
fn pascal(name: &str) -> String {
  let s = snake(name);
  let mut out = String::with_capacity(s.len());
  let mut cap = true;
  for ch in s.chars() {
    if ch == '_' {
      cap = true;
    } else if cap {
      for up in ch.to_uppercase() {
        out.push(up);
      }
      cap = false;
    } else {
      out.push(ch);
    }
  }
  out
}

/// `project_name` or `projectName` -> `PROJECT_NAME`.
fn wire_variant(name: &str) -> String {
  snake(name).to_uppercase()
}
