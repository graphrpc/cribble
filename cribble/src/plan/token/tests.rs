use super::*;
use crate::{
  Blob, Cell, Entity, Holds, Length, Limits, Link, Members, NullOrder, One, Parts, Path, Row,
  Scalar,
  fixture::{
    Dec, ONE_OF_EACH, Rng,
    entities::{Dice, keyed},
    n,
  },
  guard::Ready,
  kind, ops, pair,
  path::{Far, Maybe, Never},
  plan::orders::*,
};
use core::iter;
use std::{collections::BTreeMap, format, string::String, vec};

/// An instant, in nanoseconds.
pub(crate) struct When;

impl Scalar for When {
  type Value = Nanos;
  type Kind = kind::Time;
  type Ops = ops::Ordered;

  fn lower(v: &Nanos) -> Nanos {
    *v
  }
}

/// Sixteen bytes that name a row.
pub(crate) struct Id;

impl Scalar for Id {
  type Value = [u8; 16];
  type Kind = kind::Bytes;
  type Ops = ops::Ordered;
  const LENGTH: Length = Length::exactly(16);

  fn lower(v: &[u8; 16]) -> &[u8] {
    v
  }
}

/// Numbers of types that say what they hold: `I` and `U` an integer of so many bits, `D` a decimal of
/// so many digits, and `X` nothing.
pub(crate) struct Num<const FORM: char, const SIZE: u32, const SCALE: u16>;

impl<const FORM: char, const SIZE: u32, const SCALE: u16> Scalar for Num<FORM, SIZE, SCALE> {
  type Value = NumberBuf;
  type Kind = kind::Number;
  type Ops = ops::Ordered;
  const HOLDS: Holds = match FORM {
    'I' => Holds::signed(SIZE),
    'U' => Holds::unsigned(SIZE),
    'D' => Holds::decimal(SIZE, SCALE),
    _ => Holds::UNSTATED,
  };

  fn lower(v: &NumberBuf) -> Number<'_> {
    v.as_number()
  }
}

/// Two entities, as they were at some revision of each.
macro_rules! revised {
  ($($at:ident $issue:literal $project:literal;)*) => { $(mod $at {
    use super::*;

    described!(Issue: Ready {
      0 ID id: Id, Never;
      1 PROJECT_ID project_id: i64, Never;
      2 OPENED opened: When, Never;
    } [Issue::PROJECT] with_revision($issue));

    keyed!(Issue, [u8; 16], (ID: Id));

    impl Issue {
      const PROJECT: Link<Issue, Project, One> =
        Link::reference(0, "project", &[pair(Issue::PROJECT_ID, Project::ID)]);
      pub(super) const PROJECT_NAME: Path<Issue, String, Far> =
        Issue::PROJECT.then(Project::NAME);
    }

    described!(Project: Ready {
      0 ID id: i64, Never;
      1 NAME name: String, Never;
    } [] with_revision($project));

    keyed!(Project, i64, (ID: i64));
  })* };
}

revised! {
  first 2 1;
  issue_revised 3 1;
  project_revised 2 2;
}

described!(Every: Ready {
  0 ID id: i64, Never;
  1 YES yes: bool, Maybe;
  2 HEIGHT height: f64, Maybe;
  3 PRICE price: Num<'D', 90, 40>, Maybe;
  4 AT at: When, Maybe;
  5 NAME name: String, Maybe;
  6 RAW raw: Blob, Maybe;
  7 LOOSE loose: Num<'X', 0, 0>, Maybe;
} []);

keyed!(Every, i64, (ID: i64));

/// What an order is, for whoever makes its tokens.
struct Asked {
  of: &'static Meta,
  order: Order,
  links: Vec<Reach>,
}

impl Asked {
  fn new<E: Entity>(asked: impl IntoIterator<Item = crate::SortKey<E>>) -> Self {
    let (order, links) = resolve(asked, NullOrder::Smallest).unwrap();
    Self {
      of: Meta::of::<E>(),
      order,
      links,
    }
  }

  fn form(&self) -> Form<'_> {
    self.form_of(u32::MAX)
  }

  fn form_of(&self, limit: u32) -> Form<'_> {
    Form::new(self.of, &self.order, &self.links, limit)
  }

  /// The text of a body with these bytes for its values.
  fn text(&self, values: &[u8]) -> String {
    letters(&[&[VERSION][..], &self.form().print, values].concat())
  }

  /// The tokens' own bytes, beneath the fingerprint.
  fn under(&self) -> Vec<u8> {
    let mut all = vec![];
    under(self.of, &self.order, &self.links, &mut |bytes| {
      all.extend_from_slice(bytes)
    });
    all
  }
}

// ---- the second way to every byte
/// base64url without padding, bit by bit.
fn letters(bytes: &[u8]) -> String {
  let bits = bytes
    .iter()
    .flat_map(|b| (0..8).rev().map(move |i| b >> i & 1));
  let bits: Vec<_> = bits.collect();
  let letter = |six: &[u8]| {
    let six = six.iter().chain(iter::repeat(&0)).take(6);
    char::from(LETTERS[usize::from(six.fold(0, |all, bit| 2 * all + bit))])
  };
  bits.chunks(6).map(letter).collect()
}

/// The bytes that a text has.
fn bytes(text: &str) -> Vec<u8> {
  let mut out = vec![0; bytes_in(text).unwrap()];
  read_out(text, &mut out);
  assert_eq!(letters(&out), text);
  out
}

/// A length, seven bits at a time.
fn length(n: usize) -> Vec<u8> {
  let next = |n: &usize| (*n > 0x7f).then_some(*n >> 7);
  let mut parts: Vec<_> = iter::successors(Some(n), next)
    .map(|n| n as u8 | 0x80)
    .collect();
  *parts.last_mut().unwrap() &= 0x7f;
  parts
}

