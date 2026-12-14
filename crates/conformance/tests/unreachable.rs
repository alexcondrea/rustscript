//! A second test of one name, a method mocked twice and a `match` arm that can
//! never match are each one error with the one fix.

use rsc_conformance::check_source;

fn one_error(source: &str) -> (String, String) {
    let mut errors = check_source(source);
    assert_eq!(
        errors.len(),
        1,
        "{:#?}",
        errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>()
    );
    let error = errors.remove(0);
    (error.message, error.help.unwrap_or_default())
}

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

const NEVER: &str = "this arm can never match";
const NEVER_HELP: &str = "remove it or move it above the arm that covers it";

#[test]
fn second_test_with_the_name_of_another_is_one_error() {
    let source = "test \"adds\" {\n    assert(1 + 1 == 2)\n}\n\ntest \"adds\" {\n    assert(2 + 2 == 4)\n}\n";

    assert_eq!(
        one_error(source),
        pair("a test named `adds` already exists", "rename one of them")
    );
}

#[test]
fn method_mocked_twice_in_one_mock_is_one_error() {
    let source = "capability Store {\n    fn get(key: String) -> Int\n}\n\ntest \"t\" {\n    mock Store {\n        get(key) => 1,\n        get(key) => 2,\n    } in {\n        assert(true)\n    }\n}\n";

    assert_eq!(
        one_error(source),
        pair("`get` is mocked twice in this `mock`", "remove one arm")
    );
}

#[test]
fn repeated_literal_arm_never_matches() {
    let source = "fn f(s: String) -> Int {\n    match s {\n        \"a\" => 1,\n        \"a\" => 2,\n        _ => 3,\n    }\n}\n";

    assert_eq!(one_error(source), pair(NEVER, NEVER_HELP));
}

#[test]
fn arm_after_wildcard_never_matches() {
    let source =
        "fn f(n: Int) -> Int {\n    match n {\n        _ => 1,\n        2 => 2,\n    }\n}\n";

    assert_eq!(one_error(source), pair(NEVER, NEVER_HELP));
}

#[test]
fn arm_after_binding_never_matches() {
    let source =
        "fn f(n: Int) -> Int {\n    match n {\n        x => x,\n        2 => 2,\n    }\n}\n";

    assert_eq!(one_error(source), pair(NEVER, NEVER_HELP));
}

#[test]
fn arm_after_list_pattern_covering_the_rest_never_matches() {
    let source = "fn f(xs: List<Int>) -> Int {\n    match xs {\n        [a, ..] => a,\n        [a, b] => b,\n        _ => 0,\n    }\n}\n";

    assert_eq!(one_error(source), pair(NEVER, NEVER_HELP));
}

#[test]
fn second_arm_of_one_variant_without_guard_never_matches() {
    let source = "fn f(o: Int?) -> Int {\n    match o {\n        Some(x) => x,\n        Some(y) => y,\n        None => 0,\n    }\n}\n";

    assert_eq!(one_error(source), pair(NEVER, NEVER_HELP));
}

#[test]
fn guarded_arm_never_makes_a_later_arm_unreachable() {
    let source = "fn f(o: Int?) -> Int {\n    match o {\n        Some(x) if x > 1 => x,\n        Some(y) => y,\n        None => 0,\n    }\n}\n";

    assert_eq!(check_source(source).len(), 0);
}

#[test]
fn distinct_literal_arms_are_reachable() {
    let source = "fn f(s: String) -> Int {\n    match s {\n        \"a\" => 1,\n        \"b\" => 2,\n        _ => 3,\n    }\n}\n";

    assert_eq!(check_source(source).len(), 0);
}
