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
    pub const ID: ::cribble::PathTo<crate::memory_rows::Issue, i64> = ::cribble::Path::new(0);
    #[doc = "The path to `title`."]
    pub const TITLE: ::cribble::PathTo<crate::memory_rows::Issue, ::packvec::Utf8Bytes<A>> = ::cribble::Path::new(1);
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::Row for crate::memory_rows::Issue<A> {
    type Of = crate::memory_rows::Issue;
    fn cell(&self, __member: u16) -> ::cribble::Cell<'_> {
      match __member {
        0 => ::cribble::layers::natural::<i64>(&self.id),
        1 => ::cribble::layers::natural::<::packvec::Utf8Bytes<A>>(&self.title),
        _ => ::cribble::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::layers::natural_each::<i64>(&self.id, __f),
        1 => ::cribble::layers::natural_each::<::packvec::Utf8Bytes<A>>(&self.title, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::Members for crate::memory_rows::Issue {
    type Guarding = ::cribble::guard::Ready;
    const PARTS: ::cribble::Parts = ::cribble::Parts::new("Issue", &[crate::memory_rows::Issue::ID.named("id"), crate::memory_rows::Issue::TITLE.named("title")], &[]);
  }
  #[automatically_derived]
  impl ::cribble::Entity for crate::memory_rows::Issue {
    type Key = <Self::KeyPaths as ::cribble::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::PathTo<crate::memory_rows::Issue, i64>,);
    const KEY: Self::KeyPaths = (crate::memory_rows::Issue::ID,);
  }
  const _: () = ::cribble::Meta::check::<crate::memory_rows::Issue>();
};
#[allow(deprecated)]
const _: () = {
  #[automatically_derived]
  impl ::cribble::FilterInput for crate::memory_rows::IssueFilter {
    type Of = crate::memory_rows::Issue;
    fn read<__A: ::core::alloc::Allocator + ::core::clone::Clone>(&self, __r: &mut ::cribble::read::Reader<'_, Self::Of, __A>,) {
      __r.and(&self.and);
      __r.or(&self.or);
      __r.not(&self.not);
      __r.member(crate::memory_rows::Issue::ID, &self.id);
      __r.member(crate::memory_rows::Issue::TITLE, &self.title);
    }
  }
};