/// The fewest bytes that say an integer and its sign.
fn whole(d: &Dec) -> Vec<u8> {
  let mut le = Dec {
    scale: 0,
    ..d.clone()
  }
  .le(400);
  let fill = if d.negative { 0xff } else { 0 };
  while le.pop_if(|top| *top == fill).is_some() {}
  let top = le.last().map_or(fill, |top| *top);
  if d.negative != (top >= 0x80) {
    le.push(fill)
  }
  if d.negative && le.is_empty() {
    le.push(fill)
  }
  le.reverse();
  le
}

/// A value as a token has it, by decimal digits.
fn spelled(v: Option<ValueRef<'_>>) -> Vec<u8> {
  let long = |tag: &[u8], bytes: &[u8]| [tag, &length(bytes.len()), bytes].concat();
  match v {
    None => vec![0],
    Some(ValueRef::Bool(v)) => vec![1, v.into()],
    Some(ValueRef::Float(v)) if v.is_nan() => vec![2, 0x7f, 0xf8, 0, 0, 0, 0, 0, 0],
    Some(ValueRef::Float(0.0)) => vec![2, 0, 0, 0, 0, 0, 0, 0, 0],
    Some(ValueRef::Float(v)) => [&[2][..], &v.to_be_bytes()].concat(),
    Some(ValueRef::Number(v)) => {
      let mut d = Dec::read(&v);
      while d.scale > 0 && d.digits.last().is_none_or(|digit| *digit == 0) {
        d.digits.pop();
        d.scale -= 1
      }
      long(&[&[3][..], &length(d.scale)].concat(), &whole(&d))
    }
    Some(ValueRef::Time(v)) => long(&[4], &whole(&Dec::new(&format!("{}", v.get())))),
    Some(ValueRef::Text(v)) => long(&[5], v.as_bytes()),
    Some(ValueRef::Bytes(v)) => long(&[6], v),
  }
}

// ---- the bytes
const ID: ValueRef<'_> = ValueRef::Bytes(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);

/// Tokens are kept by clients: what one was is what one is.
#[test]
fn the_bytes_stay_as_they_are() {
  let opened = [first::Issue::OPENED.desc()];
  let asked = Asked::new(opened);
  let under = [
    &b"\x05Issue\x02"[..],
    b"\x01\x00\x06opened\x01\x04\x00",
    b"\x01\x00\x02id\x01\x06\x00",
  ];
  assert_eq!(asked.under(), under.concat());
  let row = [
    Some(ValueRef::Time(Nanos::new(1_766_448_000_000_000_000))),
    Some(ID),
  ];
  let token = asked.form().write(row).unwrap();
  assert_eq!(token, "AcWK_fqFam4JBAgYg68Y0jMAAAYQAAECAwQFBgcICQoLDA0ODw");
  let body = [
    &b"\x01\xc5\x8a\xfd\xfa\x85\x6a\x6e\x09"[..],
    b"\x04\x08\x18\x83\xaf\x18\xd2\x33\x00\x00",
    b"\x06\x10\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f",
  ];
  assert_eq!(bytes(&token), body.concat());
  assert!(
    asked
      .form()
      .read(&token, &Limits::caps())
      .unwrap()
      .values()
      .eq(row)
  );
  // a reference goes in with the entity to which it leads
  let asked = Asked::new([first::Issue::PROJECT_NAME.asc()]);
  let under = [
    &b"\x05Issue\x02"[..],
    b"\x02\x01\x07project\x07Project\x01\x00\x04name\x00\x05\x01",
    b"\x01\x00\x02id\x00\x06\x00",
  ];
  assert_eq!(asked.under(), under.concat());
  let row = [Some(ValueRef::Text("web")), Some(ID)];
  let token = asked.form().write(row).unwrap();
  assert_eq!(token, "AUg6_vU5lry6BQN3ZWIGEAABAgMEBQYHCAkKCwwNDg8");
  assert_eq!(bytes(&token)[..9], *b"\x01\x48\x3a\xfe\xf5\x39\x96\xbc\xba");
  assert!(
    asked
      .form()
      .read(&token, &Limits::caps())
      .unwrap()
      .values()
      .eq(row)
  );
}

/// Each value has one form, however it was kept.
#[test]
fn equal_values_have_equal_bytes() {
  let nan = f64::from_bits(0xfff0_0000_0000_0001);
  for (at, v, want) in [
    (Every::YES.at(), ValueRef::Bool(true), &b"\x01\x01"[..]),
    (Every::YES.at(), ValueRef::Bool(false), b"\x01\x00"),
    (
      Every::HEIGHT.at(),
      ValueRef::Float(1.5),
      b"\x02\x3f\xf8\0\0\0\0\0\0",
    ),
    (
      Every::HEIGHT.at(),
      ValueRef::Float(-0.0),
      b"\x02\0\0\0\0\0\0\0\0",
    ),
    (
      Every::HEIGHT.at(),
      ValueRef::Float(0.0),
      b"\x02\0\0\0\0\0\0\0\0",
    ),
    (
      Every::HEIGHT.at(),
      ValueRef::Float(f64::NAN),
      b"\x02\x7f\xf8\0\0\0\0\0\0",
    ),
    (
      Every::HEIGHT.at(),
      ValueRef::Float(nan),
      b"\x02\x7f\xf8\0\0\0\0\0\0",
    ),
    (
      Every::PRICE.at(),
      n(6_425_050_000_000, 8),
      b"\x03\x01\x03\x09\xcd\xc9",
    ),
    (
      Every::PRICE.at(),
      n(642_505, 1),
      b"\x03\x01\x03\x09\xcd\xc9",
    ),
    (Every::PRICE.at(), n(-1, 0), b"\x03\x00\x01\xff"),
    (Every::PRICE.at(), n(128, 0), b"\x03\x00\x02\x00\x80"),
    (Every::PRICE.at(), n(-128, 0), b"\x03\x00\x01\x80"),
    (Every::PRICE.at(), n(0, 0), b"\x03\x00\x00"),
    (Every::PRICE.at(), n(0, 2), b"\x03\x00\x00"),
    (Every::PRICE.at(), n(3, 300), b"\x03\xac\x02\x01\x03"),
    (Every::AT.at(), ValueRef::Time(Nanos::new(0)), b"\x04\x00"),
    (
      Every::AT.at(),
      ValueRef::Time(Nanos::new(-10)),
      b"\x04\x01\xf6",
    ),
    (Every::NAME.at(), ValueRef::Text(""), b"\x05\x00"),
    (Every::NAME.at(), ValueRef::Text("é"), b"\x05\x02\xc3\xa9"),
    (Every::RAW.at(), ValueRef::Bytes(b"\xff"), b"\x06\x01\xff"),
  ] {
    let key = Path::<Every, i64>::over(at);
    let asked = Asked::new([key.asc()]);
    for (v, want) in [(Some(v), want), (None, b"\x00")] {
      let row = [v, Some(n(7, 0))];
      let token = asked.form().write(row).unwrap();
      let id = b"\x03\x00\x01\x07";
      assert_eq!(bytes(&token)[HEAD..], [want, id].concat(), "{v:?}");
      assert!(
        asked
          .form()
          .read(&token, &Limits::caps())
          .unwrap()
          .values()
          .eq(row),
        "{v:?}"
      )
    }
  }
}

