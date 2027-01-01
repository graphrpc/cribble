use super::*;

/// What a form answers beyond the questions that every column does.
#[test]
fn each_form() {
  let regex = Reason::Other("SQLite has no regular expressions of its own");
  for (word, order, bits) in [
    ("bool", Ok(()), Err(Reason::Width)),
    ("i64", Ok(()), Ok(())),
    ("f64", Ok(()), Err(Reason::Width)),
    ("text", Ok(()), Err(Reason::Width)),
    ("blob", Ok(()), Err(Reason::Width)),
    ("blob(16)", Ok(()), Err(Reason::Width)),
    ("u64", Ok(()), Err(Reason::Width)),
    ("i128", Ok(()), Err(Reason::Width)),
    ("decimal(18,8)", Ok(()), Err(Reason::Width)),
    ("decimal(*,8)", Ok(()), Err(Reason::Width)),
    ("coefficient(8)", Ok(()), Err(Reason::Width)),
    ("text-number", Err(Reason::Order), Err(Reason::Width)),
    ("unix-s", Ok(()), Err(Reason::Width)),
    ("unix-ms", Ok(()), Err(Reason::Width)),
    ("unix-us", Ok(()), Err(Reason::Width)),
    ("unix-ns", Ok(()), Err(Reason::Width)),
  ] {
    let form = word.parse().unwrap();
    for op in [Op::Null, Op::In, Op::Infix, Op::Suffix] {
      assert_eq!(answers(form, op), Ok(()), "{word} {op}")
    }
    assert_eq!(answers(form, Op::Range), order, "{word}");
    assert_eq!(answers(form, Op::HasAll), bits, "{word}");
    assert_eq!(answers(form, Op::HasAny), bits, "{word}");
    assert_eq!(answers(form, Op::Matches), Err(regex), "{word}")
  }
}
