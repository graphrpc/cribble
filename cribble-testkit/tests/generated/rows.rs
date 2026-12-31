#[doc = "The constants of [`crate::rows::Project`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum ProjectFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl ProjectFields {
    #[doc = "The path to `id`."]
    pub const ID: ::cribble::PathTo<crate::rows::Project, i64> = ::cribble::Path::new(0);
    #[doc = "What people call it.\n\nThe path to `name`."]
    pub const NAME: ::cribble::PathTo<crate::rows::Project, ::std::string::String> = ::cribble::Path::new(1);
  }
  #[automatically_derived]
  impl ::cribble::Row for crate::rows::Project {
    type Of = crate::rows::Project;
    fn cell(&self, __member: u16) -> ::cribble::Cell<'_> {
      match __member {
        0 => ::cribble::layers::natural::<i64>(&self.id),
        1 => ::cribble::layers::natural::<::std::string::String>(&self.name),
        _ => ::cribble::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::layers::natural_each::<i64>(&self.id, __f),
        1 => ::cribble::layers::natural_each::<::std::string::String>(&self.name, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::Members for crate::rows::Project {
    type Guarding = ::cribble::guard::Ready;
    const PARTS: ::cribble::Parts = ::cribble::Parts::new("Project", &[ProjectFields::ID.named("id"), ProjectFields::NAME.named("name").with_was(&["title"]).with_max(80)], &[]);
  }
  #[automatically_derived]
  impl ::cribble::Entity for crate::rows::Project {
    type Key = <Self::KeyPaths as ::cribble::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::PathTo<crate::rows::Project, i64>,);
    const KEY: Self::KeyPaths = (ProjectFields::ID,);
    const UNIQUE: &'static [&'static [::cribble::Steps]]
    = &[&[ProjectFields::NAME.steps()]];
  }
  const _: () = ::cribble::Meta::check::<crate::rows::Project>();
};
#[doc = "The constants of [`crate::rows::Issue`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum IssueFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl IssueFields {
    #[doc = "The path to `project_id`."]
    pub const PROJECT_ID: ::cribble::PathTo<crate::rows::Issue, i64> = ::cribble::Path::new(0);
    #[doc = "The path to `no`."]
    pub const NO: ::cribble::PathTo<crate::rows::Issue, i64> = ::cribble::Path::new(1);
    #[doc = "The path to `parent_no`."]
    pub const PARENT_NO: ::cribble::PathTo<crate::rows::Issue, ::core::option::Option<i64>> = ::cribble::Path::new(2);
    #[doc = "The path to `hash`."]
    pub const HASH: ::cribble::Path<crate::rows::Issue, ::cribble::Blob<<::core::option::Option<::std::vec::Vec<u8>> as ::cribble::layers::Nested>::Inside>, ::cribble::path::Maybe> = ::cribble::Path::new(3);
    #[doc = "The path to `also_in`."]
    pub const ALSO_IN: ::cribble::PathTo<crate::rows::Issue, ::std::vec::Vec<i64>> = ::cribble::Path::new(4);
    #[doc = "The path to `stay`."]
    pub const STAY: ::cribble::PathTo<crate::rows::Issue, crate::rows::Stay> = ::cribble::Path::new(5);
    #[doc = "Where it is worked on.\n\nThe relation `project`, to `crate::rows::Project`."]
    pub const PROJECT: ::cribble::Link<crate::rows::Issue, crate::rows::Project, ::cribble::One> = ::cribble::layers::held(0, "project", IssueFields::PROJECT_ID);
    #[doc = "The relation `parent`, to `crate::rows::Issue`."]
    pub const PARENT: ::cribble::Link<crate::rows::Issue, crate::rows::Issue, ::cribble::One> = ::cribble::Link::reference(1, "parent", &[::cribble::pair(IssueFields::PROJECT_ID, <crate::rows::Issue as ::cribble::Entity>::KEY.0), ::cribble::pair(IssueFields::PARENT_NO, <crate::rows::Issue as ::cribble::Entity>::KEY.1)]);
    #[doc = "The relation `others`, to `crate::rows::Project`."]
    pub const OTHERS: ::cribble::Link<crate::rows::Issue, crate::rows::Project, ::cribble::Many> = ::cribble::layers::held(2, "others", IssueFields::ALSO_IN);
    #[doc = "The relation `around`, to `crate::rows::Issue`."]
    pub const AROUND: ::cribble::Link<crate::rows::Issue, crate::rows::Issue, ::cribble::Many> = ::cribble::Link::join(3, "around", &[::cribble::pair(IssueFields::PROJECT_ID, IssueFields::PROJECT_ID)]).open();
    #[doc = "The relation `parts`, to `crate::rows::Issue`."]
    pub const PARTS: ::cribble::Link<crate::rows::Issue, crate::rows::Issue, ::cribble::Many> = IssueFields::PARENT.back(4, "parts");
  }
  #[automatically_derived]
  impl ::cribble::Row for crate::rows::Issue {
    type Of = crate::rows::Issue;
    fn cell(&self, __member: u16) -> ::cribble::Cell<'_> {
      match __member {
        0 => ::cribble::layers::natural::<i64>(&self.project_id),
        1 => ::cribble::layers::natural::<i64>(&self.no),
        2 => ::cribble::layers::natural::<::core::option::Option<i64>>(&self.parent_no),
        3 => ::cribble::layers::worded::<::cribble::Nullable<::cribble::Blob<<::core::option::Option<::std::vec::Vec<u8>> as ::cribble::layers::Nested>::Inside>>, _, _>(&self.hash),
        4 => ::cribble::layers::natural::<::std::vec::Vec<i64>>(&self.also_in),
        5 => ::cribble::layers::natural::<crate::rows::Stay>(&self.stay),
        _ => ::cribble::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::layers::natural_each::<i64>(&self.project_id, __f),
        1 => ::cribble::layers::natural_each::<i64>(&self.no, __f),
        2 => ::cribble::layers::natural_each::<::core::option::Option<i64>>(&self.parent_no, __f),
        4 => ::cribble::layers::natural_each::<::std::vec::Vec<i64>>(&self.also_in, __f),
        5 => ::cribble::layers::natural_each::<crate::rows::Stay>(&self.stay, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::Members for crate::rows::Issue {
    type Guarding = ::cribble::guard::NeedsGuard<<crate::rows::Issue as ::cribble::Guarded>::By>;
    const PARTS: ::cribble::Parts = ::cribble::Parts::new("Issue", &[IssueFields::PROJECT_ID.named("project_id"), IssueFields::NO.named("no"), IssueFields::PARENT_NO.named("parent_no"), IssueFields::HASH.named("hash").with_policy(::cribble::PolicyWord::Restricted).with_nulls(::cribble::NullPlace::Last), IssueFields::ALSO_IN.named("also_in"), IssueFields::STAY.named("stay")], &[IssueFields::PROJECT.raw(), IssueFields::PARENT.raw(), IssueFields::OTHERS.raw(), IssueFields::AROUND.raw(), IssueFields::PARTS.raw()]).with_was(&["Ticket"]).with_revision(2);
  }
  #[automatically_derived]
  impl ::cribble::Entity for crate::rows::Issue {
    type Key = <Self::KeyPaths as ::cribble::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::PathTo<crate::rows::Issue, i64>, ::cribble::PathTo<crate::rows::Issue, i64>,);
    const KEY: Self::KeyPaths = (IssueFields::PROJECT_ID, IssueFields::NO,);
  }
  const _: () = ::cribble::Meta::check::<crate::rows::Issue>();
};
#[doc = "The constants of [`crate::rows::Stay`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum StayFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl StayFields {
    #[doc = "The path to `start`."]
    pub const START: ::cribble::PathTo<crate::rows::Stay, i64> = ::cribble::Path::new(0);
    #[doc = "The path to `end`."]
    pub const END: ::cribble::PathTo<crate::rows::Stay, i64> = ::cribble::Path::new(1);
  }
  #[automatically_derived]
  impl ::cribble::Row for crate::rows::Stay {
    type Of = crate::rows::Stay;
    fn cell(&self, __member: u16) -> ::cribble::Cell<'_> {
      match __member {
        0 => ::cribble::layers::natural::<i64>(self.start()),
        1 => ::cribble::layers::natural::<i64>(self.end()),
        _ => ::cribble::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::layers::natural_each::<i64>(self.start(), __f),
        1 => ::cribble::layers::natural_each::<i64>(self.end(), __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::Members for crate::rows::Stay {
    type Guarding = ::cribble::guard::Anywhere;
    const PARTS: ::cribble::Parts = ::cribble::Parts::new("Stay", &[StayFields::START.named("start"), StayFields::END.named("end")], &[]);
  }
  #[automatically_derived]
  impl ::cribble::Composite for crate::rows::Stay {
    type Ops = ::cribble::ops::Ordered;
  }
  #[automatically_derived]
  impl ::cribble::Ranged for crate::rows::Stay {
    type Point = ::cribble::layers::Core<i64>;
    const START: ::cribble::Path<Self, Self::Point> = StayFields::START;
    const END: ::cribble::Path<Self, Self::Point> = StayFields::END;
  }
  #[automatically_derived]
  impl ::cribble::Field for crate::rows::Stay {
    type Shape = ::cribble::Whole<crate::rows::Stay>;
    type How = ::cribble::layers::Here;
    type Packed = ::cribble::layers::Apart;
  }
  #[automatically_derived]
  impl<__B: ::core::alloc::Allocator> ::cribble::Field for ::cribble::layers::Boxed<crate::rows::Stay, __B> {
    type Shape = ::cribble::Whole<crate::rows::Stay>;
    type How = ::cribble::layers::Through<::cribble::layers::Here>;
    type Packed = ::cribble::layers::Apart;
  }
  const _: () = ::cribble::Meta::check::<crate::rows::Stay>();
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
    pub const TEXT: ::cribble::PathTo<crate::rows::Note, ::packvec::Utf8Bytes<A>> = ::cribble::Path::new(0);
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::Row for crate::rows::Note<A> {
    type Of = crate::rows::Note;
    fn cell(&self, __member: u16) -> ::cribble::Cell<'_> {
      match __member {
        0 => ::cribble::layers::natural::<::packvec::Utf8Bytes<A>>(&self.text),
        _ => ::cribble::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::layers::natural_each::<::packvec::Utf8Bytes<A>>(&self.text, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::Members for crate::rows::Note {
    type Guarding = ::cribble::guard::Anywhere;
    const PARTS: ::cribble::Parts = ::cribble::Parts::new("Note", &[NoteFields::TEXT.named("text")], &[]);
  }
  #[automatically_derived]
  impl ::cribble::Composite for crate::rows::Note {
    type Ops = ::cribble::ops::Opaque;
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator> ::cribble::Field for crate::rows::Note<A> {
    type Shape = ::cribble::Whole<crate::rows::Note>;
    type How = ::cribble::layers::Here;
    type Packed = ::cribble::layers::Apart;
  }
  #[automatically_derived]
  impl<A: ::core::alloc::Allocator, __B: ::core::alloc::Allocator> ::cribble::Field for ::cribble::layers::Boxed<crate::rows::Note<A>, __B> {
    type Shape = ::cribble::Whole<crate::rows::Note>;
    type How = ::cribble::layers::Through<::cribble::layers::Here>;
    type Packed = ::cribble::layers::Apart;
  }
  const _: () = ::cribble::Meta::check::<crate::rows::Note>();
};
