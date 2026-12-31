//! What each of the shipped inputs says: its fields, one after another.
use super::*;
use crate::input::{
  Each, EachOrNull, Equal, EqualOrNull, Flags, FlagsOrNull, Items, ItemsOrNull, Matching,
  MatchingOrNull, OrderedOrNull, Stretch, StretchOrNull, Textual, TextualOrNull, To,
};

/// Hands over one group of an input's fields.
macro_rules! part {
  (null $v:ident $r:ident) => {
    $r.is_null($v.is_null());
  };
  (differs $v:ident $r:ident) => {
    $r.differs_from($v.differs_from());
  };
  (equal $v:ident $r:ident) => {
    $r.eq($v.eq());
    $r.ne($v.ne());
    $r.is_in($v.is_in());
    $r.not_in($v.not_in());
  };
  (order $v:ident $r:ident) => {
    $r.lt($v.lt());
    $r.le($v.le());
    $r.gt($v.gt());
    $r.ge($v.ge());
  };
  (text $v:ident $r:ident) => {
    $r.starts_with($v.starts_with());
    $r.ends_with($v.ends_with());
    $r.contains($v.contains());
    $r.ascii_ci($v.ascii_ci());
  };
  (pattern $v:ident $r:ident) => {
    $r.matches($v.matches());
  };
  (bits $v:ident $r:ident) => {
    $r.has_all($v.has_all());
    $r.has_any($v.has_any());
    $r.has_none($v.has_none());
  };
  (stretch $v:ident $r:ident) => {
    $r.overlaps($v.overlaps());
    $r.encloses($v.encloses());
    $r.enclosed_by($v.enclosed_by());
  };
  (members $v:ident $r:ident) => {
    $r.has($v.has());
    $r.has_all($v.has_all());
    $r.has_any($v.has_any());
    $r.within_set($v.within_set());
  };
  (each $v:ident $r:ident) => {
    $r.any($v.any());
    $r.all($v.all());
    $r.none($v.none());
    $r.is_empty($v.is_empty());
    $r.count($v.count());
  };
}

/// The inputs of a member, each with its twin for one that can be null.
macro_rules! members {
  ($(
    $n:ident $twin:ident<$($p:ident),+ $(; $x:ident)?>
    [$($of:tt)*] $s:ty where [$($bound:tt)+];
    [$($null:ident)+] $($part:ident)+;
  )*) => { $(
    members!(@ $n<$($p),+ $(; $x)?> [$($of)*] $s, Never, [$($bound)+] $($part)+);
    members!(@ $twin<$($p),+ $(; $x)?> [$($of)* N: CanBeNull,] $s, N, [$($bound)+]
      $($null)+ $($part)+);
  )* };
  (@
    $n:ident<$($p:ident),+ $(; $x:ident)?>
    [$($of:tt)*] $s:ty, $null:ty, [$($bound:tt)+] $($part:ident)+
  ) => {
    impl<'t, $($of)* $($p: 't,)+ $($x: Allocator)?> Operators<'t, Path<R, $s, $null>>
      for $n<$($p,)+ $($x)?>
    where
      $($bound)+
    {
      fn read<A: Allocator + Clone>(&'t self, r: &mut Reader<'_, Path<R, $s, $null>, A>) {
        $(part!($part self r);)+
      }
    }
  };
}

members! {
  Equal EqualOrNull<T; B> [R, S,] S
    where [S: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>];
    [null differs] equal;
  Flags FlagsOrNull<T; B> [R, S,] S
    where [S: Borrows<T, Ops: HasEq + HasBits>];
    [null differs] equal bits;
  Matching MatchingOrNull<T; B> [R, S,] S
    where [S: Borrows<T, Ops: HasEq + HasOrd + HasText + HasRegex>];
    [null differs] equal order text pattern;
  Ordered OrderedOrNull<T; B> [R, S,] S
    where [S: Borrows<T, Ops: HasEq + HasOrd>];
    [null differs] equal order;
  Textual TextualOrNull<T; B> [R, S,] S
    where [S: Borrows<T, Ops: HasEq + HasOrd + HasText>];
    [null differs] equal order text;
  Stretch StretchOrNull<T> [R: Members, C,] Whole<C>
    where [C: Ranged<Point: Borrows<T>, Guarding: ReachedFrom<R::Guarding>>];
    [null] stretch;
  Each EachOrNull<F; B> [R: Members, S, O,] List<S, O>
    where [
      S: Shape<About: Members, Guarding: ReachedFrom<R::Guarding>>,
      F: Operators<'t, Path<S::About, S::Core, S::Null>>
    ];
    [null] each;
  Items ItemsOrNull<T, F; B> [R: Members, S, O,] List<S, O>
    where [
      S: Shape<
          Core: Shape<Borrowed<'t, T>: Compared<Operand = &'t T, Ops: HasEq>>,
          Guarding: ReachedFrom<R::Guarding>,
        >,
      F: Operators<'t, Path<S::About, S::Core, S::Null>>
    ];
    [null] members each;
}

impl<'t, R, T, F, B> Operators<'t, Link<R, T, Many>> for Each<F, B>
where
  T: Members,
  F: FilterInput<Of = T>,
  B: Allocator,
{
  fn read<A: Allocator + Clone>(&'t self, r: &mut Reader<'_, Link<R, T, Many>, A>) {
    part!(each self r);
  }
}

impl<'t, R, T, F> Operators<'t, Link<R, T, One>> for To<F>
where
  T: Members,
  F: FilterInput<Of = T>,
{
  fn read<A: Allocator + Clone>(&'t self, r: &mut Reader<'_, Link<R, T, One>, A>) {
    r.is(self.is());
    r.is_found(self.is_found())
  }
}

/// A box says what its inside says. Each input has its own: a composite's filter in a box is one
/// already, and a single one for whatever a box holds would be another.
macro_rules! boxed {
  ($($n:ident<$($p:ident),+ $(; $x:ident)?>)*) => { $(
    impl<'t, At, $($p,)+ $($x: Allocator,)? B: Allocator> Operators<'t, At>
      for Box<$n<$($p,)+ $($x)?>, B>
    where
      $n<$($p,)+ $($x)?>: Operators<'t, At>,
    {
      fn read<A: Allocator + Clone>(&'t self, r: &mut Reader<'_, At, A>) {
        <$n<$($p,)+ $($x)?> as Operators<'t, At>>::read(self, r)
      }
    }
  )* };
}

boxed! {
  Each<F; X> EachOrNull<F; X>
  Equal<T; X> EqualOrNull<T; X>
  Flags<T; X> FlagsOrNull<T; X>
  Items<T, F; X> ItemsOrNull<T, F; X>
  Matching<T; X> MatchingOrNull<T; X>
  Ordered<T; X> OrderedOrNull<T; X>
  Stretch<T> StretchOrNull<T>
  Textual<T; X> TextualOrNull<T; X>
  To<F>
}