/// A number, a text or a run of bytes of any length and any width.
fn some(kind: KindName, rng: &mut Rng, keep: &mut Vec<u8>) -> Option<Operand> {
  let long = [0, 1, 126, 127, 128, 300][rng.below(6) as usize] + rng.below(3) as usize;
  let v = match kind {
    _ if rng.below(8) == 0 => return None,
    KindName::Bool => ValueRef::Bool(rng.below(2) == 0),
    KindName::Float => ValueRef::Float(match rng.below(4) {
      0 => [f64::NAN, -0.0, f64::MIN_POSITIVE / 2.0, f64::INFINITY][rng.below(4) as usize],
      _ => f64::from_bits(rng.next()),
    }),
    KindName::Number => {
      let d = rng.dec(90, 41).text();
      let v = NumberBuf::parse(&d, u32::MAX).unwrap();
      return Some(Operand::Number(v));
    }
    KindName::Time => {
      let bits = i128::from(rng.next()) << 64 | i128::from(rng.next());
      ValueRef::Time(Nanos::new(bits >> rng.below(128)))
    }
    KindName::Text => {
      let text: String =
        iter::repeat_n(['a', 'é', '\u{10FFFF}'][rng.below(3) as usize], long).collect();
      return Some(Operand::keep(ValueRef::Text(&text), &Global).unwrap());
    }
    KindName::Bytes => {
      *keep = (0..long).map(|_| rng.next() as u8).collect();
      ValueRef::Bytes(keep)
    }
  };
  Some(Operand::keep(v, &Global).unwrap())
}

/// A row of [`Every`], and the order that has all of it.
fn every(rng: &mut Rng) -> (Asked, Position) {
  let all = [
    Every::YES.at(),
    Every::HEIGHT.at(),
    Every::PRICE.at(),
    Every::AT.at(),
    Every::NAME.at(),
    Every::RAW.at(),
    Every::LOOSE.at(),
  ];
  let from = rng.below(7) as usize;
  let few = all
    .iter()
    .cycle()
    .skip(from)
    .take(1 + rng.below(3) as usize);
  let asked = Asked::new(few.map(|at| Path::<Every, i64>::over(*at).asc()));
  let kinds = asked
    .order
    .keys()
    .iter()
    .map(|key| key.meta().kind().unwrap());
  let mut values: Vec<_> = kinds.map(|kind| some(kind, rng, &mut vec![])).collect();
  let id = values.last_mut().unwrap();
  *id = Some(Operand::keep(n(i128::from(rng.next() as i64), 0), &Global).unwrap());
  (asked, Position { values })
}

/// The bytes are those of a second writer, and what is read back is written so again.
#[test]
fn a_token_says_a_place_and_nothing_else() {
  let there = |form: &Form<'_>, row: &[Option<ValueRef<'_>>], say: &dyn fmt::Debug| {
    let token = form.write(row.iter().copied()).unwrap();
    let want: Vec<_> = row.iter().flat_map(|v| spelled(*v)).collect();
    assert_eq!(bytes(&token)[HEAD..], want, "{say:?}");
    let place = form.read(&token, &Limits::caps()).unwrap();
    assert!(place.values().eq(row.iter().copied()), "{say:?}");
    let place: Vec<_> = place.values().collect();
    assert_eq!(form.write(place).unwrap(), token, "{say:?}")
  };
  cases(5, |rows, case, _| {
    let form = Form::new(case.of, &case.order, &case.links, u32::MAX);
    for row in case.rows(rows) {
      there(&form, &row, case)
    }
  });
  let mut rng = Rng(5);
  for _ in 0..50 * times() {
    let (asked, place) = every(&mut rng);
    let row: Vec<_> = place.values().collect();
    there(&asked.form(), &row, &asked.order)
  }
}

/// A token with something wrong in it, or by chance with nothing.
fn damaged(token: &str, rng: &mut Rng) -> String {
  let mut text: Vec<char> = token.chars().collect();
  let mut body = bytes(token);
  let (at, by) = (rng.below(body.len() as u64) as usize, rng.next() as u8);
  match rng.below(8) {
    0 => body[at] ^= 1 << (by % 8),
    1 => body[at] = by,
    2 => body.insert(at, by),
    3 => drop(body.remove(at)),
    4 => body.truncate(at),
    5 => body.push(by),
    6 => {
      let at = rng.below(text.len() as u64) as usize;
      text[at] = ['A', '=', '+', 'é', '\0', '_'][usize::from(by) % 6];
      return text.into_iter().collect();
    }
    _ => {
      text.truncate(rng.below(text.len() as u64) as usize);
      return text.into_iter().collect();
    }
  }
  letters(&body)
}

