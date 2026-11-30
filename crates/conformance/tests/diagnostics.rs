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
