#[allow(deprecated)]
const _: () = {
  const __NAMES: &::cribble::__private::EnumMeta = {
    &::cribble::__private::EnumMeta::by_name("state", &[::cribble::__private::enums::EnumValue::new("todo").with_was(&["open"]), ::cribble::__private::enums::EnumValue::new("done")])
  };
  #[automatically_derived]
  impl ::cribble::__private::Scalar for crate::rows::State {
    type Value = Self;
    type Kind = ::cribble::__private::kind::Text;
    type Ops = ::cribble::__private::ops::Equal;
    const LENGTH: ::cribble::__private::Length = __NAMES.length();
    const ENUM: ::core::option::Option<&'static ::cribble::__private::EnumMeta> = ::core::option::Option::Some(__NAMES);
    fn lower(__value: &Self) -> &str {
      match __value {
        Self::Todo => "todo",
        Self::Done => "done",
      }
    }
  }
  fn __made<__A>(__meant: ::cribble::__private::enums::Meant<'_>, __alloc: &__A,) -> ::core::result::Result<crate::rows::State, ::cribble::__private::BadValue> {
    match __meant {
      ::cribble::__private::enums::Meant::Value(0) => ::core::result::Result::Ok(<crate::rows::State>::Todo),
      ::cribble::__private::enums::Meant::Value(1) => ::core::result::Result::Ok(<crate::rows::State>::Done),
      _ => ::core::result::Result::Err(::cribble::__private::BadValue::Unknown(__NAMES)),
    }
  }
  #[automatically_derived]
  impl<__A> ::cribble::__private::LiftIn<__A> for crate::rows::State {
    fn lift_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::State, ::cribble::__private::BadValue> {
      __made(__NAMES.lift(__v)?, __alloc)
    }
    fn read_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::State, ::cribble::__private::BadValue> {
      __made(__NAMES.read(__v)?, __alloc)
    }
  }
  #[automatically_derived]
  #[allow(deprecated)]
  impl ::cribble::__private::Borrows<crate::rows::State> for crate::rows::State {
    fn lower_borrowed(__v: &crate::rows::State) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
      <crate::rows::State as ::cribble::__private::Scalar>::lower(__v)
    }
    fn storable_borrowed(__v: &crate::rows::State) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
      <crate::rows::State as ::cribble::__private::Scalar>::storable(__v)
    }
  }
};
#[allow(deprecated)]
const _: () = {
  const __NAMES: &::cribble::__private::EnumMeta = {
    &::cribble::__private::EnumMeta::by_number("Level", &[::cribble::__private::enums::EnumValue::new("low").with_number(1u32)]).with_unknown::<u32>()
  };
  #[automatically_derived]
  impl ::cribble::__private::Scalar for crate::rows::Level {
    type Value = Self;
    type Kind = ::cribble::__private::kind::Number;
    type Ops = ::cribble::__private::ops::Ordered;
    const LENGTH: ::cribble::__private::Length = __NAMES.length();
    const HOLDS: ::cribble::__private::Holds = ::cribble::__private::Holds::unsigned(32);
    const ENUM: ::core::option::Option<&'static ::cribble::__private::EnumMeta> = ::core::option::Option::Some(__NAMES);
    fn lower(__value: &Self) -> ::cribble::__private::Number<'_> {
      match __value {
        Self::Low => ::cribble::__private::Number::int(1),
        Self::Other(__held) => {
          let __number = <u32 as ::cribble::__private::enums::UnknownNumber>::number(__held);
          ::cribble::__private::Number::int(__number as i128)
        }
      }
    }
    fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
      match __value {
        Self::Other(__held) => {
          let __number = <u32 as ::cribble::__private::enums::UnknownNumber>::number(__held);
          match __NAMES.lift(::cribble::__private::ValueRef::Number(::cribble::__private::Number::int(__number as i128))) {
            ::core::result::Result::Ok(::cribble::__private::enums::Meant::Value(__i)) => {
              ::core::result::Result::Err(::cribble::__private::Unstorable::known("Level", __NAMES.values() [__i].name(),))
            }
            _ => ::core::result::Result::Ok(()),
          }
        }
        _ => ::core::result::Result::Ok(()),
      }
    }
  }
  fn __made<__A>(__meant: ::cribble::__private::enums::Meant<'_>, __alloc: &__A,) -> ::core::result::Result<crate::rows::Level, ::cribble::__private::BadValue> {
    match __meant {
      ::cribble::__private::enums::Meant::Value(0) => ::core::result::Result::Ok(<crate::rows::Level>::Low),
      ::cribble::__private::enums::Meant::Unknown(::cribble::__private::enums::Held::Number(__number)) => {
        let __held = <u32 as ::cribble::__private::enums::UnknownNumber>::from_number(__number);
        ::core::result::Result::Ok(<crate::rows::Level>::Other(__held))
      }
      _ => ::core::result::Result::Err(::cribble::__private::BadValue::Unknown(__NAMES)),
    }
  }
  #[automatically_derived]
  impl<__A> ::cribble::__private::LiftIn<__A> for crate::rows::Level {
    fn lift_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::Level, ::cribble::__private::BadValue> {
      __made(__NAMES.lift(__v)?, __alloc)
    }
    fn read_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A) -> ::core::result::Result<crate::rows::Level, ::cribble::__private::BadValue> {
      __made(__NAMES.read(__v)?, __alloc)
    }
  }
  #[automatically_derived]
  #[allow(deprecated)]
  impl ::cribble::__private::Borrows<crate::rows::Level> for crate::rows::Level {
    fn lower_borrowed(__v: &crate::rows::Level) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
      <crate::rows::Level as ::cribble::__private::Scalar>::lower(__v)
    }
    fn storable_borrowed(__v: &crate::rows::Level) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
      <crate::rows::Level as ::cribble::__private::Scalar>::storable(__v)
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
  const __NAMES: &::cribble::__private::EnumMeta = {
    #[allow(dead_code)]
    type A = ::std::alloc::Global;
    &::cribble::__private::EnumMeta::by_name("Sort", &[::cribble::__private::enums::EnumValue::new("bug")]).with_unknown::<::packvec::Utf8Bytes<A>>()
  };
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::__private::Scalar for crate::rows::Sort<A> {
    type Value = Self;
    type Kind = ::cribble::__private::kind::Text;
    type Ops = ::cribble::__private::ops::Equal;
    const LENGTH: ::cribble::__private::Length = __NAMES.length();
    const ENUM: ::core::option::Option<&'static ::cribble::__private::EnumMeta> = ::core::option::Option::Some(__NAMES);
    fn lower(__value: &Self) -> &str {
      match __value {
        Self::Bug => "bug",
        Self::Other(__held) => match<::packvec::Utf8Bytes<A> as ::cribble::__private::enums::Unknown>::held(__held) {
          ::cribble::__private::enums::Held::Name(__name) => __name,
          ::cribble::__private::enums::Held::Number(_) => ::cribble::__private::enums::NO_NAME,
        },
      }
    }
    fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
      match __value {
        Self::Other(__held) => match<::packvec::Utf8Bytes<A> as ::cribble::__private::enums::Unknown>::held(__held) {
          ::cribble::__private::enums::Held::Name(__held) => {
            match __NAMES.read(::cribble::__private::ValueRef::Text(__held)) {
              ::core::result::Result::Ok(::cribble::__private::enums::Meant::Value(__i)) => {
                ::core::result::Result::Err(::cribble::__private::Unstorable::known("Sort", __NAMES.values() [__i].name(),))
              }
              _ => ::core::result::Result::Ok(()),
            }
          }
          ::cribble::__private::enums::Held::Number(__number) => {
            ::core::result::Result::Err(::cribble::__private::Unstorable::no_name("Sort", __number))
          }
        },
        _ => ::core::result::Result::Ok(()),
      }
    }
  }
  fn __made<A: ::core::alloc::Allocator + ::core::clone::Clone>(__meant: ::cribble::__private::enums::Meant<'_>, __alloc: &A,) -> ::core::result::Result<crate::rows::Sort<A>, ::cribble::__private::BadValue> {
    match __meant {
      ::cribble::__private::enums::Meant::Value(0) => ::core::result::Result::Ok(<crate::rows::Sort<A>>::Bug),
      ::cribble::__private::enums::Meant::Unknown(::cribble::__private::enums::Held::Name(__name)) => {
        <::packvec::Utf8Bytes<A> as ::cribble::__private::enums::UnknownIn<A>>::from_name_in(__name, __alloc)?.map(<crate::rows::Sort<A>>::Other).ok_or(::cribble::__private::BadValue::Unknown(__NAMES))
      }
      _ => ::core::result::Result::Err(::cribble::__private::BadValue::Unknown(__NAMES)),
    }
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator + ::core::clone::Clone> ::cribble::__private::LiftIn<A> for crate::rows::Sort<A> {
    fn lift_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &A) -> ::core::result::Result<crate::rows::Sort<A>, ::cribble::__private::BadValue> {
      __made(__NAMES.lift(__v)?, __alloc)
    }
    fn read_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &A) -> ::core::result::Result<crate::rows::Sort<A>, ::cribble::__private::BadValue> {
      __made(__NAMES.read(__v)?, __alloc)
    }
  }
  #[automatically_derived]
  #[allow(deprecated)]
  impl<A: ::core::alloc::Allocator, __B> ::cribble::__private::Borrows<crate::rows::Sort<__B>> for crate::rows::Sort<A> where __B: ::core::alloc::Allocator {
    fn lower_borrowed(__v: &crate::rows::Sort<__B>) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
      <crate::rows::Sort<__B> as ::cribble::__private::Scalar>::lower(__v)
    }
    fn storable_borrowed(__v: &crate::rows::Sort<__B>) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
      <crate::rows::Sort<__B> as ::cribble::__private::Scalar>::storable(__v)
    }
  }
};
#[allow(deprecated)]
const _: () = ::cribble::__private::ops::fewer::<crate::rows::UserId, i64>();
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::__private::Scalar for crate::rows::UserId {
  type Value = Self;
  type Kind = <i64 as ::cribble::__private::Scalar>::Kind;
  type Ops = ::cribble::__private::ops::Equal;
  const HOLDS: ::cribble::__private::Holds = <i64 as ::cribble::__private::Scalar>::HOLDS;
  const LENGTH: ::cribble::__private::Length = <i64 as ::cribble::__private::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::__private::EnumMeta> = <i64 as ::cribble::__private::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <i64 as ::cribble::__private::Scalar>::lower(&__value.0)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <i64 as ::cribble::__private::Scalar>::storable(&__value.0)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<__A> ::cribble::__private::LiftIn<__A> for crate::rows::UserId where i64: ::cribble::__private::LiftIn<__A, Value = i64> {
  fn lift_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    ::core::result::Result::Ok(Self(<i64 as ::cribble::__private::LiftIn<__A>>::lift_in(__v, __alloc)?))
  }
  fn read_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    ::core::result::Result::Ok(Self(<i64 as ::cribble::__private::LiftIn<__A>>::read_in(__v, __alloc)?))
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::__private::Borrows<crate::rows::UserId> for crate::rows::UserId {
  fn lower_borrowed(__v: &crate::rows::UserId) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <crate::rows::UserId as ::cribble::__private::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::UserId) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <crate::rows::UserId as ::cribble::__private::Scalar>::storable(__v)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::__private::Scalar for crate::rows::Digest {
  type Value = Self;
  type Kind = <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::Scalar>::Kind;
  type Ops = <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::Scalar>::Ops;
  const HOLDS: ::cribble::__private::Holds = <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::Scalar>::HOLDS;
  const LENGTH: ::cribble::__private::Length = <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::__private::EnumMeta> = <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::Scalar>::lower(&__value.bytes)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::Scalar>::storable(&__value.bytes)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<__A> ::cribble::__private::LiftIn<__A> for crate::rows::Digest where ::cribble::__private::Blob<[u8; 4]>: ::cribble::__private::LiftIn<__A, Value = [u8; 4]> {
  fn lift_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    ::core::result::Result::Ok(Self { bytes: <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::LiftIn<__A>>::lift_in(__v, __alloc)?, seen: ::core::default::Default::default(), })
  }
  fn read_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    ::core::result::Result::Ok(Self { bytes: <::cribble::__private::Blob<[u8; 4]> as ::cribble::__private::LiftIn<__A>>::read_in(__v, __alloc)?, seen: ::core::default::Default::default(), })
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::__private::Borrows<crate::rows::Digest> for crate::rows::Digest {
  fn lower_borrowed(__v: &crate::rows::Digest) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <crate::rows::Digest as ::cribble::__private::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::Digest) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <crate::rows::Digest as ::cribble::__private::Scalar>::storable(__v)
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
impl<A: ::core::alloc::Allocator> ::cribble::__private::Scalar for crate::rows::Nick<A> {
  type Value = Self;
  type Kind = <::packvec::Utf8Bytes<A> as ::cribble::__private::Scalar>::Kind;
  type Ops = <::packvec::Utf8Bytes<A> as ::cribble::__private::Scalar>::Ops;
  const HOLDS: ::cribble::__private::Holds = <::packvec::Utf8Bytes<A> as ::cribble::__private::Scalar>::HOLDS;
  const LENGTH: ::cribble::__private::Length = <::packvec::Utf8Bytes<A> as ::cribble::__private::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::__private::EnumMeta> = <::packvec::Utf8Bytes<A> as ::cribble::__private::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <::packvec::Utf8Bytes<A> as ::cribble::__private::Scalar>::lower(&__value.0)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <::packvec::Utf8Bytes<A> as ::cribble::__private::Scalar>::storable(&__value.0)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<A: ::core::alloc::Allocator + ::core::clone::Clone> ::cribble::__private::LiftIn<A> for crate::rows::Nick<A> {
  fn lift_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    ::core::result::Result::Ok(Self(<::packvec::Utf8Bytes<A> as ::cribble::__private::LiftIn<A>>::lift_in(__v, __alloc)?))
  }
  fn read_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    ::core::result::Result::Ok(Self(<::packvec::Utf8Bytes<A> as ::cribble::__private::LiftIn<A>>::read_in(__v, __alloc)?))
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<A: ::core::alloc::Allocator, __B> ::cribble::__private::Borrows<crate::rows::Nick<__B>> for crate::rows::Nick<A> where __B: ::core::alloc::Allocator {
  fn lower_borrowed(__v: &crate::rows::Nick<__B>) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <crate::rows::Nick<__B> as ::cribble::__private::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::Nick<__B>) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <crate::rows::Nick<__B> as ::cribble::__private::Scalar>::storable(__v)
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<A: ::core::alloc::Allocator, __V:? ::core::marker::Sized> ::cribble::__private::Borrows<__V> for crate::rows::Nick<A> where ::packvec::Utf8Bytes<A>: ::cribble::__private::Borrows<__V> {
  fn lower_borrowed(__v: &__V) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <::packvec::Utf8Bytes<A> as ::cribble::__private::Borrows<__V>>::lower_borrowed(__v)
  }
  fn storable_borrowed(__v: &__V) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <::packvec::Utf8Bytes<A> as ::cribble::__private::Borrows<__V>>::storable_borrowed(__v)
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
impl ::cribble::__private::Scalar for crate::rows::Rights {
  type Value = Self;
  type Kind = <u32 as ::cribble::__private::Scalar>::Kind;
  type Ops = ::cribble::__private::ops::Flags;
  const HOLDS: ::cribble::__private::Holds = ::cribble::__private::Holds::flags(65u64);
  const LENGTH: ::cribble::__private::Length = <u32 as ::cribble::__private::Scalar>::LENGTH;
  const ENUM: ::core::option::Option<&'static ::cribble::__private::EnumMeta> = <u32 as ::cribble::__private::Scalar>::ENUM;
  fn lower(__value: &Self) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <u32 as ::cribble::__private::Scalar>::lower(&__value.0)
  }
  fn storable(__value: &Self) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <u32 as ::cribble::__private::Scalar>::storable(&__value.0)?;
    if match ::core::convert::Into::<::cribble::__private::ValueRef<'_>>::into(<u32 as ::cribble::__private::Scalar>::lower(&__value.0)) {
      ::cribble::__private::ValueRef::Number(__n) => __n.integer().and_then(| __bits |<u64 as ::core::convert::TryFrom<i128>>::try_from(__bits).ok()).is_some_and(| __bits | __bits &18446744073709551550u64 == 0),
      _ => false,
    }
     {
      ::core::result::Result::Ok(())
    }
    else {
      ::core::result::Result::Err(::cribble::__private::Unstorable::undeclared_bits("Rights"))
    }
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl<__A> ::cribble::__private::LiftIn<__A> for crate::rows::Rights where u32: ::cribble::__private::LiftIn<__A, Value = u32> {
  fn lift_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    let __raw = <u32 as ::cribble::__private::LiftIn<__A>>::lift_in(__v, __alloc)?;
    if ! match ::core::convert::Into::<::cribble::__private::ValueRef<'_>>::into(<u32 as ::cribble::__private::Scalar>::lower(&__raw)) {
      ::cribble::__private::ValueRef::Number(__n) => __n.integer().and_then(| __bits |<u64 as ::core::convert::TryFrom<i128>>::try_from(__bits).ok()).is_some_and(| __bits | __bits &18446744073709551550u64 == 0),
      _ => false,
    }
     {
      return ::core::result::Result::Err(::cribble::__private::BadValue::Range);
    }
    ::core::result::Result::Ok(Self(__raw))
  }
  fn read_in(__v: ::cribble::__private::ValueRef<'_>, __alloc: &__A,) -> ::core::result::Result<Self, ::cribble::__private::BadValue> {
    let __raw = <u32 as ::cribble::__private::LiftIn<__A>>::read_in(__v, __alloc)?;
    if ! match ::core::convert::Into::<::cribble::__private::ValueRef<'_>>::into(<u32 as ::cribble::__private::Scalar>::lower(&__raw)) {
      ::cribble::__private::ValueRef::Number(__n) => __n.integer().and_then(| __bits |<u64 as ::core::convert::TryFrom<i128>>::try_from(__bits).ok()).is_some_and(| __bits | __bits &18446744073709551550u64 == 0),
      _ => false,
    }
     {
      return ::core::result::Result::Err(::cribble::__private::BadValue::Range);
    }
    ::core::result::Result::Ok(Self(__raw))
  }
}
#[automatically_derived]
#[allow(deprecated)]
impl ::cribble::__private::Borrows<crate::rows::Rights> for crate::rows::Rights {
  fn lower_borrowed(__v: &crate::rows::Rights) -> <Self::Kind as ::cribble::__private::Kind>::Ref<'_> {
    <crate::rows::Rights as ::cribble::__private::Scalar>::lower(__v)
  }
  fn storable_borrowed(__v: &crate::rows::Rights) -> ::core::result::Result<(), ::cribble::__private::Unstorable> {
    <crate::rows::Rights as ::cribble::__private::Scalar>::storable(__v)
  }
}