/// Whatever a client sends back is refused, or is the one spelling of a place.
#[test]
fn a_damaged_token_is_refused_or_is_one_of_another_place() {
  let mut told = BTreeMap::new();
  let mut read = |form: &Form<'_>, token: &str, rng: &mut Rng| {
    for _ in 0..5 {
      let text = damaged(token, rng);
      let why = match form.read(&text, &Limits::caps()) {
        Ok(place) => {
          let row: Vec<_> = place.values().collect();
          assert_eq!(form.write(row).unwrap(), text);
          "none".into()
        }
        Err(Rejection::Token(why)) => format!("{why:?}"),
        Err(why) => panic!("{why}"),
      };
      *told.entry(why).or_insert(0) += 1
    }
  };
  let mut rng = Rng(3);
  cases(13, |rows, case, _| {
    let form = Form::new(case.of, &case.order, &case.links, u32::MAX);
    for row in case.rows(rows) {
      let token = form.write(row).unwrap();
      read(&form, &token, &mut rng)
    }
  });
  for _ in 0..50 * times() {
    let (asked, place) = every(&mut rng);
    let row: Vec<_> = place.values().collect();
    let token = asked.form().write(row).unwrap();
    read(&asked.form(), &token, &mut rng)
  }
  let all = [
    "Cut",
    "Kind",
    "Null",
    "OtherOrder",
    "Spelling",
    "Text",
    "Trailing",
    "Version",
    "none",
  ];
  assert!(told.keys().eq(all), "{told:?}");
  assert!(told.values().all(|n| *n > 20), "{told:?}");
}

/// What is wrong is said by name, and the first of several.
#[test]
fn each_fault_has_a_name() {
  use TokenFault::*;
  let why = |asked: &Asked, text: &str| match asked.form().read(text, &Limits::caps()) {
    Err(Rejection::Token(why)) => why,
    other => panic!("{other:?}"),
  };
  let asked = Asked::new::<Every>([]);
  for (text, fault) in [
    ("AQ==", Text),
    ("AR", Text),
    ("AQE/", Text),
    ("AQE+", Text),
    ("AQEé", Text),
    ("A", Text),
    ("", Cut),
    ("AQ", Cut),
    ("Ag", Version),
    ("AA", Version),
    // eight bytes of another fingerprint, and less than that
    ("AQAAAAAAAAAA", OtherOrder),
    ("AQAAAAAAAAA", Cut),
  ] {
    assert_eq!(why(&asked, text), fault, "{text}")
  }
  // of one key, a number that is never null
  for (values, fault) in [
    (&[][..], Cut),
    (&[0], Null),
    (&[5, 1, 65], Kind),
    (&[7], Kind),
    (&[3], Cut),
    (&[3, 0], Cut),
    (&[3, 0, 9, 1], Cut),
    (&[3, 0, 1, 5, 0], Trailing),
    // zero, 5 and 1 in other forms
    (&[3, 0, 1, 0], Spelling),
    (&[3, 0, 2, 0, 5], Spelling),
    (&[3, 1, 1, 10], Spelling),
    (&[3, 5, 0], Spelling),
    // a length of a byte too many, of one that is not there yet, and of more than 32 bits
    (&[3, 0, 0x81, 0, 5], Spelling),
    (&[3, 0x80], Cut),
    (&[3, 0, 0xff, 0xff, 0xff, 0xff, 0x0f], Cut),
    (&[3, 0, 0xff, 0xff, 0xff, 0xff, 0x1f], Spelling),
    (&[3, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0], Spelling),
    // a scale of 65,536
    (&[3, 0x80, 0x80, 4, 1, 5], Spelling),
  ] {
    assert_eq!(why(&asked, &asked.text(values)), fault, "{values:?}")
  }
  let seventeen = [&[4, 17, 1][..], &[0; 16]].concat();
  for (at, values, fault) in [
    (Every::YES.at(), &[1][..], Cut),
    (Every::YES.at(), &[1, 2], Spelling),
    (Every::HEIGHT.at(), &[2, 0x3f, 0xf8, 0, 0, 0, 0, 0], Cut),
    // -0.0, and another NaN
    (
      Every::HEIGHT.at(),
      &[2, 0x80, 0, 0, 0, 0, 0, 0, 0],
      Spelling,
    ),
    (
      Every::HEIGHT.at(),
      &[2, 0xff, 0xf8, 0, 0, 0, 0, 0, 0],
      Spelling,
    ),
    (Every::AT.at(), &seventeen, Spelling),
    (Every::AT.at(), &[4, 1, 0], Spelling),
    (Every::NAME.at(), &[5, 1, 0xff], Spelling),
    (Every::NAME.at(), &[6, 1, 65], Kind),
    (Every::RAW.at(), &[6, 2, 65], Cut),
  ] {
    let asked = Asked::new([Path::<Every, i64>::over(at).asc()]);
    assert_eq!(why(&asked, &asked.text(values)), fault, "{values:?}")
  }
}

