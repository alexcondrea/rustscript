//! A function type lists the effects of calling it: `fn() -> Bool` has none,
//! `fn() -> Bool !Fs` reads files. A function that uses a capability cannot
//! become a value of a function type without it, or a function without
//! `!Fs` could read files by calling it. Native code (capability methods,
//! functions and methods of standard modules) only calls a function argument
//! itself, so there the effects of the argument are required of the caller.

use rsc_conformance::{check_source, run_source, run_test_source};

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

const SMUGGLED: &str =
    "this function uses capability `Fs`, which the function type `fn() -> Bool` does not allow";

fn with_reader(body: &str) -> String {
    format!(
        "use std/fs::{{Fs}}\n\nfn exists() -> Bool !Fs {{\n    Fs.exists(\"x\")\n}}\n\nfn pure_call(f: fn() -> Bool) -> Bool {{\n    f()\n}}\n\n{body}\n"
    )
}

#[test]
fn closure_with_an_effect_assigned_to_a_pure_function_type_is_an_error() {
    let source = with_reader(
        "pub fn main() !Fs {\n    let f: fn() -> Bool = fn() { Fs.exists(\"x\") }\n    println(\"${f()}\")\n}",
    );

    assert_eq!(messages(&source), vec![SMUGGLED]);
}

#[test]
fn named_function_with_an_effect_assigned_to_a_pure_function_type_is_an_error() {
    let source = with_reader(
        "pub fn main() !Fs {\n    let f: fn() -> Bool = exists\n    println(\"${f()}\")\n}",
    );

    assert_eq!(messages(&source), vec![SMUGGLED]);
}

#[test]
fn closure_with_an_effect_passed_to_a_pure_function_parameter_is_an_error() {
    let source = with_reader(
        "pub fn main() !Fs {\n    println(\"${pure_call(fn() { Fs.exists(\"x\") })}\")\n}",
    );

    assert_eq!(messages(&source), vec![SMUGGLED]);
}

#[test]
fn named_function_with_an_effect_passed_to_a_pure_function_parameter_is_an_error() {
    let source = with_reader("pub fn main() !Fs {\n    println(\"${pure_call(exists)}\")\n}");

    assert_eq!(messages(&source), vec![SMUGGLED]);
}

#[test]
fn closure_with_an_effect_returned_as_a_pure_function_type_is_an_error() {
    let source = with_reader(
        "fn make() -> fn() -> Bool {\n    fn() { Fs.exists(\"x\") }\n}\n\npub fn main() {\n    println(\"${make()()}\")\n}",
    );

    assert_eq!(messages(&source), vec![SMUGGLED]);
}

#[test]
fn named_function_with_an_effect_returned_as_a_pure_function_type_is_an_error() {
    let source = with_reader(
        "fn make() -> fn() -> Bool {\n    exists\n}\n\npub fn main() {\n    println(\"${make()()}\")\n}",
    );

    assert_eq!(messages(&source), vec![SMUGGLED]);
}

#[test]
fn smuggling_error_tells_to_add_the_capability_to_the_function_type() {
    let source = with_reader("pub fn main() !Fs {\n    println(\"${pure_call(exists)}\")\n}");

    let help = check_source(&source).remove(0).help.unwrap_or_default();

    assert_eq!(
        help,
        "add `!Fs` to the function type, as in `fn() -> Bool !Fs`, so whoever calls it must have the effect too"
    );
}

#[test]
fn function_taking_a_pure_function_cannot_stand_for_one_that_hands_it_an_effect() {
    let source = with_reader(
        "fn twice(g: fn(fn() -> Bool !Fs) -> Bool) -> Bool {\n    true\n}\n\npub fn main() {\n    println(\"${twice(pure_call)}\")\n}",
    );

    assert_eq!(messages(&source), vec![SMUGGLED]);
}

