//! Rows of every type, what a condition says of one by its own three values, and what a plan says of
//! it, read by a slow reader. Neither knows anything of the other, nor of the code that they test.
use super::*;
use crate::{
  Cell, Entity, Filter, Gate, ListKind, RawLink, Row, Settings,
  filter::{Given, Said, some::some},
  fixture::{Dec, entities::*},
  meta::leaves,
  path::Hop,
  request::Request,
};
use std::{boxed::Box, collections::BTreeMap, format, string::String, vec};

/// A random condition, and what it is made of.
pub(crate) struct Case {
  pub(crate) raw: crate::filter::RawFilter,
  pub(crate) said: (Vec<Said>, Vec<Given>),
  pub(crate) bytes: usize,
}

impl Case {
  pub(crate) fn new(of: &'static Meta, dice: &mut Dice) -> Self {
    let raw: crate::filter::RawFilter = some(of, dice, 3);
    let (nodes, operands, bytes) = raw.clone().into_made().unwrap().into_parts();
    Self {
      raw,
      said: (nodes, operands),
      bytes,
    }
  }

  pub(crate) fn filter<E>(&self) -> Filter<E> {
    self.raw.clone().into()
  }

  /// Whether that row meets it, if it says so.
  pub(crate) fn says(&self, world: &World, of: &'static Meta, row: &dyn Row) -> Option<bool> {
    let last = self.said.0.len() - 1;
    world.says(&self.said, last, Some(of), Cell::Row(row), None)
  }
}

impl fmt::Debug for Case {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    self.raw.fmt(f)
  }
}

/// What the server's own code gets for that condition, its guard not given yet. `None`: too many
/// scopes stand inside each other.
pub(crate) fn trusted<E: Entity>(filter: Filter<E>) -> Option<Plan> {
  let gate = Gate::trusted(&Settings::new());
  match Plan::check(Request::from(filter).into_asked().unwrap(), &gate) {
    Ok((plan, _)) => Some(plan),
    Err(Rejection::Limit(limit)) if limit.which() == crate::Limit::Scopes => None,
    Err(why) => panic!("{why:?}"),
  }
}

/// The same plan, but that the one test of its filter is about a key of an order.
pub(crate) fn on_a_key(mut plan: Plan) -> Plan {
  let [Node::Test(test)] = &mut plan.filter.nodes[..] else {
    panic!("{plan:?}")
  };
  test.subject = Subject::Key(0);
  plan
}

/// How often a law is tried: more often where `TIMES` says so.
pub(crate) fn times() -> usize {
  let times = std::option_env!("TIMES").and_then(|n| n.parse().ok());
  times.unwrap_or(40)
}

/// The same test for every type that has rows here, one after the other.
macro_rules! every {
  ($f:ident($world:expr, $dice:expr, $seen:expr)) => {{
    $f::<Project>($world, $dice, 40, $seen);
    $f::<Issue>($world, $dice, 80, $seen);
    $f::<Desk>($world, $dice, 40, $seen);
    $f::<User>($world, $dice, 60, $seen);
    $f::<Sprint>($world, $dice, 10, $seen);
    $f::<Label>($world, $dice, 40, $seen);
    $f::<Note>($world, $dice, 40, $seen);
    $f::<Memo>($world, $dice, 40, $seen);
    $f::<Word>($world, $dice, 20, $seen);
    $f::<Badge>($world, $dice, 40, $seen)
  }};
}
pub(crate) use every;