/// A token belongs to an entity and an order, with all that they mean.
#[test]
fn another_orders_token_is_refused() {
  let name = first::Issue::PROJECT_NAME;
  let opened = first::Issue::OPENED;
  let all = [
    Asked::new([opened.desc()]),
    Asked::new([opened.asc()]),
    Asked::new([opened.asc(), first::Issue::ID.desc()]),
    Asked::new::<first::Issue>([]),
    Asked::new([name.asc()]),
    Asked::new([name.asc().nulls_last()]),
    Asked::new([name.asc(), opened.asc()]),
    Asked::new([issue_revised::Issue::OPENED.desc()]),
    Asked::new([issue_revised::Issue::PROJECT_NAME.asc()]),
    // the row beyond the reference is of an entity whose members mean something else now
    Asked::new([project_revised::Issue::PROJECT_NAME.asc()]),
    Asked::new::<Every>([]),
  ];
  let row = |asked: &Asked| {
    let kinds = asked.order.keys().iter().map(|key| key.meta().kind());
    let one = |kind| ONE_OF_EACH.into_iter().find(|v| Some(v.kind()) == kind);
    kinds.map(one).collect::<Vec<_>>()
  };
  for (i, a) in all.iter().enumerate() {
    let token = a.form().write(row(a)).unwrap();
    for (j, b) in all.iter().enumerate() {
      let why = b.form().read(&token, &Limits::caps()).err();
      let want = (i != j).then_some(Rejection::Token(TokenFault::OtherOrder));
      assert_eq!(why, want, "{i} {j}")
    }
  }
  // what does not reach that entity is not touched by it
  let other = Asked::new([project_revised::Issue::OPENED.desc()]);
  assert!(
    other
      .form()
      .read(&all[0].form().write(row(&other)).unwrap(), &Limits::caps())
      .is_ok()
  );
}

/// Two orders that are not one have not the same bytes beneath their fingerprints.
#[test]
fn a_fingerprint_tells_every_two_orders_apart() {
  let mut seen = BTreeMap::new();
  let mut twice = 0;
  cases(17, |_, case, _| {
    let keys = case.order.keys().iter().map(|key| {
      let way = FieldPath::new(case.of, key.member().way(&case.links));
      let nulls = key.member().is_nullable().then_some(key.nulls());
      format!("{way:?} {} {nulls:?}", key.is_descending())
    });
    let keys: Vec<_> = keys.collect();
    let mut all = vec![];
    under(case.of, &case.order, &case.links, &mut |bytes| {
      all.extend_from_slice(bytes)
    });
    let print = Form::new(case.of, &case.order, &case.links, 0).print;
    let same = seen.insert(all, (keys.clone(), print));
    twice += usize::from(same.is_some());
    assert!(same.is_none_or(|same| same == (keys, print)))
  });
  let prints: std::collections::BTreeSet<_> = seen.values().map(|(_, print)| *print).collect();
  let orders: std::collections::BTreeSet<_> = seen.values().map(|(keys, _)| keys).collect();
  assert_eq!((prints.len(), orders.len()), (seen.len(), seen.len()));
  assert!(twice > 20 && seen.len() > 500, "{twice} {}", seen.len());
}

// ---- how long they are
described!(Wide: Ready {
  0 ID id: i64, Never;
  1 A a: Num<'I', 0, 0>, Never;
  2 B b: Num<'I', 1, 0>, Never;
  3 C c: Num<'U', 1, 0>, Never;
  4 D d: Num<'I', 7, 0>, Never;
  5 E e: Num<'U', 7, 0>, Never;
  6 F f: Num<'I', 8, 0>, Never;
  7 G g: Num<'U', 8, 0>, Never;
  8 H h: Num<'I', 9, 0>, Never;
  9 I i: Num<'U', 9, 0>, Never;
  10 J j: Num<'I', 128, 0>, Never;
  11 K k: Num<'U', 128, 0>, Never;
  12 L l: Num<'I', 1024, 0>, Never;
  13 M m: Num<'U', 1024, 0>, Never;
  14 N n: Num<'D', 1, 0>, Never;
  15 O o: Num<'D', 3, 2>, Never;
  16 P p: Num<'D', 38, 9>, Never;
  17 Q q: Num<'D', 40, 300>, Never;
  18 R r: Num<'D', 320, 127>, Never;
  19 S s: String, Never, with_max(127);
  20 T t: String, Never, with_max(128);
  21 U u: Blob, Never, with_max(16_384);
  22 V v: Id, Never;
  23 W w: bool, Never;
  24 X x: f64, Never;
  25 Y y: When, Never;
} []);

keyed!(Wide, i64, (ID: i64));

described!(Edges: Ready {
  0 ID id: i64, Never;
  1 SIGNED signed: Num<'I', 16, 0>, Never;
  2 UNSIGNED unsigned: Num<'U', 16, 0>, Never;
  3 PRICE price: Num<'D', 5, 2>, Never;
  4 LOOSE loose: Num<'X', 0, 0>, Never;
  5 VAST vast: Num<'U', { u32::MAX }, 0>, Never;
} []);

keyed!(Edges, i64, (ID: i64));

