#[allow(deprecated)]
const _: () = {
  #[automatically_derived]
  impl ::core::convert::From<crate::rows::IssueOrderField> for ::cribble::__private::SortKey<crate::rows::Issue> {
    fn from(__by: crate::rows::IssueOrderField) -> Self {
      let _ = ::core::marker::PhantomData::<<crate::rows::Issue as ::cribble::__private::Entity>::Key>;
      match __by {
        crate::rows::IssueOrderField::ProjectId => IssueFields::PROJECT_ID.asc(),
        crate::rows::IssueOrderField::No => IssueFields::NO.asc(),
        crate::rows::IssueOrderField::ParentNo => IssueFields::PARENT_NO.asc(),
        crate::rows::IssueOrderField::ProjectName => IssueFields::PROJECT.then(ProjectFields::NAME).asc(),
        crate::rows::IssueOrderField::StayEnd => IssueFields::STAY.then(StayFields::END).asc(),
      }
    }
  }
};
#[allow(deprecated)]
const _: () = {
  #[automatically_derived]
  impl ::core::convert::From<crate::rows::IssueOrder> for ::cribble::__private::SortKey<crate::rows::Issue> {
    fn from(__by: crate::rows::IssueOrder) -> Self {
      let _ = ::core::marker::PhantomData::<<crate::rows::Issue as ::cribble::__private::Entity>::Key>;
      <::cribble::__private::SortKey<crate::rows::Issue> as ::core::convert::From<_>>::from(__by.field).sorted(__by.direction, __by.nulls)
    }
  }
};
#[doc = "The constants of [`crate::deep_rows::Owner`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum OwnerFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl OwnerFields {
    #[doc = "The path to `id`."]
    pub const ID: ::cribble::__private::PathTo<crate::deep_rows::Owner, i64> = ::cribble::__private::Path::new(0);
    #[doc = "The path to `name`."]
    pub const NAME: ::cribble::__private::PathTo<crate::deep_rows::Owner, ::std::string::String> = ::cribble::__private::Path::new(1);
  }
  #[automatically_derived]
  impl ::cribble::__private::Row for crate::deep_rows::Owner {
    type Of = crate::deep_rows::Owner;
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
  impl ::cribble::__private::Members for crate::deep_rows::Owner {
    type Guarding = ::cribble::__private::guard::Ready;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Owner", &[OwnerFields::ID.named("id"), OwnerFields::NAME.named("name").with_max(80)], &[]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Entity for crate::deep_rows::Owner {
    type Key = <Self::KeyPaths as ::cribble::__private::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::__private::PathTo<crate::deep_rows::Owner, i64>,);
    const KEY: Self::KeyPaths = (OwnerFields::ID,);
  }
  const _: () = ::cribble::__private::Meta::check::<crate::deep_rows::Owner>();
};
#[doc = "The constants of [`crate::deep_rows::Place`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum PlaceFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl PlaceFields {
    #[doc = "The path to `city`."]
    pub const CITY: ::cribble::__private::PathTo<crate::deep_rows::Place, ::std::string::String> = ::cribble::__private::Path::new(0);
    #[doc = "The path to `owner_id`."]
    pub const OWNER_ID: ::cribble::__private::PathTo<crate::deep_rows::Place, i64> = ::cribble::__private::Path::new(1);
    #[doc = "The relation `owner`, to `crate::deep_rows::Owner`."]
    pub const OWNER: ::cribble::__private::Link<crate::deep_rows::Place, crate::deep_rows::Owner, ::cribble::__private::One> = ::cribble::__private::layers::held(0, "owner", PlaceFields::OWNER_ID);
  }
  #[automatically_derived]
  impl ::cribble::__private::Row for crate::deep_rows::Place {
    type Of = crate::deep_rows::Place;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<::std::string::String>(&self.city),
        1 => ::cribble::__private::layers::natural::<i64>(&self.owner_id),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<::std::string::String>(&self.city, __f),
        1 => ::cribble::__private::layers::natural_each::<i64>(&self.owner_id, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::deep_rows::Place {
    type Guarding = ::cribble::__private::guard::Anywhere;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Place", &[PlaceFields::CITY.named("city").with_max(80), PlaceFields::OWNER_ID.named("owner_id")], &[PlaceFields::OWNER.raw()]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Composite for crate::deep_rows::Place {
    type Ops = ::cribble::__private::ops::Opaque;
  }
  #[automatically_derived]
  impl ::cribble::__private::Field for crate::deep_rows::Place {
    type Shape = ::cribble::__private::Whole<crate::deep_rows::Place>;
    type How = ::cribble::__private::layers::Here;
    type Packed = ::cribble::__private::layers::Apart;
  }
  #[automatically_derived]
  impl<__B: ::core::alloc::Allocator> ::cribble::__private::Field for ::cribble::__private::layers::Boxed<crate::deep_rows::Place, __B> {
    type Shape = ::cribble::__private::Whole<crate::deep_rows::Place>;
    type How = ::cribble::__private::layers::Through<::cribble::__private::layers::Here>;
    type Packed = ::cribble::__private::layers::Apart;
  }
  const _: () = ::cribble::__private::Meta::check::<crate::deep_rows::Place>();
};
#[doc = "The constants of [`crate::deep_rows::Team`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum TeamFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl TeamFields {
    #[doc = "The path to `id`."]
    pub const ID: ::cribble::__private::PathTo<crate::deep_rows::Team, i64> = ::cribble::__private::Path::new(0);
    #[doc = "The path to `owner_id`."]
    pub const OWNER_ID: ::cribble::__private::PathTo<crate::deep_rows::Team, i64> = ::cribble::__private::Path::new(1);
    #[doc = "The path to `place`."]
    pub const PLACE: ::cribble::__private::PathTo<crate::deep_rows::Team, crate::deep_rows::Place> = ::cribble::__private::Path::new(2);
    #[doc = "The relation `owner`, to `crate::deep_rows::Owner`."]
    pub const OWNER: ::cribble::__private::Link<crate::deep_rows::Team, crate::deep_rows::Owner, ::cribble::__private::One> = ::cribble::__private::layers::held(0, "owner", TeamFields::OWNER_ID);
  }
  #[automatically_derived]
  impl ::cribble::__private::Row for crate::deep_rows::Team {
    type Of = crate::deep_rows::Team;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<i64>(&self.id),
        1 => ::cribble::__private::layers::natural::<i64>(&self.owner_id),
        2 => ::cribble::__private::layers::natural::<crate::deep_rows::Place>(&self.place),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<i64>(&self.id, __f),
        1 => ::cribble::__private::layers::natural_each::<i64>(&self.owner_id, __f),
        2 => ::cribble::__private::layers::natural_each::<crate::deep_rows::Place>(&self.place, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::deep_rows::Team {
    type Guarding = ::cribble::__private::guard::Ready;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Team", &[TeamFields::ID.named("id"), TeamFields::OWNER_ID.named("owner_id"), TeamFields::PLACE.named("place")], &[TeamFields::OWNER.raw()]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Entity for crate::deep_rows::Team {
    type Key = <Self::KeyPaths as ::cribble::__private::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::__private::PathTo<crate::deep_rows::Team, i64>,);
    const KEY: Self::KeyPaths = (TeamFields::ID,);
  }
  const _: () = ::cribble::__private::Meta::check::<crate::deep_rows::Team>();
};
#[doc = "The constants of [`crate::deep_rows::Task`]: a path to each member, and each relation."]
#[derive(::core::clone::Clone, ::core::marker::Copy, ::core::fmt::Debug)]
pub enum TaskFields {}
#[allow(deprecated, long_running_const_eval, private_interfaces)]
const _: () = {
  impl TaskFields {
    #[doc = "The path to `id`."]
    pub const ID: ::cribble::__private::PathTo<crate::deep_rows::Task, i64> = ::cribble::__private::Path::new(0);
    #[doc = "The path to `team_id`."]
    pub const TEAM_ID: ::cribble::__private::PathTo<crate::deep_rows::Task, i64> = ::cribble::__private::Path::new(1);
    #[doc = "The path to `place`."]
    pub const PLACE: ::cribble::__private::PathTo<crate::deep_rows::Task, crate::deep_rows::Place> = ::cribble::__private::Path::new(2);
    #[doc = "The relation `team`, to `crate::deep_rows::Team`."]
    pub const TEAM: ::cribble::__private::Link<crate::deep_rows::Task, crate::deep_rows::Team, ::cribble::__private::One> = ::cribble::__private::layers::held(0, "team", TaskFields::TEAM_ID);
  }
  #[automatically_derived]
  impl ::cribble::__private::Row for crate::deep_rows::Task {
    type Of = crate::deep_rows::Task;
    fn cell(&self, __member: u16) -> ::cribble::__private::Cell<'_> {
      match __member {
        0 => ::cribble::__private::layers::natural::<i64>(&self.id),
        1 => ::cribble::__private::layers::natural::<i64>(&self.team_id),
        2 => ::cribble::__private::layers::natural::<crate::deep_rows::Place>(&self.place),
        _ => ::cribble::__private::Cell::Null,
      }
    }
    fn each(&self, __member: u16, __f: &mut dyn ::core::ops::FnMut(::cribble::__private::Cell<'_>) -> bool,) -> ::core::option::Option<bool> {
      match __member {
        0 => ::cribble::__private::layers::natural_each::<i64>(&self.id, __f),
        1 => ::cribble::__private::layers::natural_each::<i64>(&self.team_id, __f),
        2 => ::cribble::__private::layers::natural_each::<crate::deep_rows::Place>(&self.place, __f),
        _ => ::core::option::Option::None,
      }
    }
  }
  #[automatically_derived]
  impl ::cribble::__private::Members for crate::deep_rows::Task {
    type Guarding = ::cribble::__private::guard::Ready;
    const PARTS: ::cribble::__private::Parts = ::cribble::__private::Parts::new("Task", &[TaskFields::ID.named("id"), TaskFields::TEAM_ID.named("team_id"), TaskFields::PLACE.named("place")], &[TaskFields::TEAM.raw()]);
  }
  #[automatically_derived]
  impl ::cribble::__private::Entity for crate::deep_rows::Task {
    type Key = <Self::KeyPaths as ::cribble::__private::KeyPaths<Self>>::Value;
    type KeyPaths = (::cribble::__private::PathTo<crate::deep_rows::Task, i64>,);
    const KEY: Self::KeyPaths = (TaskFields::ID,);
  }
  const _: () = ::cribble::__private::Meta::check::<crate::deep_rows::Task>();
};
#[allow(deprecated)]
const _: () = {
  #[automatically_derived]
  impl ::core::convert::From<crate::deep_rows::TaskOrderField> for ::cribble::__private::SortKey<crate::deep_rows::Task> {
    fn from(__by: crate::deep_rows::TaskOrderField) -> Self {
      let _ = ::core::marker::PhantomData::<<crate::deep_rows::Task as ::cribble::__private::Entity>::Key>;
      match __by {
        crate::deep_rows::TaskOrderField::Id => TaskFields::ID.asc(),
        crate::deep_rows::TaskOrderField::TeamId => TaskFields::TEAM_ID.asc(),
        crate::deep_rows::TaskOrderField::TeamOwnerName => TaskFields::TEAM.then(TeamFields::OWNER.then(OwnerFields::NAME)).asc(),
        crate::deep_rows::TaskOrderField::TeamPlaceCity => TaskFields::TEAM.then(TeamFields::PLACE.then(PlaceFields::CITY)).asc(),
        crate::deep_rows::TaskOrderField::PlaceOwnerName => TaskFields::PLACE.then(PlaceFields::OWNER.then(OwnerFields::NAME)).asc(),
      }
    }
  }
};
#[allow(deprecated)]
const _: () = {
  #[automatically_derived]
  impl ::core::convert::From<crate::deep_rows::TaskOrder> for ::cribble::__private::SortKey<crate::deep_rows::Task> {
    fn from(__by: crate::deep_rows::TaskOrder) -> Self {
      let _ = ::core::marker::PhantomData::<<crate::deep_rows::Task as ::cribble::__private::Entity>::Key>;
      <::cribble::__private::SortKey<crate::deep_rows::Task> as ::core::convert::From<_>>::from(__by.field).sorted(__by.direction, __by.nulls)
    }
  }
};