/// Rows of every type, no two of one key.
pub(crate) struct World {
  rows: Vec<(&'static Meta, Box<dyn Row>)>,
  pub(crate) viewer: Viewer,
}

/// A value for a test, by its bytes alone.
fn passes(
  op: Op,
  v: ValueRef<'_>,
  folded: bool,
  ends: (Bound<ValueRef<'_>>, Bound<ValueRef<'_>>),
  operands: &[ValueRef<'_>],
) -> bool {
  let lowered;
  let v = match v {
    ValueRef::Text(v) if folded => {
      lowered = v.to_ascii_lowercase();
      ValueRef::Text(&lowered)
    }
    v => v,
  };
  match (op, v, operands) {
    (Op::In, v, of) => of.contains(&v),
    (Op::Range, v, _) => {
      let low = match ends.0 {
        Bound::Included(end) => v >= end,
        Bound::Excluded(end) => v > end,
        Bound::Unbounded => true,
      };
      let high = match ends.1 {
        Bound::Included(end) => v <= end,
        Bound::Excluded(end) => v < end,
        Bound::Unbounded => true,
      };
      low && high
    }
    (Op::Infix, ValueRef::Text(v), [ValueRef::Text(one)]) => v.contains(one),
    (Op::Suffix, ValueRef::Text(v), [ValueRef::Text(one)]) => v.ends_with(one),
    (Op::HasAll | Op::HasAny, ValueRef::Number(v), [ValueRef::Number(mask)]) => {
      let [v, mask] = [v, *mask].map(|n| Dec::read(&n).bits(200));
      let mut both = v.into_iter().zip(mask);
      match op {
        Op::HasAll => both.all(|(v, mask)| v || !mask),
        _ => both.any(|(v, mask)| v && mask),
      }
    }
    _ => panic!("{op} on {v:?}"),
  }
}

/// Two members that a relation compares: a null meets nothing, one inside a composite too.
fn meets(of: Option<&'static Meta>, a: Cell<'_>, b: Cell<'_>) -> bool {
  match (a, b) {
    (Cell::Value(a), Cell::Value(b)) => a == b,
    (Cell::Row(a), Cell::Row(b)) => (0..)
      .zip(of.unwrap().members())
      .all(|(n, m)| !m.derived().is_empty() || meets(m.inside(), a.cell(n), b.cell(n))),
    _ => false,
  }
}

pub(crate) fn inside(of: &'static Meta, at: Steps) -> Option<&'static Meta> {
  at.iter().try_fold(of, |of, hop| match hop {
    Hop::Member(n) => of.members()[usize::from(n)].inside(),
    Hop::Relation(n) => Some(of.relations()[usize::from(n)].far()),
  })
}

/// Whether something at the end of that way, which may pass a collection, is as `f` says.
fn some_at(
  of: Option<&'static Meta>,
  here: Cell<'_>,
  way: &[Hop],
  f: &mut dyn FnMut(Option<&'static Meta>, Cell<'_>) -> bool,
) -> bool {
  let ([Hop::Member(n), rest @ ..], Some(has)) = (way, of) else {
    return f(of, here);
  };
  let (m, Cell::Row(row)) = (&has.members()[usize::from(*n)], here) else {
    return false;
  };
  if matches!(m.list(), ListKind::No) {
    return some_at(m.inside(), row.cell(*n), rest, f);
  }
  let each = row.each(*n, &mut |one| some_at(m.inside(), one, rest, f));
  each == Some(true)
}

impl World {
  pub(crate) fn new(dice: &mut Dice, n: usize) -> Self {
    let mut me = Self {
      rows: vec![],
      viewer: Viewer { tenant: 1 },
    };
    me.add::<Project>(dice, n);
    me.add::<Issue>(dice, 3 * n);
    me.add::<Desk>(dice, n);
    me.add::<User>(dice, n);
    me.add::<Sprint>(dice, n);
    me.add::<Label>(dice, n);
    me.add::<Note>(dice, n);
    me.add::<Strange>(dice, n);
    me.add::<Memo>(dice, n);
    me.add::<Word>(dice, n);
    me.add::<Badge>(dice, n);
    me
  }

  /// Half of what is made is of the viewer's tenant, or nobody would see a thing.
  fn add<E: Entity + Held + Tenant>(&mut self, dice: &mut Dice, n: usize) {
    let of = Meta::of::<E>();
    let mut seen = BTreeMap::new();
    for mut row in dice.of::<E>(n) {
      if dice.roll(3) > 0 {
        row.put(self.viewer.tenant)
      }
      let sets = core::iter::once(of.key()).chain(of.unique().iter().copied());
      let names: Vec<_> = (0..)
        .zip(sets)
        .filter_map(|(i, set): (usize, _)| {
          let parts: Option<Vec<_>> = set
            .iter()
            .map(|at| match Cell::Row(&row).at(*at) {
              Cell::Null => None,
              Cell::Value(ValueRef::Number(n)) => Some(format!("{:?}", n.integer())),
              Cell::Value(ValueRef::Text(v)) => Some(format!("{v:?}")),
              Cell::Row(_) => Some(format!("{:?}", whole(Cell::Row(&row).at(*at), of, *at))),
              _ => panic!(),
            })
            .collect();
          parts.map(|parts| (i, parts))
        })
        .collect();
      if names.iter().all(|name| !seen.contains_key(name)) {
        seen.extend(names.into_iter().map(|name| (name, ())));
        self.rows.push((of, Box::new(row)))
      }
    }
  }

  pub(crate) fn of(&self, of: &'static Meta) -> impl Iterator<Item = &dyn Row> {
    let all = self.rows.iter().filter(move |(one, _)| *one == of);
    all.map(|(_, row)| &**row)
  }

  /// What a guard says of a row, by hand.
  pub(crate) fn sees(&self, of: &'static Meta, row: &dyn Row) -> bool {
    let is_mine = |cell: Cell<'_>| match cell {
      Cell::Value(ValueRef::Number(n)) => n.integer() == Some(self.viewer.tenant.into()),
      _ => false,
    };
    let at = |name: &str| {
      (0..)
        .zip(of.members())
        .find(|(_, m)| m.name() == name)
        .unwrap()
        .0
    };
    match of.name() {
      "Project" | "Issue" | "Desk" | "User" | "Sprint" => is_mine(row.cell(at("tenant"))),
      // a memo is seen with its project, whoever sees that
      "Memo" => self.of(Meta::of::<Project>()).any(|project| {
        let same = match (row.cell(at("project_id")), project.cell(0)) {
          (Cell::Value(a), Cell::Value(b)) => a == b,
          _ => false,
        };
        same && is_mine(project.cell(1))
      }),
      _ => {
        assert!(!of.is_guarded());
        true
      }
    }
  }

  /// The rows behind a relation that whoever asks may see.
  fn there<'a>(&'a self, of: &'static Meta, here: Cell<'a>, n: u16) -> Vec<&'a dyn Row> {
    let raw: &RawLink = &of.relations()[usize::from(n)];
    let far = raw.far();
    let holds = |holder: Cell<'_>, target: Cell<'_>| {
      let way: Vec<_> = raw.way().iter().collect();
      some_at(Some(raw.root()), holder, &way, &mut |of, one| {
        raw.pairs().iter().all(|p| {
          let of = if p.mine().is_empty() {
            of
          } else {
            of.and_then(|of| inside(of, p.mine()))
          };
          meets(of, one.at(p.mine()), target.at(p.its()))
        })
      })
    };
    let met = |row: &&dyn Row| {
      if raw.is_back() {
        holds(Cell::Row(*row), here)
      } else {
        holds(here, Cell::Row(*row))
      }
    };
    self
      .of(far)
      .filter(met)
      .filter(|row| self.sees(far, *row))
      .collect()
  }

