//! `std/state`: values kept by name for the whole program, shared by every
//! request and task, changed one at a time.

use rsc_conformance::{run_source, run_test_source};

#[test]
fn update_counts_every_concurrent_call() {
    let output = run_source(
        r#"use std/state::{State}

fn bump() -> Int !State {
    State.update("conformance-hits", 0, fn(n) { n + 1 })
}

fn main() !State {
    let before: Int? = State.get("conformance-hits")
    let _ = concurrent_each([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], 4, fn(_i) { bump() })
    let after: Int? = State.get("conformance-hits")
    println("${before} ${after}")
}
"#,
    );

    assert_eq!(output, Ok("None Some(12)".into()));
}

#[test]
fn get_or_init_runs_its_function_once() {
    let output = run_source(
        r#"use std/state::{State}

fn main() !State {
    let first = State.get_or_init("conformance-config", fn() { "first" })
    let second = State.get_or_init("conformance-config", fn() { "second" })
    State.set("conformance-config", "set")
    let third = State.get_or_init("conformance-config", fn() { "third" })
    println("${first} ${second} ${third}")
}
"#,
    );

    assert_eq!(output, Ok("first first set".into()));
}

#[test]
fn reading_a_name_as_another_type_stops_the_program() {
    let output = run_source(
        r#"use std/state::{State}

fn main() !State {
    State.set("conformance-typed", 100)
    let text: String? = State.get("conformance-typed")
    println("${text}")
}
"#,
    );

    assert_eq!(
        output.map_err(|error| error.lines().next().unwrap_or_default().to_string()),
        Err("`State` holds `100` under `\"conformance-typed\"`, but this call expects `String`; use one type for each name".into())
    );
}

#[test]
fn update_inside_an_update_is_refused() {
    let output = run_source(
        r#"use std/state::{State}

fn main() !State {
    let n = State.update("conformance-outer", 0, fn(n) { n + State.update("conformance-inner", 0, fn(m) { m + 1 }) })
    println("${n}")
}
"#,
    );

    assert_eq!(
        output.map_err(|error| error.lines().next().unwrap_or_default().to_string()),
        Err("`State.update(\"conformance-inner\")` runs inside the function of `State` for `\"conformance-outer\"`; read with `State.get` there, or change the two names one after the other".into())
    );
}

#[test]
fn mocked_state_answers_from_its_arms() {
    let source = r#"
use std/state::{State}

fn visits() -> Int !State {
    State.update("visits", 0, fn(n) { n + 1 })
}

test "counts from the mock" {
    let got = mock State {
        update(_name, _initial, change) => change(41),
    } in { visits() }
    println("${got}")
}
"#;

    assert_eq!(run_test_source(source), Ok("42".into()));
}
