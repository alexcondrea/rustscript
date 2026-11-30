//! Every mistake is reported once; what merely follows from it stays quiet.
//! A model repairing its own draft needs all real mistakes in one round and
//! none of the noise.

use rsc_conformance::{check_source, single_token_mutations};

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn wrong_arrow_in_a_mock_arm_is_one_error() {
    let source = r#"
test "t" {
    mock Sql {
        query(sql, params) < {
            Ok(1)
        }
    } in {
        assert(true)
    }
}
"#;

    assert_eq!(messages(source), vec!["expected `=>`, found `<`"]);
}

#[test]
fn mistakes_in_two_functions_are_two_errors() {
    let source = r#"
pub fn first() -> Int {
    let a = )
    1
}

pub fn second() -> Int {
    let b = )
    2
}
"#;

    assert_eq!(messages(source).len(), 2);
}

#[test]
fn function_after_a_broken_function_is_still_checked() {
    let source = r#"
pub fn broken() -> Int {
    let a = )
    1
}

pub fn fine() -> Int {
    2
}
"#;

    assert_eq!(messages(source).len(), 1);
}

#[test]
fn separate_mistakes_in_one_test_block_are_all_reported() {
    let source = r#"
test "t" {
    let total = 1 + 2
    assert_eq!(total, 3)
    assert_eq!(total + 1, 4)
    assert_eq!(total + 2, 5)
}
"#;

    assert_eq!(
        messages(source),
        vec!["`assert_eq!(...)` macro syntax is not used in RustScript"; 3]
    );
}

#[test]
fn single_token_mistake_is_reported_with_few_errors() {
    let error_counts: Vec<usize> =
        single_token_mutations(include_str!("../../../examples/degrees/app.rsx"))
            .step_by(7)
            .map(|source| check_source(&source).len())
            .filter(|error_count| *error_count > 0)
            .collect();

    let average = error_counts.iter().sum::<usize>() as f64 / error_counts.len() as f64;

    assert!(average < 5.0, "average errors per mistake: {average:.1}");
}

const IF_LET: &str = r#"
pub fn first_or_zero(items: List<Int>) -> Int {
    if let Some(first) = items[0] {
        return first
    }
    0
}

pub fn untouched() -> Int {
    1
}
"#;

#[test]
fn rust_if_let_is_one_error() {
    assert_eq!(messages(IF_LET), vec!["`if let` is not used in RustScript"]);
}

#[test]
fn rust_if_let_error_shows_the_rustscript_way() {
    let help = check_source(IF_LET).remove(0).help.unwrap_or_default();

    assert!(help.contains("let Some(x) = value else"), "{help}");
}

const IGNORED_RESULT: &str = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn main() -> String {
    risky()
    "nobody looked at the error"
}
"#;

#[test]
fn ignored_result_is_an_error() {
    assert_eq!(
        messages(IGNORED_RESULT),
        vec!["the `Result<Int, String>` of this expression is ignored"]
    );
}

#[test]
fn ignored_result_error_names_the_ways_out() {
    let help = check_source(IGNORED_RESULT).remove(0).help.unwrap_or_default();

    assert!(
        help.contains("?") && help.contains("match") && help.contains("let _ = "),
        "{help}"
    );
}

#[test]
fn ignored_sql_execute_is_an_error() {
    let source = r#"
use std/sql::{Sql, Error}

pub fn wipe() -> Result<Int, Error> !Sql {
    Sql.execute("DELETE FROM nothing")
    Ok(0)
}
"#;

    assert_eq!(messages(source).len(), 1);
}

#[test]
fn result_dropped_on_purpose_with_let_underscore_is_fine() {
    let source = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn main() -> String {
    let _ = risky()
    "dropped on purpose"
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn result_as_the_value_of_a_block_is_fine() {
    let source = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn twice() -> Result<Int, String> {
    risky()?
    risky()
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

const HTML_CONTAINS: &str = r#"
pub fn Credits(n: Int) -> Html {
    <p>"${n} credits"</p>
}

test "page shows credits" {
    let page = Credits(6)
    assert_eq(page.contains("6 credits"), true)
}
"#;

#[test]
fn string_method_on_html_points_to_render() {
    let help = check_source(HTML_CONTAINS).remove(0).help.unwrap_or_default();

    assert!(help.contains("page.render().contains("), "{help}");
}
