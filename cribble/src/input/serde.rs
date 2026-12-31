//! `serde_core` for the shipped inputs, `Direction`, `Nulls` and `Paging`.
//!
//! Absent fields are left out when serialized. Nulls are read as `Presence::Null` so that the gate
//! refuses them by member and operator. Unknown and duplicate fields are errors that name the
//! field. A leaf value that cannot be read fails by naming its field without printing what the
//! client sent.
use super::{Direction, Nulls};
use crate::Paging;
use core::{fmt, marker::PhantomData, str};
use serde_1::{
  Deserialize, Deserializer, Serialize, Serializer,
  de::{self, DeserializeSeed, MapAccess, Visitor},
  ser::SerializeStruct,
};

#[cfg(test)]
mod tests;

/// Overrides the value-carrying visitor methods on a visitor so that unexpected client values are
/// reported by kind alone.
macro_rules! redact_type_errors {
  ($($method:ident ($ty:ty) => $kind:literal;)*) => { $(
    fn $method<E: de::Error>(self, _: $ty) -> Result<Self::Value, E> {
      Err(de::Error::invalid_type(de::Unexpected::Other($kind), &self))
    }
  )* };
}

macro_rules! redact_scalar_visitors {
  () => {
    redact_type_errors! {
      visit_bool(bool) => "boolean";
      visit_i8(i8) => "integer";
      visit_i16(i16) => "integer";
      visit_i32(i32) => "integer";
      visit_i64(i64) => "integer";
      visit_i128(i128) => "integer";
      visit_u8(u8) => "integer";
      visit_u16(u16) => "integer";
      visit_u32(u32) => "integer";
      visit_u64(u64) => "integer";
      visit_u128(u128) => "integer";
      visit_f32(f32) => "floating point";
      visit_f64(f64) => "floating point";
      visit_char(char) => "character";
    }
  };
}

/// Identifies a field by its position in `FIELDS`, failing with `unknown_field` for unknown names.
pub(super) struct FieldKey(pub(super) usize);

pub(super) struct FieldKeySeed(pub(super) &'static [&'static str]);

impl<'de> DeserializeSeed<'de> for FieldKeySeed {
  type Value = FieldKey;

  fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
    deserializer.deserialize_any(self)
  }
}

impl Visitor<'_> for FieldKeySeed {
  type Value = FieldKey;

  fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str("field identifier")
  }

  redact_scalar_visitors!();

  fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
    self
      .0
      .iter()
      .position(|&name| name == v)
      .map(FieldKey)
      .ok_or_else(|| de::Error::unknown_field(v, self.0))
  }

  fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
    match str::from_utf8(v) {
      Ok(s) => self.visit_str(s),
      Err(_) => Err(de::Error::invalid_value(
        de::Unexpected::Other("byte array"),
        &self,
      )),
    }
  }
}

/// Reads one field value from a `MapAccess`: a leaf field that cannot be read becomes an error
/// naming that field, while a nested input keeps its own error.
macro_rules! read_field {
  (value, $map:ident, $wire:literal) => {
    $map
      .next_value()
      .map_err(|_| de::Error::custom(concat!("the value of `", $wire, "` cannot be read")))?
  };
  (nested, $map:ident, $wire:literal) => {
    $map.next_value()?
  };
}

/// Implements `Serialize` and `Deserialize` for one shipped input struct (default allocator alone).
macro_rules! input_serde {
  ($n:ident [$($p:ident),+] { $($f:ident $wire:literal $kind:ident,)+ }) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "serde_1")))]
    impl<$($p: serde_1::Serialize),+> serde_1::Serialize for $n<$($p),+> {
      fn serialize<S: serde_1::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde_1::ser::SerializeStruct;
        let mut len = 0usize;
        $(len += usize::from(!self.$f.is_absent());)+
        let mut state = serializer.serialize_struct(stringify!($n), len)?;
        $(
          if !self.$f.is_absent() {
            state.serialize_field($wire, &self.$f)?;
          }
        )+
        state.end()
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "serde_1")))]
    impl<'de, $($p: serde_1::Deserialize<'de>),+> serde_1::Deserialize<'de> for $n<$($p),+> {
      fn deserialize<D: serde_1::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use core::{fmt, marker::PhantomData};
        use serde_1::de;

        const FIELDS: &[&str] = &[$($wire),+];

        struct InputVisitor<$($p),+>(PhantomData<fn() -> ($($p,)+)>);

        impl<'de, $($p: serde_1::Deserialize<'de>),+> de::Visitor<'de> for InputVisitor<$($p),+> {
          type Value = $n<$($p),+>;

          fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(concat!("struct ", stringify!($n)))
          }

          $crate::input::serde::redact_struct_visitors!();

          fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = $n::<$($p),+>::default();
            while let Some($crate::input::serde::FieldKey(idx)) =
              map.next_key_seed($crate::input::serde::FieldKeySeed(FIELDS))?
            {
              match FIELDS[idx] {
                $(
                  $wire => {
                    if !out.$f.is_absent() {
                      return Err(de::Error::duplicate_field($wire));
                    }
                    out.$f = $crate::input::serde::read_field!($kind, map, $wire);
                  }
                )+
                _ => unreachable!(),
              }
            }
            Ok(out)
          }
        }

        deserializer.deserialize_any(InputVisitor(PhantomData))
      }
    }
  };
}