/// Each row is compared with the number in a token, which takes the square of its length: one that is
/// longer than any of its type is no row's.
#[test]
fn a_number_in_a_token_is_no_longer_than_its_type_has_them() {
  let longer = Some(Rejection::Token(TokenFault::OtherOrder));
  let (byte, end) = (1 << 23, i128::from(i64::MAX));
  for (at, kept, refused) in [
    (
      Edges::SIGNED.at(),
      [n(32_767, 0), n(-32_768, 0)],
      [n(32_768, 0), n(-32_769, 0)],
    ),
    // 65,535 has three bytes, one of them for its sign
    (
      Edges::UNSIGNED.at(),
      [n(65_535, 0), n(byte - 1, 0)],
      [n(byte, 0), n(-byte - 1, 0)],
    ),
    // so have 999.99 and -999.99
    (
      Edges::PRICE.at(),
      [n(99_999, 2), n(-99_999, 2)],
      [n(byte, 2), n(-byte - 1, 2)],
    ),
    (
      Edges::ID.at(),
      [n(end, 0), n(-end - 1, 0)],
      [n(end + 1, 0), n(-end - 2, 0)],
    ),
  ] {
    let asked = Asked::new([Path::<Edges, i64>::over(at).asc()]);
    let id = (asked.order.keys().len() > 1).then_some(Some(n(7, 0)));
    let why = |v| {
      let row = iter::once(Some(v)).chain(id);
      let text = asked.text(&row.flat_map(spelled).collect::<Vec<_>>());
      asked.form().read(&text, &Limits::caps()).err()
    };
    for v in kept {
      assert_eq!(why(v), None, "{v:?} at {at:?}")
    }
    for v in refused {
      assert_eq!(why(v), longer, "{v:?} at {at:?}")
    }
  }
  // 750 bytes over 10^1792, which the limits of a client let pass
  let long = [&[3, 0x80, 14, 0xee, 5, 1][..], &[7; 749], &[3, 0, 1, 7]].concat();
  let why = |at, values: &[u8]| {
    let asked = Asked::new([Path::<Edges, i64>::over(at).asc()]);
    let form = asked.form();
    form.read(&asked.text(values), &Limits::untrusted()).err()
  };
  assert_eq!(why(Edges::ID.at(), &long[..long.len() - 4]), longer);
  assert_eq!(why(Edges::PRICE.at(), &long), longer);
  // a type that does not say what it holds has each
  assert_eq!(why(Edges::LOOSE.at(), &long), None)
}

/// The sign of an unsigned type is one bit more than it can count.
#[test]
fn the_widest_type_has_a_longest_value() {
  let asked = Asked::new([Edges::VAST.asc()]);
  assert_eq!(asked.order.keys()[0].widest(), Some(1 << 29))
}

/// An order says how long its longest token is, some row reaches that, and none passes it.
#[test]
fn no_token_is_longer_than_its_order_says() {
  let mut rng = Rng(23);
  let long = vec![b'a'; 16_384];
  let text = |n: usize| ValueRef::Text(core::str::from_utf8(&long[..n]).unwrap());
  let number = |d: &Dec| Operand::Number(NumberBuf::parse(&d.text(), u32::MAX).unwrap());
  let keep = |v| Operand::keep(v, &Global).unwrap();
  for (n, m) in (0..).zip(Meta::of::<Wide>().members()) {
    // the ends of what it holds, and some between them
    let all: Vec<Operand> = match m.kind().unwrap() {
      KindName::Number => {
        let (signed, scale) = (m.holds().is_signed(), usize::from(m.holds().scale()));
        let (mut low, mut high) = Dec::ends(signed, m.holds().bits().unwrap());
        if scale > 0 || matches!(n, 14..=18) {
          let digits = [1, 3, 38, 40, 320][usize::from(n) - 14];
          high = Dec::of(false, vec![9; digits], scale);
          low = Dec::of(true, vec![9; digits], scale)
        }
        let inside = |d: &Dec| d.cmp(&low).is_ge() && d.cmp(&high).is_le() && d.scale <= scale;
        let digits = high.digits.len() as u64;
        let some = (0..200).map(|_| rng.dec(digits, scale as u64 + 1));
        let some: Vec<_> = some.filter(inside).collect();
        some.iter().chain([&low, &high]).map(number).collect()
      }
      KindName::Bool => vec![keep(ValueRef::Bool(true))],
      KindName::Float => vec![keep(ValueRef::Float(-1.5))],
      KindName::Time => [i128::MIN, i128::MAX, 0]
        .map(|v| keep(ValueRef::Time(Nanos::new(v))))
        .into(),
      KindName::Text => {
        let most = m.length().most().unwrap() as usize;
        [0, 1, most - 1, most].map(|n| keep(text(n))).into()
      }
      KindName::Bytes => {
        let most = m.length().most().unwrap() as usize;
        [0, 1, most - 1, most]
          .map(|n| keep(ValueRef::Bytes(&long[..n])))
          .into()
      }
    };
    let key = Path::<Wide, i64>::over(Steps::one(Hop::Member(n)));
    let asked = Asked::new([key.asc()]);
    let form = asked.form();
    let most = form.largest().unwrap() as usize;
    let length = |v: &Operand| {
      let row = [v.get(), crate::fixture::n(i64::MIN.into(), 0)].map(Some);
      let row = row.into_iter().take(asked.order.keys().len());
      form.write(row).unwrap().len()
    };
    let reached = all.iter().map(length).max();
    assert_eq!(reached, Some(most), "{}", m.name());
    // so a limit of that much is enough, and one less is refused before a row is read
    let less = asked.form_of(most as u32 - 1).largest();
    let why = TooLongRejection::new(most as u32, most as u32 - 1);
    assert_eq!(less, Err(Rejection::TooLong(why)));
    assert_eq!(asked.form_of(most as u32).largest(), Ok(most as u32))
  }
}

/// A key without an end is named by its whole way.
#[test]
fn an_order_without_a_longest_token_says_so() {
  let none = |asked: &Asked| match asked.form().largest() {
    Err(Rejection::NoLargest(why)) => format!("{}", why.field()),
    other => panic!("{other:?}"),
  };
  let name = first::Issue::PROJECT_NAME;
  let opened = first::Issue::OPENED;
  assert_eq!(
    none(&Asked::new([opened.asc(), name.asc()])),
    "Issue.project.name"
  );
  assert_eq!(none(&Asked::new([Every::LOOSE.asc()])), "Every.loose");
  assert_eq!(none(&Asked::new([Every::RAW.asc()])), "Every.raw");
  assert!(Asked::new([Every::PRICE.asc()]).form().largest().is_ok());
}

