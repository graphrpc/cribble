use super::*;

fn case(name: &str, code: Option<&str>, words: Option<&str>) -> Case {
  pointing(name, code, words, None)
}

fn pointing(name: &str, code: Option<&str>, words: Option<&str>, at: Option<&str>) -> Case {
  let [code, words, at] = [code, words, at].map(|v| v.map(Into::into));
  Case::new(name, Fails::Compiling(FailsCompiling::new(code, words, at)))
}

#[test]
fn a_header_says_how_each_case_fails() {
  let file = r#"//! A file.
//!
//! case_a: E0277, "no `x`, "y" here"
//! case_b: E0308
//! case_c: "words alone"
//! case_e: E0277, "no "y"", at "Vec<"a">"
//! case_f: E0308, at "x"
//! fault_d: fails when run
#[cfg(case_a)] x!();
#[cfg(any(case_b, case_c, case_e, case_f))] x!();
if cfg!(not(fault_d)) {}
"#;
  let want = [
    case("case_a", Some("E0277"), Some("no `x`, \"y\" here")),
    case("case_b", Some("E0308"), None),
    case("case_c", None, Some("words alone")),
    pointing(
      "case_e",
      Some("E0277"),
      Some("no \"y\""),
      Some("Vec<\"a\">"),
    ),
    pointing("case_f", Some("E0308"), None, Some("x")),
    Case::new("fault_d", Fails::Running),
  ];
  assert_eq!(cases(file), Ok(want.into()));
  assert_eq!(cases("//! No case.\nfn every_case_() {}\n"), Ok(vec![]));
}

#[test]
fn a_header_that_does_not_fit_its_file_is_refused() {
  let why = |file: &str| cases(file).unwrap_err();
  let used = "#[cfg(case_a)] x!();\n";
  assert_eq!(why("//! case_a: E0277\n"), "no line stands behind `case_a`");
  assert_eq!(why(used), "the header does not name `case_a`");
  let twice = format!("//! case_a: E0277\n//! case_a: E0308\n{used}");
  assert_eq!(why(&twice), "the header names a case twice");
  for line in [
    "case_a",
    "case_a: fails when run",
    "case_a: it fails",
    "case_a: \"\"",
    "case_a: at \"x\"",
    "case_a: E0277, at \"x",
    "fault_a: E0277",
    "fault_a: fails",
  ] {
    let file = format!("//! {line}\n{used}#[cfg(fault_a)] x!();\n");
    assert_eq!(why(&file), format!("`{line}` does not say how it fails"));
  }
}

#[test]
fn a_case_that_fails_in_another_way_is_told() {
  let said = "error[E0277]: no order here\n --> a.rs";
  let both = case("case_a", Some("E0277"), Some("no order"));
  let judge = |case: &Case, compiled, said: &str| judge(case, compiled, said, "");
  assert_eq!(judge(&both, false, said), Ok(()));
  assert_eq!(judge(&both, true, ""), Err("it compiles".into()));
  let another = judge(&case("case_a", Some("E0308"), None), false, said);
  assert_eq!(another, Err(format!("the error is not E0308:\n{said}")));
  let other_words = judge(&case("case_a", None, Some("no equality")), false, said);
  assert_eq!(
    other_words,
    Err(format!("the message has no \"no equality\":\n{said}"))
  );
  let fault = Case::new("fault_a", Fails::Running);
  assert_eq!(judge(&fault, true, ""), Ok(()));
  assert_eq!(
    judge(&fault, false, said),
    Err(format!("a fault has to compile:\n{said}"))
  );
}

#[test]
fn an_error_that_points_elsewhere_is_told() {
  let source = "struct A;\nstruct Bé(Vec<i64>, String);\n";
  let said = "\
warning: no order
 --> tests/a.rs:1:1

error[E0277]: no equality
 --> tests/a.rs:1:8
  |
1 | struct A;

error[E0277]: no order here
 --> tests/a.rs:2:11
  |
2 | struct Bé(Vec<i64>, String);
  |           ^^^^^^^^

error: could not compile `cribble-testkit` (test \"a\") due to 2 previous errors
";
  let judge = |words, at| {
    let case = pointing("case_a", Some("E0277"), words, Some(at));
    judge(&case, false, said, source)
  };
  let elsewhere = |at: &str| Err(format!("the error does not point at \"{at}\":\n{said}"));
  assert_eq!(judge(Some("no order"), "Vec<i64>"), Ok(()));
  assert_eq!(judge(Some("no equality"), "A;"), Ok(()));
  // without words any error of the code may be the one
  assert_eq!([judge(None, "A"), judge(None, "Vec")], [Ok(()), Ok(())]);
  assert_eq!(
    judge(Some("no equality"), "Vec<i64>"),
    elsewhere("Vec<i64>")
  );
  assert_eq!(judge(Some("no order"), "struct A"), elsewhere("struct A"));
  assert_eq!(pointed("error: no place\n", source), None);
  for place in ["0:1", "1:0", "9:1", "1:99", "x:1", ""] {
    assert_eq!(pointed(&format!(" --> tests/a.rs:{place}\n"), source), None);
  }
}
