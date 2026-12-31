#[allow(deprecated)]
const _: () = {
  const __NAMES: &::cribble::EnumMeta = {
    &::cribble::EnumMeta::by_name("state", &[::cribble::enums::EnumValue::new("todo").with_was(&["open"]), ::cribble::enums::EnumValue::new("done")])
  };
  #[automatically_derived]
  impl ::cribble::Scalar for crate::rows::State {
    type Value = Self;
    type Kind = ::cribble::kind::Text;
    type Ops = ::cribble::ops::Equal;
    const LENGTH: ::cribble::Length = __NAMES.length();
    const ENUM: ::core::option::Option<&'static ::cribble::EnumMeta> = ::core::option::Option::Some(__NAMES);
    fn lower(__value: &Self) -> &str {
      match __value {
        Self::Todo => "todo",
        Self::Done => "done",
      }
    }
  }
  fn __made<__A>(__meant: ::cribble::enums::Meant<'_>, __alloc: &__A,) -> ::core::result::Result<crate::rows::State, ::cribble::BadValue> {
    match __meant {
      ::cribble::enums::Meant::Value(0) => ::core::result::Result::Ok(<crate::rows::State>::Todo),
      ::cribble::enums::Meant::Value(1) => ::core::result::Result::Ok(<crate::rows::State>::Done),
      _ => ::core::result::Result::Err(::cribble::BadValue::Unknown(__NAMES)),
    }
  }
  #[automatically_derived]
  impl<__A> ::cribble::LiftIn<__A> for crate::rows::State {
    fn lift_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::State, ::cribble::BadValue> {
      __made(__NAMES.lift(__v)?, __alloc)
    }
    fn read_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::State, ::cribble::BadValue> {
      __made(__NAMES.read(__v)?, __alloc)
    }
  }
  #[automatically_derived]
  #[allow(deprecated)]
  impl ::cribble::Borrows<crate::rows::State> for crate::rows::State {
    fn lower_borrowed(__v: &crate::rows::State) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
      <crate::rows::State as ::cribble::Scalar>::lower(__v)
    }
    fn storable_borrowed(__v: &crate::rows::State) -> ::core::result::Result<(), ::cribble::Unstorable> {
      <crate::rows::State as ::cribble::Scalar>::storable(__v)
    }
  }
};
#[allow(deprecated)]
const _: () = {
  const __NAMES: &::cribble::EnumMeta = {
    &::cribble::EnumMeta::by_number("Level", &[::cribble::enums::EnumValue::new("low").with_number(1u32)]).with_unknown::<u32>()
  };
  #[automatically_derived]
  impl ::cribble::Scalar for crate::rows::Level {
    type Value = Self;
    type Kind = ::cribble::kind::Number;
    type Ops = ::cribble::ops::Ordered;
    const LENGTH: ::cribble::Length = __NAMES.length();
    const HOLDS: ::cribble::Holds = ::cribble::Holds::unsigned(32);
    const ENUM: ::core::option::Option<&'static ::cribble::EnumMeta> = ::core::option::Option::Some(__NAMES);
    fn lower(__value: &Self) -> ::cribble::Number<'_> {
      match __value {
        Self::Low => ::cribble::Number::int(1),
        Self::Other(__held) => {
          let __number = <u32 as ::cribble::enums::UnknownNumber>::number(__held);
          ::cribble::Number::int(__number as i128)
        }
      }
    }
    fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::Unstorable> {
      match __value {
        Self::Other(__held) => {
          let __number = <u32 as ::cribble::enums::UnknownNumber>::number(__held);
          match __NAMES.lift(::cribble::ValueRef::Number(::cribble::Number::int(__number as i128))) {
            ::core::result::Result::Ok(::cribble::enums::Meant::Value(__i)) => {
              ::core::result::Result::Err(::cribble::Unstorable::known("Level", __NAMES.values() [__i].name(),))
            }
            _ => ::core::result::Result::Ok(()),
          }
        }
        _ => ::core::result::Result::Ok(()),
      }
    }
  }
  fn __made<__A>(__meant: ::cribble::enums::Meant<'_>, __alloc: &__A,) -> ::core::result::Result<crate::rows::Level, ::cribble::BadValue> {
    match __meant {
      ::cribble::enums::Meant::Value(0) => ::core::result::Result::Ok(<crate::rows::Level>::Low),
      ::cribble::enums::Meant::Unknown(::cribble::enums::Held::Number(__number)) => {
        let __held = <u32 as ::cribble::enums::UnknownNumber>::from_number(__number);
        ::core::result::Result::Ok(<crate::rows::Level>::Other(__held))
      }
      _ => ::core::result::Result::Err(::cribble::BadValue::Unknown(__NAMES)),
    }
  }
  #[automatically_derived]
  impl<__A> ::cribble::LiftIn<__A> for crate::rows::Level {
    fn lift_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::Level, ::cribble::BadValue> {
      __made(__NAMES.lift(__v)?, __alloc)
    }
    fn read_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::Level, ::cribble::BadValue> {
      __made(__NAMES.read(__v)?, __alloc)
    }
  }
  #[automatically_derived]
  #[allow(deprecated)]
  impl ::cribble::Borrows<crate::rows::Level> for crate::rows::Level {
    fn lower_borrowed(__v: &crate::rows::Level) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
      <crate::rows::Level as ::cribble::Scalar>::lower(__v)
    }
    fn storable_borrowed(__v: &crate::rows::Level) -> ::core::result::Result<(), ::cribble::Unstorable> {
      <crate::rows::Level as ::cribble::Scalar>::storable(__v)
    }
  }
};
#[allow(deprecated)]
const _: () = {
  #[allow(dead_code, deprecated)]
  fn __allocator<A: ::core::alloc::Allocator>() {
    fn __is<__T: ::core::alloc::Allocator +? ::core::marker::Sized>() {}
    __is::<A>();
  }
  const __NAMES: &::cribble::EnumMeta = {
    #[allow(dead_code)]
    type A = ::std::alloc::Global;
    &::cribble::EnumMeta::by_name("Sort", &[::cribble::enums::EnumValue::new("bug")]).with_unknown::<::packvec::Utf8Bytes<A>>()
  };
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::Scalar for crate::rows::Sort<A> {
    type Value = Self;
    type Kind = ::cribble::kind::Text;
    type Ops = ::cribble::ops::Equal;
    const LENGTH: ::cribble::Length = __NAMES.length();
    const ENUM: ::core::option::Option<&'static ::cribble::EnumMeta> = ::core::option::Option::Some(__NAMES);
    fn lower(__value: &Self) -> &str {
      match __value {
        Self::Bug => "bug",
        Self::Other(__held) => match<::packvec::Utf8Bytes<A> as ::cribble::enums::Unknown>::held(__held) {
          ::cribble::enums::Held::Name(__name) => __name,
          ::cribble::enums::Held::Number(_) => ::cribble::enums::NO_NAME,
        },
      }
    }
    fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::Unstorable> {
      match __value {
        Self::Other(__held) => match<::packvec::Utf8Bytes<A> as ::cribble::enums::Unknown>::held(__held) {
          ::cribble::enums::Held::Name(__held) => {
            match __NAMES.read(::cribble::ValueRef::Text(__held)) {
              ::core::result::Result::Ok(::cribble::enums::Meant::Value(__i)) => {
                ::core::result::Result::Err(::cribble::Unstorable::known("Sort", __NAMES.values() [__i].name(),))
              }
              _ => ::core::result::Result::Ok(()),
            }
          }
          ::cribble::enums::Held::Number(__number) => {
            ::core::result::Result::Err(::cribble::Unstorable::no_name("Sort", __number))
          }
        },
        _ => ::core::result::Result::Ok(()),
      }
    }
  }
  fn __made<A: ::core::alloc::Allocator + ::core::clone::Clone>(__meant: ::cribble::enums::Meant<'_>, __alloc: &A,) -> ::core::result::Result<crate::rows::Sort<A>, ::cribble::BadValue> {
    match __meant {
      ::cribble::enums::Meant::Value(0) => ::core::result::Result::Ok(<crate::rows::Sort<A>>::Bug),
      ::cribble::enums::Meant::Unknown(::cribble::enums::Held::Name(__name)) => {
        <::packvec::Utf8Bytes<A> as ::cribble::enums::UnknownIn<A>>::from_name_in(__name, __alloc)?.map(<crate::rows::Sort<A>>::Other).ok_or(::cribble::BadValue::Unknown(__NAMES))
      }
      _ => ::core::result::Result::Err(::cribble::BadValue::Unknown(__NAMES)),
    }
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator + ::core::clone::Clone> ::cribble::LiftIn<A> for crate::rows::Sort<A> {
    fn lift_in(__v: ::cribble::ValueRef<'_>, __alloc: &A) -> ::core::result::Result<crate::rows::Sort<A>, ::cribble::BadValue> {
      __made(__NAMES.lift(__v)?, __alloc)
    }
    fn read_in(__v: ::cribble::ValueRef<'_>, __alloc: &A) -> ::core::result::Result<crate::rows::Sort<A>, ::cribble::BadValue> {
      __made(__NAMES.read(__v)?, __alloc)
    }
  }
  #[automatically_derived]
  #[allow(deprecated)]
  impl<A: ::core::alloc::Allocator, __B> ::cribble::Borrows<crate::rows::Sort<__B>> for crate::rows::Sort<A> where __B: ::core::alloc::Allocator {
    fn lower_borrowed(__v: &crate::rows::Sort<__B>) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
      <crate::rows::Sort<__B> as ::cribble::Scalar>::lower(__v)
    }
    fn storable_borrowed(__v: &crate::rows::Sort<__B>) -> ::core::result::Result<(), ::cribble::Unstorable> {
      <crate::rows::Sort<__B> as ::cribble::Scalar>::storable(__v)
    }
  }
};
#[allow(deprecated)]
const _: () = ::cribble::ops::fewer::<crate::rows::UserId, i64>();
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::Scalar for crate::rows::UserId {
  type Value = Self;
  type Kind = <i64 as ::cribble::Scalar>::Kind;
  type Ops = ::cribble::ops::Equal;
  const HOLDS: ::cribble::Holds = <i64 as ::cribble::Scalar>::HOLDS;
  const LENGTH: ::cribble::Length = <i64 as ::cribble::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::EnumMeta> = <i64 as ::cribble::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <i64 as ::cribble::Scalar>::lower(&__value.0)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <i64 as ::cribble::Scalar>::storable(&__value.0)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<__A> ::cribble::LiftIn<__A> for crate::rows::UserId where i64: ::cribble::LiftIn<__A, Value = i64> {
  fn lift_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    ::core::result::Result::Ok(Self(<i64 as ::cribble::LiftIn<__A>>::lift_in(__v, __alloc)?))
  }
  fn read_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    ::core::result::Result::Ok(Self(<i64 as ::cribble::LiftIn<__A>>::read_in(__v, __alloc)?))
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::Borrows<crate::rows::UserId> for crate::rows::UserId {
  fn lower_borrowed(__v: &crate::rows::UserId) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <crate::rows::UserId as ::cribble::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::UserId) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <crate::rows::UserId as ::cribble::Scalar>::storable(__v)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::Scalar for crate::rows::Digest {
  type Value = Self;
  type Kind = <::cribble::Blob<[u8; 4]> as ::cribble::Scalar>::Kind;
  type Ops = <::cribble::Blob<[u8; 4]> as ::cribble::Scalar>::Ops;
  const HOLDS: ::cribble::Holds = <::cribble::Blob<[u8; 4]> as ::cribble::Scalar>::HOLDS;
  const LENGTH: ::cribble::Length = <::cribble::Blob<[u8; 4]> as ::cribble::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::EnumMeta> = <::cribble::Blob<[u8; 4]> as ::cribble::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <::cribble::Blob<[u8; 4]> as ::cribble::Scalar>::lower(&__value.bytes)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <::cribble::Blob<[u8; 4]> as ::cribble::Scalar>::storable(&__value.bytes)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<__A> ::cribble::LiftIn<__A> for crate::rows::Digest where ::cribble::Blob<[u8; 4]>: ::cribble::LiftIn<__A, Value = [u8; 4]> {
  fn lift_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    ::core::result::Result::Ok(Self { bytes: <::cribble::Blob<[u8; 4]> as ::cribble::LiftIn<__A>>::lift_in(__v, __alloc)?, seen: ::core::default::Default::default(), })
  }
  fn read_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    ::core::result::Result::Ok(Self { bytes: <::cribble::Blob<[u8; 4]> as ::cribble::LiftIn<__A>>::read_in(__v, __alloc)?, seen: ::core::default::Default::default(), })
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::Borrows<crate::rows::Digest> for crate::rows::Digest {
  fn lower_borrowed(__v: &crate::rows::Digest) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <crate::rows::Digest as ::cribble::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::Digest) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <crate::rows::Digest as ::cribble::Scalar>::storable(__v)
  }
}
const _: () = {
  #[allow(dead_code, deprecated)]
  fn __allocator<A: ::core::alloc::Allocator>() {
    fn __is<__T: ::core::alloc::Allocator +? ::core::marker::Sized>() {}
    __is::<A>();
  }
};
#[automatically_derived]
#[allow(deprecated)]
impl<A: ::core::alloc::Allocator> ::cribble::Scalar for crate::rows::Nick<A> {
  type Value = Self;
  type Kind = <::packvec::Utf8Bytes<A> as ::cribble::Scalar>::Kind;
  type Ops = <::packvec::Utf8Bytes<A> as ::cribble::Scalar>::Ops;
  const HOLDS: ::cribble::Holds = <::packvec::Utf8Bytes<A> as ::cribble::Scalar>::HOLDS;
  const LENGTH: ::cribble::Length = <::packvec::Utf8Bytes<A> as ::cribble::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::EnumMeta> = <::packvec::Utf8Bytes<A> as ::cribble::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <::packvec::Utf8Bytes<A> as ::cribble::Scalar>::lower(&__value.0)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <::packvec::Utf8Bytes<A> as ::cribble::Scalar>::storable(&__value.0)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<A: ::core::alloc::Allocator + ::core::clone::Clone> ::cribble::LiftIn<A> for crate::rows::Nick<A> {
  fn lift_in(__v: ::cribble::ValueRef<'_>, __alloc: &A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    ::core::result::Result::Ok(Self(<::packvec::Utf8Bytes<A> as ::cribble::LiftIn<A>>::lift_in(__v, __alloc)?))
  }
  fn read_in(__v: ::cribble::ValueRef<'_>, __alloc: &A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    ::core::result::Result::Ok(Self(<::packvec::Utf8Bytes<A> as ::cribble::LiftIn<A>>::read_in(__v, __alloc)?))
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<A: ::core::alloc::Allocator, __B> ::cribble::Borrows<crate::rows::Nick<__B>> for crate::rows::Nick<A> where __B: ::core::alloc::Allocator {
  fn lower_borrowed(__v: &crate::rows::Nick<__B>) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <crate::rows::Nick<__B> as ::cribble::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::Nick<__B>) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <crate::rows::Nick<__B> as ::cribble::Scalar>::storable(__v)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<A: ::core::alloc::Allocator, __V:? ::core::marker::Sized> ::cribble::Borrows<__V> for crate::rows::Nick<A> where ::packvec::Utf8Bytes<A>: ::cribble::Borrows<__V> {
  fn lower_borrowed(__v: &__V) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <::packvec::Utf8Bytes<A> as ::cribble::Borrows<__V>>::lower_borrowed(__v)
  }
  fn storable_borrowed(__v: &__V) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <::packvec::Utf8Bytes<A> as ::cribble::Borrows<__V>>::storable_borrowed(__v)
  }
}
#[allow(dead_code, deprecated)]
impl crate::rows::Rights {
  #[doc = "The flag `READ`, `0x1`."]
  pub const READ: Self = Self(1);
  #[doc = "The flag `ADMIN`, `0x40`."]
  pub const ADMIN: Self = Self(64);
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::Scalar for crate::rows::Rights {
  type Value = Self;
  type Kind = <u32 as ::cribble::Scalar>::Kind;
  type Ops = ::cribble::ops::Flags;
  const HOLDS: ::cribble::Holds = ::cribble::Holds::flags(65u64);
  const LENGTH: ::cribble::Length = <u32 as ::cribble::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::EnumMeta> = <u32 as ::cribble::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <u32 as ::cribble::Scalar>::lower(&__value.0)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <u32 as ::cribble::Scalar>::storable(&__value.0)?;
    if match ::core::convert::Into::<::cribble::ValueRef<'_>>::into(<u32 as ::cribble::Scalar>::lower(&__value.0)) {
      ::cribble::ValueRef::Number(__n) => __n.integer().and_then(| __bits |<u64 as ::core::convert::TryFrom<i128>>::try_from(__bits).ok()).is_some_and(| __bits | __bits &18446744073709551550u64 == 0),
      _ => false,
    }
     {
      ::core::result::Result::Ok(())
    }
    else {
      ::core::result::Result::Err(::cribble::Unstorable::undeclared_bits("Rights"))
    }
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<__A> ::cribble::LiftIn<__A> for crate::rows::Rights where u32: ::cribble::LiftIn<__A, Value = u32> {
  fn lift_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    let __raw = <u32 as ::cribble::LiftIn<__A>>::lift_in(__v, __alloc)?;
    if ! match ::core::convert::Into::<::cribble::ValueRef<'_>>::into(<u32 as ::cribble::Scalar>::lower(&__raw)) {
      ::cribble::ValueRef::Number(__n) => __n.integer().and_then(| __bits |<u64 as ::core::convert::TryFrom<i128>>::try_from(__bits).ok()).is_some_and(| __bits | __bits &18446744073709551550u64 == 0),
      _ => false,
    }
     {
      return ::core::result::Result::Err(::cribble::BadValue::Range);
    }
    ::core::result::Result::Ok(Self(__raw))
  }
  fn read_in(__v: ::cribble::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::BadValue> {
    let __raw = <u32 as ::cribble::LiftIn<__A>>::read_in(__v, __alloc)?;
    if ! match ::core::convert::Into::<::cribble::ValueRef<'_>>::into(<u32 as ::cribble::Scalar>::lower(&__raw)) {
      ::cribble::ValueRef::Number(__n) => __n.integer().and_then(| __bits |<u64 as ::core::convert::TryFrom<i128>>::try_from(__bits).ok()).is_some_and(| __bits | __bits &18446744073709551550u64 == 0),
      _ => false,
    }
     {
      return ::core::result::Result::Err(::cribble::BadValue::Range);
    }
    ::core::result::Result::Ok(Self(__raw))
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::Borrows<crate::rows::Rights> for crate::rows::Rights {
  fn lower_borrowed(__v: &crate::rows::Rights) -> <Self::Kind as ::cribble::Kind>::Ref<'_> {
    <crate::rows::Rights as ::cribble::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::Rights) -> ::core::result::Result<(), ::cribble::Unstorable> {
    <crate::rows::Rights as ::cribble::Scalar>::storable(__v)
  }
}
