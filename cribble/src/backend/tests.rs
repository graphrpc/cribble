use super::*;
use crate::{Meta, fixture::entities::*};

#[test]
fn a_backend_promises_no_index_by_itself() {
  struct Plain;
  impl Profile for Plain {
    fn answers(&self, _: &[FieldPath], _: FieldPath, usage: Use) -> Answer {
      match usage {
        Use::Order => Answer::Refused(Reason::Order),
        _ => Answer::Exact,
      }
    }
  }
  let project = FieldPath::new(Meta::of::<Issue>(), Issue::PROJECT.at());
  assert!(!Plain.is_indexed(&[], project));
  let said = Use::SOME.map(|usage| Plain.answers(&[project], project, usage) == Answer::Exact);
  assert_eq!(said, [true, true, false, true]);
  assert!(Answer::Exact.is_exact() && !Answer::Exact.is_refused());
  let refused = Answer::Refused(Reason::Other("busy"));
  assert!(refused.is_refused());
  assert_eq!(refused.unwrap_refused(), Reason::Other("busy"));
  assert_eq!(Answer::Exact.try_unwrap_refused(), Err(Answer::Exact));
  let other = Reason::Other("busy");
  assert!(other.is_other() && !other.is_order() && Reason::Order.is_order());
  assert_eq!(other.unwrap_other(), "busy");
  assert_eq!(Reason::Order.try_unwrap_other(), Err(Reason::Order));
}
