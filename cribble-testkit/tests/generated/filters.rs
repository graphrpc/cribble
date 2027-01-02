#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  #[allow(dead_code)]
  type A = ::std::alloc::Global;
  #[allow(dead_code, deprecated)]
  fn __allocator<A: ::core::alloc::Allocator>() {
    fn __is<__T: ::core::alloc::Allocator +? ::core::marker::Sized>() {}
    __is::<A>();
  }
  impl crate::memory_rows::Issue {
    #[doc = "The path to `id`."]
    pub const ID: ::cribble::__private::PathTo<crate::memory_rows::Issue, i64> = ::cribble::__private::Path::new(0);
    #[doc = "The path to `title`."]
    pub const TITLE: ::cribble::__private::PathTo<crate::memory_rows::Issue, ::packvec::Utf8Bytes<A>> = ::cribble::__private::Path::new(1);
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::__private::Row for crate::memory_rows::Issue<A> {
    type Of = crate::memory_rows::Issue;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<i64>(&self.id),
        1 => ::cribble::__private::layers::natural::<::packvec::Utf8Bytes<A>>(&self.title),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<i64>(&self.id, __f),
        1 => ::cribble::__private::layers::natural_each::<::packvec::Utf8Bytes<A>>(&self.title, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::memory_rows::Issue {
    type Guarding = ::cribble::__private::guard::Ready;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Issue", &[crate::memory_rows::Issue::ID.named("id"), crate::memory_rows::Issue::TITLE.named("title")], &[]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Entity for crate::memory_rows::Issue {
    type Key = <Self::KeyPaths as ::cribble::__private::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::__private::PathTo<crate::memory_rows::Issue, i64>,);
    const KEY: Self::KeyPaths = (crate::memory_rows::Issue::ID,);
  }
  const _: () = ::cribble::__private::Meta::check::<crate::memory_rows::Issue>();
};
#[allow(deprecated)]
const _: () = {
  #[automatically_derived]
  impl ::cribble::__private::FilterInput for crate::memory_rows::IssueFilter {
    type Of = crate::memory_rows::Issue;
    fn read<__A: ::core::alloc::Allocator + ::core::clone::Clone>(&self, __r: &mut ::cribble::__private::read::Reader<'_, Self::Of, __A>,) {
      __r.and(&self.and);
      __r.or(&self.or);
      __r.not(&self.not);
      __r.member(crate::memory_rows::Issue::ID, &self.id);
      __r.member(crate::memory_rows::Issue::TITLE, &self.title);
    }
  }
};