described!(Note738: Ready { 0 ID id: Id, Never; 1 TEXT text: String, Never, with_max(738); } []);
described!(Note739: Ready { 0 ID id: Id, Never; 1 TEXT text: String, Never, with_max(739); } []);
described!(Note1100: Ready { 0 ID id: Id, Never; 1 TEXT text: String, Never, with_max(1_100); } []);
keyed!(Note738, [u8; 16], (ID: Id));
keyed!(Note739, [u8; 16], (ID: Id));
keyed!(Note1100, [u8; 16], (ID: Id));

/// What fits a client's limit: a text of 738 bytes beside a key of sixteen.
#[test]
fn a_client_may_order_by_a_text_of_738_bytes() {
  let limit = Limits::untrusted().get(Limit::Token);
  let largest = |asked: Asked| asked.form_of(limit).largest();
  let long = |n| Err(Rejection::TooLong(TooLongRejection::new(n, 1_024)));
  assert_eq!(largest(Asked::new([Note738::TEXT.asc()])), Ok(1_024));
  assert_eq!(largest(Asked::new([Note739::TEXT.asc()])), long(1_026));
  assert_eq!(largest(Asked::new([Note1100::TEXT.asc()])), long(1_507));
  // a row that is longer all the same gets no token
  let asked = Asked::new([Note738::TEXT.asc()]);
  let text = "a".repeat(739);
  let row = [Some(ValueRef::Text(&text)), Some(ID)];
  let why = asked.form_of(limit).write(row).err();
  assert_eq!(why, long(1_026).err());
  // and one that comes in is not looked at
  let long = "é".repeat(513);
  let why = LimitRejection::new(Limit::Token, 1_024);
  let limit = asked.form_of(limit).read(&long, &Limits::caps()).err();
  assert_eq!(limit, Some(Rejection::Limit(why)));
}

// ---- a seal
/// It turns every byte and puts a sum behind them: enough to see that it was asked, and for what.
struct Stamp;

impl Stamp {
  fn sum(bind: &[u8], body: &[u8]) -> [u8; 8] {
    let len = [bind.len() as u8];
    let all = bind.iter().chain(&len).chain(body);
    let sum = all.fold(7, |sum: u64, b| {
      (sum ^ u64::from(*b)).wrapping_mul(0x1000_0000_0000_01b3)
    });
    sum.to_be_bytes()
  }
}

impl Seal for Stamp {
  fn hides(&self) -> bool {
    true
  }

  fn overhead(&self) -> usize {
    // more than it needs
    11
  }

  fn seal(&self, bind: &[u8], token: &mut [u8], len: usize) -> Result<usize, SealError> {
    let sum = Self::sum(bind, &token[..len]);
    token[..len].iter_mut().for_each(|b| *b = !*b);
    token[len..][..8].copy_from_slice(&sum);
    Ok(len + 8)
  }

  fn open(&self, bind: &[u8], token: &mut [u8]) -> Result<usize, SealError> {
    let (body, sum) = token.split_last_chunk_mut::<8>().ok_or(SealError)?;
    body.iter_mut().for_each(|b| *b = !*b);
    (Self::sum(bind, body) == *sum)
      .then_some(body.len())
      .ok_or(SealError)
  }
}

#[test]
fn a_sealed_token_opens_for_what_it_was_made_for() {
  let asked = Asked::new([first::Issue::PROJECT_NAME.asc()]);
  let row = [Some(ValueRef::Text("web")), Some(ID)];
  let sealed = asked.form().with_seal(&Stamp, b"tenant 1");
  let token = sealed.write(row).unwrap();
  // 32 bytes and the sum, not all that the seal might have taken
  assert_eq!(token.len(), 54);
  let fault = Some(Rejection::Token(TokenFault::Seal));
  let place = sealed.read(&token, &Limits::caps()).unwrap();
  assert!(place.values().eq(row));
  let plain = asked.form().write(row).unwrap();
  assert_eq!(sealed.read(&plain, &Limits::caps()).err(), fault);
  assert!(asked.form().read(&token, &Limits::caps()).is_err());
  for bind in [&b"tenant 2"[..], b"tenant 1 ", b""] {
    let other = asked.form().with_seal(&Stamp, bind);
    assert_eq!(other.read(&token, &Limits::caps()).err(), fault, "{bind:?}")
  }
  // the order is bound too, so another's token does not even open
  let other = Asked::new([first::Issue::OPENED.asc()]);
  let other = other
    .form()
    .with_seal(&Stamp, b"tenant 1")
    .read(&token, &Limits::caps())
    .err();
  assert_eq!(other, fault);
  // what it may add counts
  let name = Asked::new([Note738::TEXT.asc()]);
  let name = name.form_of(1_024).with_seal(&Stamp, b"").largest();
  let long = TooLongRejection::new(1_039, 1_024);
  assert_eq!(name, Err(Rejection::TooLong(long)));
}

/// It says of the length what it likes.
struct Says(usize, Result<usize, SealError>);

impl Seal for Says {
  fn hides(&self) -> bool {
    false
  }

  fn overhead(&self) -> usize {
    self.0
  }

  fn seal(&self, _: &[u8], _: &mut [u8], _: usize) -> Result<usize, SealError> {
    self.1
  }

  fn open(&self, _: &[u8], _: &mut [u8]) -> Result<usize, SealError> {
    self.1
  }
}

