use vitrina::View;

#[cfg(test)]
mod tests;

/// A PostgreSQL type whose binary representation this module encodes and decodes.
///
/// Each variant carries PostgreSQL's built-in OID, its one-dimensional array OID, and both SQL
/// type names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, View)]
#[view(view = copy)]
#[non_exhaustive]
pub enum Type {
  /// `bool` (OID 16, array OID 1000).
  Bool,
  /// `bytea` (OID 17, array OID 1001).
  Bytea,
  /// `int8` (OID 20, array OID 1016).
  Int8,
  /// `text` (OID 25, array OID 1009).
  Text,
  /// `float8` (OID 701, array OID 1022).
  Float8,
  /// `timestamptz` (OID 1184, array OID 1185).
  Timestamptz,
  /// `numeric` (OID 1700, array OID 1231).
  Numeric,
  /// `uuid` (OID 2950, array OID 2951).
  Uuid,
}

impl Type {
  /// The PostgreSQL OID of this element type.
  pub const fn oid(self) -> u32 {
    match self {
      Self::Bool => 16,
      Self::Bytea => 17,
      Self::Int8 => 20,
      Self::Text => 25,
      Self::Float8 => 701,
      Self::Timestamptz => 1184,
      Self::Numeric => 1700,
      Self::Uuid => 2950,
    }
  }

  /// The PostgreSQL OID of a one-dimensional array of this element type.
  pub const fn array_oid(self) -> u32 {
    match self {
      Self::Bool => 1000,
      Self::Bytea => 1001,
      Self::Int8 => 1016,
      Self::Text => 1009,
      Self::Float8 => 1022,
      Self::Timestamptz => 1185,
      Self::Numeric => 1231,
      Self::Uuid => 2951,
    }
  }

  /// The SQL name of this element type, such as `"int8"`.
  pub const fn name(self) -> &'static str {
    match self {
      Self::Bool => "bool",
      Self::Bytea => "bytea",
      Self::Int8 => "int8",
      Self::Text => "text",
      Self::Float8 => "float8",
      Self::Timestamptz => "timestamptz",
      Self::Numeric => "numeric",
      Self::Uuid => "uuid",
    }
  }

  /// The SQL name of a one-dimensional array of this element type, such as `"int8[]"`.
  pub const fn array_name(self) -> &'static str {
    match self {
      Self::Bool => "bool[]",
      Self::Bytea => "bytea[]",
      Self::Int8 => "int8[]",
      Self::Text => "text[]",
      Self::Float8 => "float8[]",
      Self::Timestamptz => "timestamptz[]",
      Self::Numeric => "numeric[]",
      Self::Uuid => "uuid[]",
    }
  }

  /// Looks up the element type for a PostgreSQL OID, if this module supports it.
  pub const fn from_oid(oid: u32) -> Option<Self> {
    match oid {
      16 => Some(Self::Bool),
      17 => Some(Self::Bytea),
      20 => Some(Self::Int8),
      25 => Some(Self::Text),
      701 => Some(Self::Float8),
      1184 => Some(Self::Timestamptz),
      1700 => Some(Self::Numeric),
      2950 => Some(Self::Uuid),
      _ => None,
    }
  }
}
