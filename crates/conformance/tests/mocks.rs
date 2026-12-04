//! A `mock` handler shares the variables of the function the `mock` is
//! written in: what a handler changes is seen by the next call, by the block
//! after `in`, and after the `mock`. Counting and recording calls is what a
//! test needs a handler for.

use rsc_conformance::{check_source, run_source};

fn run(body: &str) -> Result<String, String> {
    let source = format!(
        r#"use std/sql::{{Sql, Error}}
use std/list

fn write(statement: String) -> Result<Int, Error> !Sql {{
    Sql.execute(statement)
}}

fn refuse(statement: String) -> Result<Int, Error> {{
    if statement == "bad" {{
        Err(Error {{ message: "refused" }})
    }} else {{
        Ok(1)
    }}
}}

fn rows(written: Result<Int, Error>) -> Int {{
    match written {{
        Ok(count) => count,
        Err(_) => 0,
    }}
}}

pub struct Tally {{ pub writes: Int, pub last: String }}

fn report() -> String {{
{body}
}}

pub fn main() {{
    println(report())
}}
"#
    );
    run_source(&source)
}

#[test]
fn handler_counts_calls_made_from_two_concurrent_tasks() {
    let output = run(r#"
    var calls = 0
    mock Sql {
        execute(_sql, _params) => {
            calls += 1
            Ok(1)
        }
    } in {
        let _ = concurrent(write("a"), write("b"))
    }
    "${calls}"
"#);

    assert_eq!(output, Ok("2".to_string()));
}

#[test]
fn handler_that_answers_with_an_error_keeps_what_it_changed() {
    let output = run(r#"
    var attempts = 0
    mock Sql {
        execute(sql, _params) => {
            attempts += 1
            refuse(sql)
        }
    } in {
        let _ = write("bad")
        let _ = write("good")
    }
    "${attempts}"
"#);

    assert_eq!(output, Ok("2".to_string()));
}

#[test]
fn handler_changes_a_field_and_a_map_of_the_enclosing_function() {
    let output = run(r#"
    var tally = Tally { writes: 0, last: "" }
    var per_statement: Map<String, Int> = {}
    mock Sql {
        execute(sql, _params) => {
            tally.writes += 1
            tally.last = sql
            per_statement[sql] = (per_statement[sql] ?? 0) + 1
            Ok(1)
        }
    } in {
        let _ = write("a")
        let _ = write("b")
        let _ = write("a")
    }
    "${tally.writes} ${tally.last} ${per_statement["a"] ?? 0} ${per_statement["b"] ?? 0}"
"#);

    assert_eq!(output, Ok("3 a 2 1".to_string()));
}

#[test]
fn mock_written_in_a_loop_keeps_counting_in_the_same_variable() {
    let output = run(r#"
    var calls = 0
    for round in 0..3 {
        mock Sql {
            execute(_sql, _params) => {
                calls += 1
                Ok(round)
            }
        } in {
            let _ = write("a")
        }
    }
    "${calls}"
"#);

    assert_eq!(output, Ok("3".to_string()));
}

#[test]
fn handler_called_inside_a_list_method_is_seen_by_the_block() {
    let output = run(r#"
    var calls = 0
    mock Sql {
        execute(_sql, _params) => {
            calls += 1
            Ok(calls)
        }
    } in {
        let seen = ["a", "b", "c"].fold(0, fn(sum, statement) { sum + rows(write(statement)) })
        "${seen} ${calls}"
    }
"#);

    assert_eq!(output, Ok("6 3".to_string()));
}

#[test]
fn assignment_from_a_call_wins_over_what_the_handler_wrote() {
    let output = run(r#"
    var value = 0
    mock Sql {
        execute(_sql, _params) => {
            value = 7
            Ok(40)
        }
    } in {
        value = rows(write("a"))
    }
    "${value}"
"#);

    assert_eq!(output, Ok("40".to_string()));
}

#[test]
fn handler_cannot_change_a_let_of_the_enclosing_function() {
    let source = r#"use std/sql::{Sql, Error}

pub fn demo() -> Int {
    let calls = 0
    mock Sql {
        execute(_sql, _params) => {
            calls += 1
            Ok(1)
        }
    } in {
        calls
    }
}
"#;

    let messages: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();

    assert_eq!(messages.len(), 1, "{messages:?}");
}

fn arm_errors(arm_body: &str) -> Vec<(String, String)> {
    let source = format!(
        r#"use std/sql::{{Sql, Error}}

fn write(statement: String) -> Result<Int, Error> !Sql {{
    Sql.execute(statement)
}}

fn demo() -> Result<Int, Error> {{
    mock Sql {{
        execute(_sql, _params) => {{
{arm_body}
        }}
    }} in {{
        write("a")
    }}
}}
"#
    );
    check_source(&source)
        .into_iter()
        .map(|d| (d.message, d.help.unwrap_or_default()))
        .collect()
}

const ARM_HELP: &str =
    "the last expression of the arm is its result: write it without `return` or `?`";

#[test]
fn return_in_a_mock_arm_is_one_error() {
    assert_eq!(
        arm_errors("            return Ok(1)"),
        vec![(
            "`return` in a `mock` arm leaves the function that calls the mock, not the arm"
                .to_string(),
            ARM_HELP.to_string()
        )]
    );
}

#[test]
fn question_mark_in_a_mock_arm_is_one_error() {
    assert_eq!(
        arm_errors("            let n = Ok(1)?\n            Ok(n)"),
        vec![(
            "`?` in a `mock` arm leaves the function that calls the mock, not the arm".to_string(),
            ARM_HELP.to_string()
        )]
    );
}

#[test]
fn return_in_a_closure_inside_a_mock_arm_is_fine() {
    assert_eq!(
        arm_errors(
            "            let pick = fn(n: Int) -> Int {\n                if n > 5 {\n                    return 5\n                }\n                n\n            }\n            Ok(pick(1))"
        ),
        Vec::new()
    );
}