  /// What stands at the end of a way, and whether a row on it is missing.
  fn stands<'a>(
    &'a self,
    of: Option<&'static Meta>,
    here: Cell<'a>,
    way: impl Iterator<Item = Hop>,
  ) -> (Option<&'static Meta>, Cell<'a>, bool) {
    let mut at = (of, here, false);
    for hop in way {
      let (of, here, missing) = at;
      let of = of.unwrap();
      at = match hop {
        Hop::Member(n) => {
          let m = &of.members()[usize::from(n)];
          let cell = match here {
            Cell::Row(row) => row.cell(n),
            _ => Cell::Null,
          };
          (m.inside(), cell, missing)
        }
        Hop::Relation(n) => {
          let rows = self.there(of, here, n);
          assert!(rows.len() < 2, "to one");
          let row = rows.first().map_or(Cell::Null, |row| Cell::Row(*row));
          (
            Some(of.relations()[usize::from(n)].far()),
            row,
            missing || rows.is_empty(),
          )
        }
      }
    }
    at
  }

  /// What the node at that place says, by three values.
  pub(crate) fn says(
    &self,
    f: &(Vec<Said>, Vec<Given>),
    at: usize,
    of: Option<&'static Meta>,
    here: Cell<'_>,
    many: Option<i128>,
  ) -> Option<bool> {
    let (mut children, mut end) = (vec![], at);
    while end > at - f.0[at].len() as usize {
      children.push(end - 1);
      end = end - 1 - f.0[end - 1].len() as usize
    }
    let mut children = children
      .into_iter()
      .map(|n| self.says(f, n, of, here, many));
    let both = |a, b| match (a, b) {
      (Some(false), _) | (_, Some(false)) => Some(false),
      (Some(true), Some(true)) => Some(true),
      _ => None,
    };
    let not = |v: Option<bool>| v.map(|v| !v);
    match f.0[at] {
      Said::All(_) => children.fold(Some(true), both),
      Said::Any(_) => not(children.map(not).fold(Some(true), both)),
      Said::Not(_) => not(children.next().unwrap()),
      Said::Test(t) => {
        let (whole, cell) = match t.on() {
          Subject::Member(way) => {
            let (of, cell, _) = self.stands(of, here, way.iter());
            (of, cell)
          }
          _ => (
            None,
            Cell::Value(ValueRef::Number(crate::Number::int(many.unwrap()))),
          ),
        };
        let given = &f.1[t.first() as usize..][..t.count() as usize];
        let holds = match (t.op(), cell) {
          (Op::Null, cell) => matches!(cell, Cell::Null),
          (Op::In, _) if given.is_empty() => false,
          (_, Cell::Null) => return None,
          (Op::In, Cell::Row(row)) => {
            let (mut given, mut found) = (given.iter(), false);
            while !given.as_slice().is_empty() {
              found |= same(whole.unwrap(), Some(row), &mut given)
            }
            found
          }
          (op, Cell::Value(v)) => {
            let of: Vec<_> = given
              .iter()
              .map(|v| match v {
                Given::Value(v) => v.get(),
                _ => panic!(),
              })
              .collect();
            let mut next = of.iter();
            let mut end = |edge: Bound<()>| edge.map(|()| *next.next().unwrap());
            let ends = (end(t.edges().0), end(t.edges().1));
            passes(op, v, t.folded(), ends, &of)
          }
          _ => panic!(),
        };
        Some(holds != t.negated())
      }
      Said::Wrong(_) => panic!("it is refused"),
      Said::Through(t) => {
        let way: Vec<_> = t.at().iter().collect();
        let (last, before) = way.split_last().unwrap();
        let (of, here, missing) = self.stands(of, here, before.iter().copied());
        if missing {
          return (t.by() == Quant::Found).then_some(false);
        }
        let of = of.unwrap();
        let says = |of, one: Cell<'_>, many| self.says(f, at - 1, of, one, many);
        match last {
          Hop::Member(n) => {
            let Cell::Row(row) = here else {
              return None;
            };
            let of = of.members()[usize::from(*n)].inside();
            let (mut many, mut met) = (0, 0);
            row.each(*n, &mut |one| {
              many += 1;
              met += i128::from(t.by() != Quant::Count && says(of, one, None) == Some(true));
              false
            })?;
            Some(match t.by() {
              Quant::Any => met > 0,
              Quant::All => met == many,
              Quant::Count => says(None, Cell::Null, Some(many)).unwrap(),
              _ => panic!(),
            })
          }
          Hop::Relation(n) => {
            let far = Some(of.relations()[usize::from(*n)].far());
            let rows = self.there(of, here, *n);
            let met = |row: &&dyn Row| says(far, Cell::Row(*row), None) == Some(true);
            match t.by() {
              Quant::Is => says(far, Cell::Row(*rows.first()?), None),
              Quant::Found => Some(!rows.is_empty()),
              Quant::Any => Some(rows.iter().any(met)),
              Quant::All => Some(rows.iter().all(met)),
              Quant::Count => says(None, Cell::Null, Some(rows.len() as i128)),
            }
          }
        }
      }
    }
  }

  /// Whether the node at that place holds, as a plan has it. A guard's own rows are taken as they
  /// are.
  pub(crate) fn holds(
    &self,
    plan: &Plan,
    tree: &Tree,
    at: usize,
    here: Cell<'_>,
    guarded: bool,
  ) -> bool {
    let nodes = tree.nodes();
    let holds = |at: usize, here: Cell<'_>| self.holds(plan, tree, at, here, guarded);
    let mut children = vec![];
    let mut next = at + 1;
    while next < at + 1 + nodes[at].len() as usize {
      children.push(next);
      next += 1 + nodes[next].len() as usize
    }
    assert_eq!(next, at + 1 + nodes[at].len() as usize);
    let many = |n: usize| Cell::Value(ValueRef::Number(crate::Number::int(n as i128)));
    match &nodes[at] {
      Node::Always => true,
      Node::Never => false,
      Node::And(_) => {
        assert!(children.len() > 1);
        children.iter().all(|at| holds(*at, here))
      }
      Node::Or(_) => {
        assert!(children.len() > 1);
        children.iter().any(|at| holds(*at, here))
      }
      Node::Test(t) => {
        let cell = match t.subject() {
          Subject::Member(at) => here.at(at),
          Subject::Count => here,
          _ => panic!(),
        };
        match (t.op(), cell) {
          (Op::Null, cell) => matches!(cell, Cell::Null) != t.is_negated(),
          (_, Cell::Null) => false,
          (op, Cell::Value(v)) => {
            let of: Vec<_> = tree.operands(t).collect();
            assert!(!of.is_empty(), "{t:?} in {tree:#?}");
            passes(op, v, t.is_folded(), tree.ends(t), &of) != t.is_negated()
          }
          _ => panic!(),
        }
      }
      Node::Keys(k) => {
        let cells: Vec<_> = tree.members(k).iter().map(|at| here.at(*at)).collect();
        assert!(cells.len() > 1);
        let values: Option<Vec<_>> = cells
          .iter()
          .map(|cell| match cell {
            Cell::Value(v) => Some(*v),
            _ => None,
          })
          .collect();
        values.is_some_and(|values| {
          let has = tree.keys(k).any(|key| key.eq(values.iter().copied()));
          has != k.is_negated()
        })
      }
      Node::Each(e) => {
        assert_eq!(children.len(), 1);
        let (mut n, mut met) = (0, 0);
        let there = here.each(e.at(), &mut |one| {
          n += 1;
          met += usize::from(e.by() != Quant::Count && holds(at + 1, one));
          false
        });
        there.is_some()
          && e.is_negated()
            != match e.by() {
              Quant::Any => met > 0,
              Quant::All => met == n,
              Quant::Count => holds(at + 1, many(n)),
              _ => panic!(),
            }
      }
      Node::Related(r) => {
        assert_eq!(children.len(), 1);
        let reach = &plan.links()[usize::from(r.link())];
        let far = reach.far();
        let (near, there) = reach.sides();
        let on =
          |side: crate::reach::Side, row: Cell<'_>, f: &mut dyn FnMut(Cell<'_>) -> bool| match side
            .list()
          {
            Some(list) => row.each(list, &mut |one| f(one)) == Some(true),
            None => f(row),
          };
        let met = |row: &&dyn Row| {
          on(near, here, &mut |a| {
            on(there, Cell::Row(*row), &mut |b| {
              near.below().zip(there.below()).all(|(mine, its)| {
                let whole =
                  crate::reach::member(far, there.list().unwrap_or(Steps::NONE).then(its));
                meets(whole.and_then(|m| m.inside()), a.at(mine), b.at(its))
              })
            })
          })
        };
        let sees = |row: &&dyn Row| {
          !guarded
            || match plan.guards().of(far).unwrap() {
              Guard::None => true,
              Guard::Waived(_) => true,
              Guard::By(guard) => self.holds(plan, guard, 0, Cell::Row(*row), false),
            }
        };
        let rows: Vec<_> = self.of(far).filter(met).filter(sees).collect();
        let met = |row: &&dyn Row| holds(at + 1, Cell::Row(*row));
        match r.by() {
          Quant::Is => {
            assert!(!r.is_negated() && rows.len() < 2);
            rows.iter().any(met)
          }
          Quant::Found => !rows.is_empty() != r.is_negated(),
          Quant::Any => rows.iter().any(met) != r.is_negated(),
          Quant::All => rows.iter().all(met) != r.is_negated(),
          Quant::Count => holds(at + 1, many(rows.len())) != r.is_negated(),
        }
      }
    }
  }
}

