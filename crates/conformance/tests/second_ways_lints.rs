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