/// The application's seal is code that may be wrong: that ends no process.
#[test]
fn a_seal_is_held_to_the_room_that_it_has() {
  let asked = Asked::new::<Every>([]);
  let row = [Some(n(5, 0))];
  let len = asked.form().write(row).unwrap().len();
  assert_eq!(len, 18);
  let fault = Rejection::Token(TokenFault::Seal);
  for (more, said, want) in [
    (0, Ok(13), Ok(18)),
    (0, Ok(14), Err(fault)),
    (0, Ok(usize::MAX), Err(fault)),
    (2, Ok(15), Ok(20)),
    (2, Ok(16), Err(fault)),
    (2, Ok(13), Ok(18)),
    (2, Ok(12), Err(fault)),
    (2, Ok(0), Err(fault)),
    (2, Err(SealError), Err(fault)),
  ] {
    let seal = Says(more, said);
    let token = asked.form().with_seal(&seal, b"").write(row);
    assert_eq!(token.map(|token| token.len()), want, "{more} {said:?}")
  }
  // so many bytes are not asked for
  let much = Says(usize::MAX, Ok(13));
  let why = asked.form().with_seal(&much, b"").write(row).err();
  let long = TooLongRejection::new(u32::MAX, u32::MAX);
  assert_eq!(why, Some(Rejection::TooLong(long)));
  let token = asked.form().write(row).unwrap();
  for (said, want) in [
    (Ok(13), None),
    (Ok(14), Some(fault)),
    (Ok(usize::MAX), Some(fault)),
    (Err(SealError), Some(fault)),
    // what it leaves is read like any other
    (Ok(12), Some(Rejection::Token(TokenFault::Cut))),
    (Ok(0), Some(Rejection::Token(TokenFault::Cut))),
  ] {
    let seal = Says(0, said);
    let got = asked
      .form()
      .with_seal(&seal, b"")
      .read(&token, &Limits::caps());
    assert_eq!(got.err(), want, "{said:?}")
  }
}

// ---- a row that breaks its word
/// It gives one answer, and another when it is asked again.
#[derive(Clone)]
struct Twice<'t>(&'t core::cell::Cell<usize>, [&'t str; 2], usize);

impl<'t> Iterator for Twice<'t> {
  type Item = Option<ValueRef<'t>>;

  fn next(&mut self) -> Option<Self::Item> {
    self.2 += 1;
    match self.2 {
      1 => {
        let time = self.0.replace(self.0.get() + 1);
        Some(Some(ValueRef::Text(self.1[time])))
      }
      2 => Some(Some(ID)),
      _ => None,
    }
  }
}

#[test]
fn a_row_that_breaks_its_word_gets_no_token() {
  let asked = Asked::new([first::Issue::PROJECT_NAME.asc()]);
  let text = Some(ValueRef::Text("web"));
  let why = |row: &[Option<ValueRef<'_>>]| asked.form().write(row.iter().copied()).err();
  let fault = |fault| Some(Rejection::Token(fault));
  assert_eq!(why(&[Some(ID), Some(ID)]), fault(TokenFault::Kind));
  assert_eq!(why(&[text, None]), fault(TokenFault::Null));
  assert_eq!(why(&[text]), fault(TokenFault::Cut));
  assert_eq!(why(&[]), fault(TokenFault::Cut));
  assert_eq!(why(&[text, Some(ID), text]), fault(TokenFault::Trailing));
  // the name may be null, beyond a reference
  assert_eq!(why(&[None, Some(ID)]), None);
  for said in [["web", "webs"], ["webs", "web"], ["web", ""]] {
    let row = Twice(&core::cell::Cell::new(0), said, 0);
    let why = asked.form().write(row).err();
    assert_eq!(why, fault(TokenFault::Cut), "{said:?}")
  }
}

// ---- the letters
#[test]
fn letters_stand_for_bytes_as_base64url_has_them() {
  let mut rng = Rng(9);
  assert_eq!(letters(b"\xfb\xff\xfe"), "-__-");
  for len in 0..100_usize {
    let some: Vec<_> = (0..len).map(|_| rng.next() as u8).collect();
    let want = letters(&some);
    assert_eq!(bytes(&want), some);
    // in one buffer, from the least room on
    for more in 0..5 {
      let start = len.div_ceil(3) + more;
      let mut text = [&vec![0; start][..], &some].concat();
      let n = spell_out(&mut text, start, len);
      assert_eq!(&text[..n], want.as_bytes())
    }
  }
  for c in (0..0x300).filter_map(char::from_u32) {
    let is = c.is_ascii_alphanumeric() || c == '-' || c == '_';
    assert_eq!(bytes_in(&format!("AAA{c}")).is_some(), is, "{c:?}");
    assert_eq!(bytes_in(&format!("{c}AAA")).is_some(), is, "{c:?}")
  }
}

// ---- pages
/// Page after page is the sorted list, whatever their size, from either end, and under each setting.
#[test]
fn pages_join_into_the_sorted_list() {
  let mut pages = 0;
  cases(3, |rows, case, dice: &mut Dice| {
    let form = Form::new(case.of, &case.order, &case.links, u32::MAX);
    let mut all = case.rows(rows);
    all.sort_by(|a, b| case.compare(a, b));
    let size = 1 + dice.roll(all.len() as u64 + 1) as usize;
    for backward in [false, true] {
      let (mut seen, mut token) = (vec![], None);
      loop {
        let seek = token.as_ref().map(|token: &Utf8BytesMut| {
          let from = form.read(token, &Limits::caps()).unwrap();
          match backward {
            false => case.order.after(from),
            true => case.order.before(from),
          }
        });
        let seek = seek.transpose().unwrap();
        let is = |row: &&Values<'_>| seek.as_ref().is_none_or(|seek| holds(seek.tests(), 0, row));
        let mut page: Vec<_> = all.iter().filter(is).collect();
        if backward {
          page.reverse()
        }
        page.truncate(size);
        let Some(last) = page.last() else {
          break;
        };
        token = Some(form.write(last.iter().copied()).unwrap());
        seen.extend(page);
        pages += 1;
        assert!(seen.len() <= all.len(), "{case:?}")
      }
      if backward {
        seen.reverse()
      }
      let same =
        seen.len() == all.len() && seen.iter().zip(&all).all(|(a, b)| core::ptr::eq(*a, b));
      assert!(same, "{case:?}")
    }
  });
  assert!(pages > 2_000, "{pages}");
}
