//! `concurrent_each(items, limit, work)`: a pool of at most `limit` calls
//! at a time over a list, with the results in the order of the elements
//! and the effects of `work` required of the caller, as for `concurrent`.

use rsc_conformance::{check_source, run_source};

const HEADER: &str = "use std/clock::{Clock}\n\nfn slow(n: Int) -> Int !Clock {\n    Clock.sleep_ms(100)\n    n * 10\n}\n\n";

fn printed(body: &str) -> String {
    run_source(&format!("{HEADER}fn main() !Clock {{\n{body}\n}}\n")).unwrap_or_else(|error| error)
}

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn results_come_back_in_the_order_of_the_elements() {
    assert_eq!(
        printed("    println(\"${concurrent_each([3, 1, 2], 2, slow)}\")"),
        "[30, 10, 20]"
    );
}

#[test]
fn at_most_limit_calls_run_at_a_time() {
    assert_eq!(
        printed(
            "    let started = Clock.monotonic()\n    let _ = concurrent_each([1, 2, 3, 4, 5, 6], 3, slow)\n    let took = (Clock.monotonic() - started).ms()\n    println(\"${took >= 200} ${took < 550}\")"
        ),
        "true true"
    );
}

#[test]
fn a_limit_below_one_known_at_run_time_is_an_error() {
    assert!(
        printed(
            "    let limit = [1].len() - 1\n    println(\"${concurrent_each([1], limit, slow)}\")"
        )
        .contains("`concurrent_each` runs at least one call at a time, found a limit of 0")
    );
}

#[test]
fn a_limit_below_one_written_down_is_a_compile_error() {
    assert_eq!(
        messages(&format!(
            "{HEADER}fn main() !Clock {{\n    println(\"${{concurrent_each([1], 0, slow)}}\")\n}}\n"
        )),
        ["`concurrent_each` runs at least one call at a time"]
    );
}

#[test]
fn an_error_of_one_call_ends_the_whole_call() {
    assert!(
        printed(
            "    let parts = concurrent_each([1, 0, 2], 2, fn(n) { 10 / n })\n    println(\"${parts}\")"
        )
        .contains("division by zero")
    );
}

#[test]
fn the_effects_of_the_function_are_required_of_the_caller() {
    assert_eq!(
        messages(&format!(
            "{HEADER}pub fn all() -> List<Int> {{\n    concurrent_each([1], 1, slow)\n}}\n"
        ))
        .len(),
        1
    );
}

#[test]
fn a_function_that_takes_no_element_is_an_error() {
    assert_eq!(
        messages("pub fn all() -> List<Int> {\n    concurrent_each([1], 1, fn() { 1 })\n}\n"),
        ["the function passed to `concurrent_each` takes one element"]
    );
}

#[test]
fn a_mock_answers_the_calls_and_counts_them_in_a_shared_var() {
    let source = format!(
        "{HEADER}test \"pool\" {{\n    var calls = 0\n    let results = mock Clock {{\n        sleep_ms(_) => {{\n            calls = calls + 1\n        }}\n    }} in {{\n        concurrent_each([1, 2, 3, 4, 5], 2, slow)\n    }}\n    assert_eq(results, [10, 20, 30, 40, 50])\n    assert_eq(calls, 5)\n}}\n"
    );

    assert!(rsc_conformance::run_test_source(&source).is_ok());
}
