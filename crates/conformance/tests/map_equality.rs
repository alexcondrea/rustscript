//! Maps are equal when they hold the same keys with equal values, in any order.

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/list\nuse std/map\n\nstruct W {{ m: Map<String, Int> }}\n\nfn main() {{\n{body}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn maps_with_the_same_entries_in_another_order_are_equal() {
    assert_eq!(
        printed("println(\"${{\"a\": 1, \"b\": 2} == {\"b\": 2, \"a\": 1}}\")").trim(),
        "true"
    );
}

#[test]
fn maps_with_a_different_value_are_not_equal() {
    assert_eq!(
        printed("println(\"${{\"a\": 1, \"b\": 2} != {\"b\": 3, \"a\": 1}}\")").trim(),
        "true"
    );
}

#[test]
fn maps_of_different_length_are_not_equal() {
    assert_eq!(
        printed("println(\"${{\"a\": 1} == {\"a\": 1, \"b\": 2}}\")").trim(),
        "false"
    );
}

#[test]
fn lists_stay_order_sensitive() {
    assert_eq!(printed("println(\"${[1, 2] == [2, 1]}\")").trim(), "false");
}

#[test]
fn maps_inside_structs_and_lists_ignore_order() {
    let body = "let a = [W { m: {\"a\": 1, \"b\": 2} }]\nlet b = [W { m: {\"b\": 2, \"a\": 1} }]\nprintln(\"${a == b}\")";
    assert_eq!(printed(body).trim(), "true");
}

#[test]
fn contains_finds_a_map_in_another_order() {
    let body = "let a = [{\"a\": 1, \"b\": 2}]\nprintln(\"${a.contains({\"b\": 2, \"a\": 1})}\")";
    assert_eq!(printed(body).trim(), "true");
}

#[test]
fn a_map_as_a_key_ignores_order() {
    let body = "var m: Map<Map<String, Int>, Int> = {}\nm[{\"a\": 1, \"b\": 2}] = 1\nm[{\"b\": 2, \"a\": 1}] = 2\nprintln(\"${m.len()}\")";
    assert_eq!(printed(body).trim(), "1");
}

#[test]
fn iteration_keeps_insertion_order() {
    let body = "let m = {\"b\": 2, \"a\": 1}\nprintln(\"${m.keys()}\")";
    assert_eq!(printed(body).trim(), "[\"b\", \"a\"]");
}