macro_rules! redact_struct_visitors {
  () => {
    $crate::input::serde::redact_type_errors! {
      visit_bool(bool) => "boolean";
      visit_i8(i8) => "integer";
      visit_i16(i16) => "integer";
      visit_i32(i32) => "integer";
      visit_i64(i64) => "integer";
      visit_i128(i128) => "integer";
      visit_u8(u8) => "integer";
      visit_u16(u16) => "integer";
      visit_u32(u32) => "integer";
      visit_u64(u64) => "integer";
      visit_u128(u128) => "integer";
      visit_f32(f32) => "floating point";
      visit_f64(f64) => "floating point";
      visit_char(char) => "character";
      visit_str(&str) => "string";
      visit_bytes(&[u8]) => "byte array";
    }
  };
}

pub(super) use {input_serde, read_field, redact_struct_visitors, redact_type_errors};

/// Implements `Serialize` and `Deserialize` for a two-word wire enum.
macro_rules! word_serde {
  ($ty:ident, $expecting:literal, $($variant:ident => $wire:literal),+ $(,)?) => {
    #[cfg_attr(docsrs, doc(cfg(feature = "serde_1")))]
    impl Serialize for $ty {
      fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(match self {
          $(Self::$variant => $wire,)+
        })
      }
    }

    #[cfg_attr(docsrs, doc(cfg(feature = "serde_1")))]
    impl<'de> Deserialize<'de> for $ty {
      fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct WordVisitor;

        impl Visitor<'_> for WordVisitor {
          type Value = $ty;

          fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str($expecting)
          }

          redact_scalar_visitors!();

          fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            match v {
              $($wire => Ok($ty::$variant),)+
              _ => Err(de::Error::invalid_value(
                de::Unexpected::Other("string"),
                &self,
              )),
            }
          }

          fn visit_bytes<E: de::Error>(self, v: &[u8]) -> Result<Self::Value, E> {
            match str::from_utf8(v) {
              Ok(s) => self.visit_str(s),
              Err(_) => Err(de::Error::invalid_value(
                de::Unexpected::Other("byte array"),
                &self,
              )),
            }
          }
        }

        deserializer.deserialize_any(WordVisitor)
      }
    }
  };
}

word_serde!(Direction, "`ASC` or `DESC`", Asc => "ASC", Desc => "DESC");

word_serde!(Nulls, "`FIRST` or `LAST`", First => "FIRST", Last => "LAST");

#[cfg_attr(docsrs, doc(cfg(feature = "serde_1")))]
impl<T: Serialize> Serialize for Paging<T> {
  fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    let len = usize::from(self.first().is_some())
      + usize::from(self.after().is_some())
      + usize::from(self.last().is_some())
      + usize::from(self.before().is_some());
    let mut state = serializer.serialize_struct("Paging", len)?;
    if self.first().is_some() {
      state.serialize_field("first", &self.first())?;
    }
    if self.after().is_some() {
      state.serialize_field("after", &self.after())?;
    }
    if self.last().is_some() {
      state.serialize_field("last", &self.last())?;
    }
    if self.before().is_some() {
      state.serialize_field("before", &self.before())?;
    }
    state.end()
  }
}

#[cfg_attr(docsrs, doc(cfg(feature = "serde_1")))]
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Paging<T> {
  fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
    const FIELDS: &[&str] = &["first", "after", "last", "before"];

    struct PagingVisitor<T>(PhantomData<fn() -> T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for PagingVisitor<T> {
      type Value = Paging<T>;

      fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("struct Paging")
      }

      redact_struct_visitors!();

      fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut out = Paging::new();
        let mut seen = [false; 4];
        while let Some(FieldKey(idx)) = map.next_key_seed(FieldKeySeed(FIELDS))? {
          if seen[idx] {
            return Err(de::Error::duplicate_field(FIELDS[idx]));
          }
          seen[idx] = true;
          match idx {
            0 => {
              out.set_first(
                map
                  .next_value()
                  .map_err(|_| de::Error::custom("the value of `first` cannot be read"))?,
              );
            }
            1 => {
              out.set_after(
                map
                  .next_value()
                  .map_err(|_| de::Error::custom("the value of `after` cannot be read"))?,
              );
            }
            2 => {
              out.set_last(
                map
                  .next_value()
                  .map_err(|_| de::Error::custom("the value of `last` cannot be read"))?,
              );
            }
            3 => {
              out.set_before(
                map
                  .next_value()
                  .map_err(|_| de::Error::custom("the value of `before` cannot be read"))?,
              );
            }
            _ => unreachable!(),
          }
        }
        Ok(out)
      }
    }

    deserializer.deserialize_any(PagingVisitor(PhantomData))
  }
}