#[test]
fn function_type_that_lists_the_capability_takes_a_function_with_it() {
    let source = with_reader(
        "fn call(f: fn() -> Bool !Fs) -> Bool !Fs {\n    f()\n}\n\nfn make() -> fn() -> Bool !Fs {\n    exists\n}\n\npub fn main() !Fs {\n    let f: fn() -> Bool !Fs = fn() { Fs.exists(\"x\") }\n    println(\"${call(f)} ${call(exists)} ${make()()}\")\n}",
    );

    assert_eq!(messages(&source), Vec::<String>::new());
}

#[test]
fn pure_function_fits_a_function_type_with_a_capability() {
    let source = with_reader(
        "fn call(f: fn() -> Bool !Fs) -> Bool !Fs {\n    f()\n}\n\npub fn main() !Fs {\n    println(\"${call(fn() { true })}\")\n}",
    );

    assert_eq!(messages(&source), Vec::<String>::new());
}

#[test]
fn closure_with_an_effect_passed_to_a_list_method_is_required_of_the_caller() {
    let source = "use std/fs::{Fs}\nuse std/list\n\nfn first_present(paths: List<String>) -> String? {\n    paths.find(fn(path) { Fs.exists(path) })\n}\n";

    assert_eq!(
        messages(source),
        vec![
            "function `first_present` uses capability `Fs`, which requires `!Fs` in its signature"
        ]
    );
}

#[test]
fn closure_with_an_effect_passed_to_a_list_method_checks_when_the_caller_has_it() {
    let source = "use std/fs::{Fs}\nuse std/list\n\nfn first_present(paths: List<String>) -> String? !Fs {\n    paths.find(fn(path) { Fs.exists(path) })\n}\n";

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn sql_transaction_body_with_its_effects_checks() {
    let source = "use std/sql::{Sql, Error}\nuse std/clock::{Clock}\n\nfn stamp() -> Result<Int, Error> !Sql, !Clock {\n    Sql.transaction(fn() {\n        Sql.execute(\"DELETE FROM item\")?\n        Ok(Clock.now().unix())\n    })\n}\n";

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn state_update_with_an_effect_in_its_change_runs() {
    let source = "use std/state::{State}\nuse std/clock::{Clock}\n\nfn main() !State, !Clock {\n    let n = State.update(\"smuggling-ticks\", 0, fn(n) { if Clock.unix_ms() > 0 { n + 1 } else { n } })\n    println(\"${n}\")\n}\n";

    assert_eq!(run_source(source), Ok("1".into()));
}

#[test]
fn tcp_handler_with_its_effects_checks() {
    let source = "use std/net::{Net, Connection, Error}\n\nfn echo(connection: Connection) -> Result<(), Error> !Net {\n    let data = Net.read(connection)?\n    Net.write(connection, data)\n}\n\nfn serve() -> Result<(), Error> !Net {\n    let listener = Net.listen(\"127.0.0.1:0\")?\n    Net.serve_tcp(listener, echo)\n}\n";

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn concurrent_calls_with_their_effects_check() {
    let source = "use std/fs::{Fs}\n\nfn both() -> (Bool, Bool) !Fs {\n    concurrent(fn() { Fs.exists(\"a\") }, fn() { Fs.exists(\"b\") })\n}\n\nfn each() -> List<Bool> !Fs {\n    concurrent_each([\"a\", \"b\"], 2, fn(path) { Fs.exists(path) })\n}\n";

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn closure_calling_a_mocked_capability_fits_a_pure_function_type() {
    let source = "use std/fs::{Fs}\n\nfn pure_call(f: fn() -> Bool) -> Bool {\n    f()\n}\n\ntest \"mocked\" {\n    let got = mock Fs { exists(_path) => true } in {\n        pure_call(fn() { Fs.exists(\"x\") })\n    }\n    assert(got)\n}\n";

    assert_eq!(run_test_source(source).map(|_| ()), Ok(()));
}

#[test]
fn fuzz_check_with_a_mocked_capability_checks() {
    let source = "use std/fs::{Fs}\n\ntest \"paths\" {\n    mock Fs { exists(_path) => true } in {\n        fuzz([\"a\"], fn(path) { assert(Fs.exists(path)) })\n    }\n}\n";

    assert_eq!(messages(source), Vec::<String>::new());
}
