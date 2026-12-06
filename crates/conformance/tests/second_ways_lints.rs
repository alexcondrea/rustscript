//! A second way to write what the base has one way for is a warning of the
//! phase `lint` with the first way as its help, or, for `concurrent` with
//! fewer than two calls, an error.

use rsc_conformance::{check_source, warnings_of_source};
use rsc_diagnostics::Severity;

fn only_warning(source: &str) -> (String, String) {
    let errors: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    let mut warnings = warnings_of_source(source);
    assert_eq!(
        warnings.len(),
        1,
        "{:#?}",
        warnings
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<Vec<_>>()
    );
    let warning = warning_checked(warnings.remove(0));
    (warning.message, warning.help.unwrap_or_default())
}

fn warning_checked(warning: rsc_diagnostics::Diagnostic) -> rsc_diagnostics::Diagnostic {
    assert_eq!(
        (warning.severity.clone(), warning.phase),
        (Severity::Warning, "lint")
    );
    warning
}

fn no_warning(source: &str) {
    let messages: Vec<String> = warnings_of_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages, Vec::<String>::new());
}

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

#[test]
fn zero_minus_a_value_is_a_negation() {
    let source = "fn flip(x: Int) -> Int {\n    0 - x\n}\n";

    assert_eq!(
        only_warning(source),
        pair("`0 - x` is a negation", "write `-x`")
    );
}

#[test]
fn zero_minus_a_sum_is_negated_with_parentheses() {
    let source = "fn flip(x: Int, y: Int) -> Int {\n    0 - (x + y)\n}\n";

    assert_eq!(
        only_warning(source),
        pair("`0 - x` is a negation", "write `-(x + y)`")
    );
}

#[test]
fn negated_equality_is_not_equal() {
    let source = "fn differ(a: Int, b: Int) -> Bool {\n    !(a == b)\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a negated comparison has an operator of its own",
            "write `a != b`"
        )
    );
}

#[test]
fn negated_inequality_is_equal() {
    let source = "fn same(a: Int, b: Int) -> Bool {\n    !(a != b)\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a negated comparison has an operator of its own",
            "write `a == b`"
        )
    );
}

#[test]
fn spread_without_a_changed_field_is_the_value() {
    let source = "struct P {\n    x: Int,\n}\n\nfn same(base: P) -> P {\n    P { ...base }\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a copy with no field changed is the value itself",
            "write `base`"
        )
    );
}

#[test]
fn spread_with_a_changed_field_is_fine() {
    let source =
        "struct P {\n    x: Int,\n}\n\nfn moved(base: P) -> P {\n    P { ...base, x: 2 }\n}\n";

    no_warning(source);
}

#[test]
fn sum_statement_is_not_used() {
    let source = "fn main() {\n    1 + 2\n    println(\"a\")\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "the value of this expression is not used",
            "bind it with `let` or remove it"
        )
    );
}

#[test]
fn bare_variable_statement_is_not_used() {
    let source = "fn main() {\n    let x = 1\n    x\n    println(\"a\")\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "the value of this expression is not used",
            "bind it with `let` or remove it"
        )
    );
}

#[test]
fn call_of_a_function_without_effect_is_not_used() {
    let source = "fn double(n: Int) -> Int {\n    n * 2\n}\n\nfn main() {\n    double(2)\n    println(\"a\")\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "the value of this expression is not used",
            "bind it with `let` or remove it"
        )
    );
}

#[test]
fn call_of_a_function_that_prints_is_fine() {
    let source = "fn shout(n: Int) -> Int {\n    println(\"${n}\")\n    n\n}\n\nfn main() {\n    shout(2)\n    println(\"a\")\n}\n";

    no_warning(source);
}

#[test]
fn index_loop_over_a_list_is_a_loop_over_the_list() {
    let source = "fn total(xs: List<Int>) -> Int {\n    var sum = 0\n    for i in 0..xs.len() {\n        sum += xs[i] ?? 0\n    }\n    sum\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "an index that only reads `xs` is a loop over `xs`",
            "write `for x in xs`"
        )
    );
}

#[test]
fn index_loop_that_uses_the_index_otherwise_is_fine() {
    let source = "fn total(xs: List<Int>) -> Int {\n    var sum = 0\n    for i in 0..xs.len() {\n        sum += (xs[i] ?? 0) * i\n    }\n    sum\n}\n";

    no_warning(source);
}

#[test]
fn list_built_by_pushing_in_one_loop_is_a_for_expression() {
    let source = "fn doubled(items: List<Int>) -> List<Int> {\n    var acc: List<Int> = []\n    for x in items {\n        acc.push(x * 2)\n    }\n    acc\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a list built by pushing in a loop is a `for` expression",
            "write `let acc = for x in items { x * 2 }`"
        )
    );
}

#[test]
fn pair_taken_apart_inside_the_loop_is_taken_apart_in_the_for() {
    let source = "fn total(m: Map<String, Int>) -> Int {\n    var sum = 0\n    for kv in m {\n        let (k, v) = kv\n        sum += v + k.len()\n    }\n    sum\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a pair is taken apart in the `for`",
            "write `for (k, v) in m`"
        )
    );
}

#[test]
fn closure_effect_that_is_found_out_anyway_is_a_warning() {
    let source = "capability Store {\n    fn get() -> Int\n}\n\nfn run() -> Int !Store {\n    let f = fn() !Store { Store.get() }\n    f()\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "the effect of a closure is found out",
            "write `fn() { ... }`"
        )
    );
}

#[test]
fn concurrent_of_one_call_is_an_error() {
    let source = "fn one() -> Int {\n    1\n}\n\nfn main() {\n    let r = concurrent(one())\n    println(\"${r}\")\n}\n";
    let error = check_source(source).remove(0);

    assert_eq!(
        (error.message, error.help.unwrap_or_default()),
        pair(
            "`concurrent` runs two or more calls",
            "call it directly: `one()`"
        )
    );
}

#[test]
fn concurrent_of_nothing_is_an_error() {
    let source = "fn main() {\n    concurrent()\n}\n";
    let error = check_source(source).remove(0);

    assert_eq!(error.message, "`concurrent` runs two or more calls");
}
