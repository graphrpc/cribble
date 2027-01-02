#[doc = "The constants of [`crate::rows::Project`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum ProjectFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl ProjectFields {
    #[doc = "The path to `id`."]
    pub const ID: ::cribble::__private::PathTo<crate::rows::Project, i64> = ::cribble::__private::Path::new(0);
    #[doc = "What people call it.\n\nThe path to `name`."]
    pub const NAME: ::cribble::__private::PathTo<crate::rows::Project, ::std::string::String> = ::cribble::__private::Path::new(1);
  }
  #[automatically_derived]
  impl ::cribble::__private::Row for crate::rows::Project {
    type Of = crate::rows::Project;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<i64>(&self.id),
        1 => ::cribble::__private::layers::natural::<::std::string::String>(&self.name),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<i64>(&self.id, __f),
        1 => ::cribble::__private::layers::natural_each::<::std::string::String>(&self.name, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::rows::Project {
    type Guarding = ::cribble::__private::guard::Ready;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Project", &[ProjectFields::ID.named("id"), ProjectFields::NAME.named("name").with_was(&["title"]).with_max(80)], &[]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Entity for crate::rows::Project {
    type Key = <Self::KeyPaths as ::cribble::__private::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::__private::PathTo<crate::rows::Project, i64>,);
    const KEY: Self::KeyPaths = (ProjectFields::ID,);
    const UNIQUE: &'static [&'static [::cribble::__private::Steps]]
    = &[&[ProjectFields::NAME.steps()]];
  }
  const _: () = ::cribble::__private::Meta::check::<crate::rows::Project>();
};
#[doc = "The constants of [`crate::rows::Issue`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum IssueFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl IssueFields {
    #[doc = "The path to `project_id`."]
    pub const PROJECT_ID: ::cribble::__private::PathTo<crate::rows::Issue, i64> = ::cribble::__private::Path::new(0);
    #[doc = "The path to `no`."]
    pub const NO: ::cribble::__private::PathTo<crate::rows::Issue, i64> = ::cribble::__private::Path::new(1);
    #[doc = "The path to `parent_no`."]
    pub const PARENT_NO: ::cribble::__private::PathTo<crate::rows::Issue, ::core::option::Option<i64>> = ::cribble::__private::Path::new(2);
    #[doc = "The path to `hash`."]
    pub const HASH: ::cribble::__private::Path<crate::rows::Issue, ::cribble::__private::Blob<<::core::option::Option<::std::vec::Vec<u8>> as ::cribble::__private::layers::Nested>::Inside>, ::cribble::__private::path::Maybe> = ::cribble::__private::Path::new(3);
    #[doc = "The path to `also_in`."]
    pub const ALSO_IN: ::cribble::__private::PathTo<crate::rows::Issue, ::std::vec::Vec<i64>> = ::cribble::__private::Path::new(4);
    #[doc = "The path to `stay`."]
    pub const STAY: ::cribble::__private::PathTo<crate::rows::Issue, crate::rows::Stay> = ::cribble::__private::Path::new(5);
    #[doc = "Where it is worked on.\n\nThe relation `project`, to `crate::rows::Project`."]
    pub const PROJECT: ::cribble::__private::Link<crate::rows::Issue, crate::rows::Project, ::cribble::__private::One> = ::cribble::__private::layers::held(0, "project", IssueFields::PROJECT_ID);
    #[doc = "The relation `parent`, to `crate::rows::Issue`."]
    pub const PARENT: ::cribble::__private::Link<crate::rows::Issue, crate::rows::Issue, ::cribble::__private::One> = ::cribble::__private::Link::reference(1, "parent", &[::cribble::__private::pair(IssueFields::PROJECT_ID, <crate::rows::Issue as ::cribble::__private::Entity>::KEY.0), ::cribble::__private::pair(IssueFields::PARENT_NO, <crate::rows::Issue as ::cribble::__private::Entity>::KEY.1)]);
    #[doc = "The relation `others`, to `crate::rows::Project`."]
    pub const OTHERS: ::cribble::__private::Link<crate::rows::Issue, crate::rows::Project, ::cribble::__private::Many> = ::cribble::__private::layers::held(2, "others", IssueFields::ALSO_IN);
    #[doc = "The relation `around`, to `crate::rows::Issue`."]
    pub const AROUND: ::cribble::__private::Link<crate::rows::Issue, crate::rows::Issue, ::cribble::__private::Many> = ::cribble::__private::Link::join(3, "around", &[::cribble::__private::pair(IssueFields::PROJECT_ID, IssueFields::PROJECT_ID)]).open();
    #[doc = "The relation `parts`, to `crate::rows::Issue`."]
    pub const PARTS: ::cribble::__private::Link<crate::rows::Issue, crate::rows::Issue, ::cribble::__private::Many> = IssueFields::PARENT.back(4, "parts");
  }
  #[automatically_derived]
  impl ::cribble::__private::Row for crate::rows::Issue {
    type Of = crate::rows::Issue;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<i64>(&self.project_id),
        1 => ::cribble::__private::layers::natural::<i64>(&self.no),
        2 => ::cribble::__private::layers::natural::<::core::option::Option<i64>>(&self.parent_no),
        3 => ::cribble::__private::layers::worded::<::cribble::__private::Nullable<::cribble::__private::Blob<<::core::option::Option<::std::vec::Vec<u8>> as ::cribble::__private::layers::Nested>::Inside>>, _, _>(&self.hash),
        4 => ::cribble::__private::layers::natural::<::std::vec::Vec<i64>>(&self.also_in),
        5 => ::cribble::__private::layers::natural::<crate::rows::Stay>(&self.stay),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<i64>(&self.project_id, __f),
        1 => ::cribble::__private::layers::natural_each::<i64>(&self.no, __f),
        2 => ::cribble::__private::layers::natural_each::<::core::option::Option<i64>>(&self.parent_no, __f),
        4 => ::cribble::__private::layers::natural_each::<::std::vec::Vec<i64>>(&self.also_in, __f),
        5 => ::cribble::__private::layers::natural_each::<crate::rows::Stay>(&self.stay, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::rows::Issue {
    type Guarding = ::cribble::__private::guard::NeedsGuard<<crate::rows::Issue as ::cribble::__private::Guarded>::By>;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Issue", &[IssueFields::PROJECT_ID.named("project_id"), IssueFields::NO.named("no"), IssueFields::PARENT_NO.named("parent_no"), IssueFields::HASH.named("hash").with_policy(::cribble::__private::PolicyWord::Restricted).with_nulls(::cribble::__private::NullPlace::Last), IssueFields::ALSO_IN.named("also_in"), IssueFields::STAY.named("stay")], &[IssueFields::PROJECT.raw(), IssueFields::PARENT.raw(), IssueFields::OTHERS.raw(), IssueFields::AROUND.raw(), IssueFields::PARTS.raw()]).with_was(&["Ticket"]).with_revision(2);
  }
  #[automatically_derived]
  impl ::cribble::__private::Entity for crate::rows::Issue {
    type Key = <Self::KeyPaths as ::cribble::__private::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::__private::PathTo<crate::rows::Issue, i64>, ::cribble::__private::PathTo<crate::rows::Issue, i64>,);
    const KEY: Self::KeyPaths = (IssueFields::PROJECT_ID, IssueFields::NO,);
  }
  const _: () = ::cribble::__private::Meta::check::<crate::rows::Issue>();
};
#[doc = "The constants of [`crate::rows::Stay`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum StayFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl StayFields {
    #[doc = "The path to `start`."]
    pub const START: ::cribble::__private::PathTo<crate::rows::Stay, i64> = ::cribble::__private::Path::new(0);
    #[doc = "The path to `end`."]
    pub const END: ::cribble::__private::PathTo<crate::rows::Stay, i64> = ::cribble::__private::Path::new(1);
  }
  #[automatically_derived]
  impl ::cribble::__private::Row for crate::rows::Stay {
    type Of = crate::rows::Stay;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<i64>(self.start()),
        1 => ::cribble::__private::layers::natural::<i64>(self.end()),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<i64>(self.start(), __f),
        1 => ::cribble::__private::layers::natural_each::<i64>(self.end(), __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::rows::Stay {
    type Guarding = ::cribble::__private::guard::Anywhere;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Stay", &[StayFields::START.named("start"), StayFields::END.named("end")], &[]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Composite for crate::rows::Stay {
    type Ops = ::cribble::__private::ops::Ordered;
  }
  #[automatically_derived]
  impl ::cribble::__private::Ranged for crate::rows::Stay {
    type Point = ::cribble::__private::layers::Core<i64>;
    const START: ::cribble::__private::Path<Self, Self::Point> = StayFields::START;
    const END: ::cribble::__private::Path<Self, Self::Point> = StayFields::END;
  }
  #[automatically_derived]
  impl ::cribble::__private::Field for crate::rows::Stay {
    type Shape = ::cribble::__private::Whole<crate::rows::Stay>;
    type How = ::cribble::__private::layers::Here;
    type Packed = ::cribble::__private::layers::Apart;
  }
  #[automatically_derived]
  impl<__B: ::core::alloc::Allocator> ::cribble::__private::Field for ::cribble::__private::layers::Boxed<crate::rows::Stay, __B> {
    type Shape = ::cribble::__private::Whole<crate::rows::Stay>;
    type How = ::cribble::__private::layers::Through<::cribble::__private::layers::Here>;
    type Packed = ::cribble::__private::layers::Apart;
  }
  const _: () = ::cribble::__private::Meta::check::<crate::rows::Stay>();
};
#[doc = "The constants of [`crate::rows::Note`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum NoteFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  #[allow(dead_code)]
  type A = ::std::alloc::Global;
  #[allow(dead_code, deprecated)]
  fn __allocator<A: ::core::alloc::Allocator>() {
    fn __is<__T: ::core::alloc::Allocator +? ::core::marker::Sized>() {}
    __is::<A>();
  }
  impl NoteFields {
    #[doc = "The path to `text`."]
    pub const TEXT: ::cribble::__private::PathTo<crate::rows::Note, ::packvec::Utf8Bytes<A>> = ::cribble::__private::Path::new(0);
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::__private::Row for crate::rows::Note<A> {
    type Of = crate::rows::Note;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<::packvec::Utf8Bytes<A>>(&self.text),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<::packvec::Utf8Bytes<A>>(&self.text, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::rows::Note {
    type Guarding = ::cribble::__private::guard::Anywhere;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Note", &[NoteFields::TEXT.named("text")], &[]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Composite for crate::rows::Note {
    type Ops = ::cribble::__private::ops::Opaque;
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::__private::Field for crate::rows::Note<A> {
    type Shape = ::cribble::__private::Whole<crate::rows::Note>;
    type How = ::cribble::__private::layers::Here;
    type Packed = ::cribble::__private::layers::Apart;
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator, __B: ::core::alloc::Allocator> ::cribble::__private::Field for ::cribble::__private::layers::Boxed<crate::rows::Note<A>, __B> {
    type Shape = ::cribble::__private::Whole<crate::rows::Note>;
    type How = ::cribble::__private::layers::Through<::cribble::__private::layers::Here>;
    type Packed = ::cribble::__private::layers::Apart;
  }
  const _: () = ::cribble::__private::Meta::check::<crate::rows::Note>();
};
