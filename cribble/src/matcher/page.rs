//! The order of rows in memory, and a page of them.
use super::*;
use crate::{
  Gate, Page, PageToken,
  page::More,
  plan::{Form, Sealing},
};

#[cfg(test)]
mod tests;

impl<E, A: Allocator + Clone> Matcher<'_, E, A> {
  /// How one row stands to another in the order of the query. No two rows of different keys are level.
  ///
  /// The last rows have the same order as the first ones.
  pub fn compare(&self, a: &impl Row<Of = E>, b: &impl Row<Of = E>) -> Ordering {
    self.order(a, b)
  }

  fn order(&self, a: &dyn Row, b: &dyn Row) -> Ordering {
    self.order.compare(self.values(a), self.values(b))
  }

  /// Its value for each key of the order. A null stands for whatever is none.
  fn values<'r>(&self, row: &'r dyn Row) -> impl Iterator<Item = Option<ValueRef<'r>>> + Clone {
    let row = Cell::Row(row);
    let keys = self.order.keys().iter();
    keys.map(move |key| match row.at(key.member().at()) {
      Cell::Value(v) => Some(v),
      _ => None,
    })
  }

  /// Whether that row lies on the side of the request's token that was asked for.
  pub(super) fn is_beyond(&self, row: &dyn Row) -> bool {
    let beyond = match self.last {
      true => Ordering::Less,
      false => Ordering::Greater,
    };
    let from = self.from.as_ref();
    from.is_none_or(|from| self.order.compare(self.values(row), from.values()) == beyond)
  }

  /// The page that was asked for, out of these rows, which may come in any order: those that meet the
  /// query and lie beyond its token, in its order, and no more than its size. A row that is given twice
  /// is there twice, but where the request names rows by a key that no two of them share: then there
  /// are no more than keys.
  ///
  /// `gate` is the one that has checked the query, or one like it: it seals the tokens. One that does
  /// not seal where that one did, or signs where that one hid, is refused before a row is read, and so
  /// is the other way round. Another key or another `bind` is not seen here: the tokens of such a page
  /// do not open at the next request.
  ///
  /// There are no rows at all where the token of the first or the last of them cannot be made: its
  /// value is longer than the gate lets an operand be, the token is longer than
  /// [`Limit::Token`](crate::Limit::Token), the row does not keep to its type, the seal fails, or there
  /// is no memory. A client's gate has refused an order that can come to such lengths before a row was
  /// read. The server's own has not.
  ///
  /// Each row is compared with the values of the request's token. A number there is no longer than its
  /// key's type can have it, if that states what it [`HOLDS`](crate::Scalar::HOLDS). If not, it is as
  /// long as the gate lets an operand be, and a row costs the square of that. Through a gate with the
  /// limits of the server's own code a client's token may have 8 KiB of it: 1,024 limbs, each divided
  /// about 1,000 times, for each row.
  ///
  /// Beside the tokens it asks for memory once, for one row more than the page has.
  pub fn page<'r, R: Row<Of = E>>(
    &self,
    gate: &Gate<'_>,
    rows: impl IntoIterator<Item = &'r R>,
  ) -> Result<Page<&'r R, A>, Rejection> {
    self.tokens(gate)?;
    let ahead = |a: &&'r R, b: &&'r R| {
      let order = self.order(*a, *b);
      if self.last { order.reverse() } else { order }
    };
    let mut items = self.first(rows.into_iter().filter(|row| self.tells(*row)), ahead)?;
    let more = items.len() > self.size;
    items.truncate(self.size);
    if self.last {
      items.reverse()
    }
    let token = |row: Option<&&'r R>| row.map(|row| self.token(gate, *row)).transpose();
    let (start, end) = (token(items.first())?, token(items.last())?);
    // what lies on the other side of a token nobody has looked at
    let behind = match self.from {
      Some(_) => More::Perhaps,
      None => More::No,
    };
    let ahead = if more { More::Yes } else { More::No };
    let (before, after) = match self.last {
      true => (ahead, behind),
      false => (behind, ahead),
    };
    Ok(Page::new(items, start, end, before, after))
  }

  /// The token of a row: a page may begin after it, or end before it. The row need not be in the
  /// answer. `gate` is as for [`page`](Self::page).
  pub fn token(&self, gate: &Gate<'_>, row: &impl Row<Of = E>) -> Result<PageToken<A>, Rejection> {
    let form = self.tokens(gate)?;
    // what the gate would not take back is not given away
    let mut values = self.values(row).flatten();
    values.try_for_each(|v| gate.limits().hold_operand(v))?;
    form.write(self.values(row)).map(PageToken::new)
  }

  /// The tokens of that gate, if it seals them as the query's does.
  fn tokens<'a>(&'a self, gate: &Gate<'a>) -> Result<Form<'a, A>, Rejection> {
    if Sealing::of(gate) != self.plan.sealing() {
      return Err(Rejection::OtherSeal);
    }
    Ok(self.order.form(self.plan.meta(), self.plan.links(), gate))
  }

  /// The first of these rows, one more than the page has, in order.
  ///
  /// They lie as a heap, the last of them on top, until all were seen. A sort of the standard library
  /// may panic if an order changes beneath it, as that of a row by hand can.
  fn first<T>(
    &self,
    rows: impl Iterator<Item = T>,
    order: impl Fn(&T, &T) -> Ordering,
  ) -> Result<Vec<T, A>, OutOfMemory> {
    let (mut best, most) = (Vec::new_in(self.plan.alloc()), self.size + 1);
    best.room(most)?;
    for row in rows {
      if best.len() < most {
        best.push(row);
        if best.len() == most {
          for at in (0..most / 2).rev() {
            sink(&mut best, at, &order)
          }
        }
      } else if order(&row, &best[0]).is_lt() {
        best[0] = row;
        sink(&mut best, 0, &order)
      }
    }
    if best.len() < most {
      for at in (0..best.len() / 2).rev() {
        sink(&mut best, at, &order)
      }
    }
    for end in (1..best.len()).rev() {
      best.swap(0, end);
      sink(&mut best[..end], 0, &order)
    }
    Ok(best)
  }
}

/// Lets what stands at that place of a heap down to where nothing beneath it comes later.
fn sink<T>(heap: &mut [T], mut at: usize, order: &impl Fn(&T, &T) -> Ordering) {
  loop {
    let mut last = at;
    for below in [2 * at + 1, 2 * at + 2] {
      if below < heap.len() && order(&heap[below], &heap[last]).is_gt() {
        last = below
      }
    }
    if last == at {
      return;
    }
    heap.swap(at, last);
    at = last
  }
}