/// A composite's parts, as a name for them.
fn whole(cell: Cell<'_>, of: &'static Meta, at: Steps) -> Vec<String> {
  let of = inside(of, at).unwrap();
  let mut all = vec![];
  leaves(of, Steps::NONE, &mut |at, _| {
    let cell = cell.at(at);
    all.push(match cell {
      Cell::Value(ValueRef::Number(n)) => format!("{:?}", n.integer()),
      Cell::Value(ValueRef::Text(v)) => format!("{v:?}"),
      _ => String::from("-"),
    });
    matches!(cell, Cell::Row(_))
  });
  all
}

/// Whether a composite is the one whose members come next.
fn same(
  of: &'static Meta,
  row: Option<&dyn Row>,
  given: &mut core::slice::Iter<'_, Given>,
) -> bool {
  let mut all = row.is_some();
  for (n, m) in (0..)
    .zip(of.members())
    .filter(|(_, m)| m.derived().is_empty())
  {
    let cell = row.map_or(Cell::Null, |row| row.cell(n));
    all &= match (given.next().unwrap(), cell) {
      (Given::Value(a), Cell::Value(b)) => a.get() == b,
      (Given::Null, Cell::Null) => true,
      (Given::Inside, Cell::Row(row)) => same(m.inside().unwrap(), Some(row), given),
      (Given::Inside, _) => same(m.inside().unwrap(), None, given),
      _ => false,
    }
  }
  all
}

pub(crate) trait Tenant {
  fn put(&mut self, tenant: i64);
}

macro_rules! tenants {
  ($($T:ident)*; $($O:ident)*) => {
    $(impl Tenant for $T { fn put(&mut self, tenant: i64) { self.tenant = tenant } })*
    $(impl Tenant for $O { fn put(&mut self, _: i64) {} })*
  };
}

tenants!(Project Issue Desk User Sprint; Label Note Strange Memo Word Badge);
