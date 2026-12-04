//! Forms that change nothing, which only the type checker can tell: a
//! binding that is never read, an effect the body never uses and a `var`
//! that is never changed. Each is one warning of the phase `lint`, whose help
//! shows the line without it: the program still checks and runs.

use rsc_conformance::{check_source, run_source, warnings_of_source};
use rsc_diagnostics::Severity;

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

/// The message and the help of the one warning of `source`, which checks
/// without an error and runs when it has a `main`.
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
    let warning = warnings.remove(0);
    assert_eq!(
        (warning.severity, warning.phase),
        (Severity::Warning, "lint")
    );
    if source.contains("fn main") {
        assert_eq!(run_source(source).err(), None);
    }
    (warning.message, warning.help.unwrap_or_default())
}

fn accepted(source: &str) {
    let messages: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages, Vec::<String>::new());
}

const POINT: &str = "struct Point {\n    x: Int,\n    y: Int,\n}\n\n";

// --- a binding that is never read is `_` ---

#[test]
fn binding_in_a_variant_pattern_that_is_never_read_is_one_warning() {
    let source = "fn code(found: Int?) -> Int {\n    match found {\n        Some(unused) => 1,\n        None => 0,\n    }\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "`unused` is bound but never read",
            "write `_` instead of `unused`"
        )
    );
}

#[test]
fn binding_of_a_let_that_is_never_read_is_one_warning() {
    let source = "fn main() {\n    let unused = 1\n    println(\"x\")\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "`unused` is bound but never read",
            "write `_` instead of `unused`"
        )
    );
}

#[test]
fn binding_of_a_for_loop_that_is_never_read_is_one_warning() {
    let source = "fn main() {\n    for item in [1, 2] {\n        println(\"x\")\n    }\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "`item` is bound but never read",
            "write `_` instead of `item`"
        )
    );
}

#[test]
fn field_of_a_struct_pattern_that_is_never_read_is_one_warning() {
    let source = format!(
        "{POINT}fn left(point: Point) -> Int {{\n    let Point {{ x, y }} = point\n    x\n}}\n"
    );

    assert_eq!(
        only_warning(&source),
        pair(
            "`y` is bound but never read",
            "leave `y` out of the pattern: a struct pattern need not name every field"
        )
    );
}

#[test]
fn binding_that_is_read_in_a_closure_or_an_interpolation_is_accepted() {
    accepted(
        "fn main() {\n    let name = \"Ada\"\n    let total = 2\n    let greet = fn() { \"${name}\" }\n    println(greet())\n    println(\"${total}\")\n}\n",
    );
}

#[test]
fn underscore_for_a_binding_that_is_not_read_is_accepted() {
    accepted(
        "fn code(found: Int?) -> Int {\n    match found {\n        Some(_) => 1,\n        None => 0,\n    }\n}\n",
    );
}

#[test]
fn parameters_and_closure_parameters_that_are_not_read_are_accepted() {
    accepted(
        "use std/list\n\nfn first(a: Int, b: Int) -> Int {\n    a\n}\n\nfn main() {\n    let twice = [1, 2].sort_by_key(fn(n) { 2 })\n    println(\"${first(1, 2)} ${twice.len()}\")\n}\n",
    );
}

// --- an effect the body never uses ---

#[test]
fn effect_that_the_body_never_uses_is_one_warning() {
    let source = "use std/http::{Http}\n\nfn count() -> Int !Http {\n    1\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "`!Http` is declared but never used",
            "remove `!Http` from the signature of `count`"
        )
    );
}

#[test]
fn effect_that_only_one_of_two_is_used_names_the_other() {
    let source = "use std/clock::{Clock}\nuse std/log::{Log}\n\nfn stamp() -> Int !Clock, !Log {\n    Clock.unix_ms()\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "`!Log` is declared but never used",
            "remove `!Log` from the signature of `stamp`"
        )
    );
}

#[test]
fn effect_that_the_body_uses_is_accepted() {
    accepted("use std/clock::{Clock}\n\nfn stamp() -> Int !Clock {\n    Clock.unix_ms()\n}\n");
}

#[test]
fn effect_used_by_a_closure_or_a_called_function_is_accepted() {
    accepted(
        "use std/clock::{Clock}\n\nfn now() -> Int !Clock {\n    Clock.unix_ms()\n}\n\nfn later() -> Int !Clock {\n    let step = fn() !Clock { now() }\n    step()\n}\n",
    );
}

#[test]
fn effect_of_a_capability_method_declaration_needs_no_body() {
    accepted("capability Mailer {\n    fn send(to: String) -> Int\n}\n");
}

// --- a var that never changes is a let ---

#[test]
fn var_that_is_never_changed_is_one_warning() {
    let source = "fn main() {\n    var count = 1\n    println(\"${count}\")\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "`count` is never changed",
            "write `let count = ...` instead of `var count = ...`"
        )
    );
}

#[test]
fn var_that_is_assigned_pushed_to_or_changed_in_a_field_is_accepted() {
    accepted(
        "struct Counter {\n    n: Int,\n}\n\nfn main() {\n    var count = 1\n    count += 1\n    var items: List<Int> = []\n    items.push(count)\n    var counter = Counter { n: 0 }\n    counter.n = 5\n    println(\"${count} ${items.len()} ${counter.n}\")\n}\n",
    );
}
