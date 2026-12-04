//! What a list, a map or a text can be asked is a function of `std/list`,
//! `std/map` or `std/text`, called through the module: `list::sum(prices)`.

use rsc_conformance::{check_source, run_source};

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn functions_of_std_list_run() {
    let source = r#"
use std/list

struct Item {
    name: String,
    group: Int,
}

pub fn main() {
    let numbers = [3, 1, 2]
    let items = [Item { name: "a", group: 1 }, Item { name: "b", group: 2 }, Item { name: "c", group: 1 }]
    let groups = list::group_by(items, fn(item) { item.group })
    let sorted = list::sort_by(numbers, fn(a, b) { a - b })
    let by_key = list::sort_by_key(numbers, fn(n) { 0 - n })
    let total = list::fold(numbers, 10, fn(acc, n) { acc + n })
    let found = list::find(numbers, fn(n) { n > 1 }) ?? 0
    println("${list::sum(numbers)} ${list::all(numbers, fn(n) { n > 0 })} ${list::any(numbers, fn(n) { n > 2 })} ${list::contains(numbers, 2)} ${list::is_empty(numbers)}")
    println("${found} ${total} ${list::join(["x", "y"], "-")} ${sorted[0] ?? 0} ${by_key[0] ?? 0} ${groups.len()}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("6 true true true false\n3 16 x-y 1 3 2".to_string())
    );
}

#[test]
fn functions_of_std_map_run() {
    let source = r#"
use std/map

pub fn main() {
    let ages = {"a": 1, "b": 2}
    println("${map::contains_key(ages, "a")} ${map::is_empty(ages)} ${map::keys(ages).len()} ${map::values(ages).len()}")
}
"#;

    assert_eq!(run_source(source), Ok("true false 2 2".to_string()));
}

#[test]
fn functions_of_std_text_run() {
    let source = r#"
use std/text

pub fn main() {
    let text = "  Hello World  "
    let trimmed = text::trim(text)
    println("${text::to_upper(trimmed)} ${text::to_lower(trimmed)} ${text::contains(trimmed, "World")} ${text::starts_with(trimmed, "He")} ${text::ends_with(trimmed, "x")}")
    println("${text::split(trimmed, " ").len()} ${text::chars("abc").len()} ${text::replace(trimmed, "l", "L")} ${text::is_empty("")}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("HELLO WORLD hello world true true false\n2 3 HeLLo WorLd true".to_string())
    );
}

#[test]
fn function_of_std_list_is_passed_as_a_value() {
    let source = r#"
use std/list
use std/text

pub fn main() {
    println("${list::sort_by_key(["bb", "a"], text::trim).len()}")
}
"#;

    assert_eq!(run_source(source), Ok("2".to_string()));
}

#[test]
fn sum_of_a_list_of_texts_is_an_error() {
    let source = "use std/list\n\npub fn main() {\n    println(\"${list::sum([\"a\"])}\")\n}\n";

    assert_eq!(
        messages(source),
        [
            "`list::sum` requires `List<Int>`, `List<Float>`, or `List<Decimal>`, found `List<String>`"
        ]
    );
}

#[test]
fn base_keeps_len_push_pop_and_remove() {
    let source = r#"
pub fn main() {
    var items = [1]
    items.push(2)
    let last = items.pop() ?? 0
    var ages = {"a": 1}
    let removed = ages.remove("a") ?? 0
    println("${items.len()} ${last} ${ages.len()} ${removed} ${"abc".len()}")
}
"#;

    assert_eq!(run_source(source), Ok("1 2 0 1 3".to_string()));
}

#[test]
fn variable_named_text_may_be_passed_to_a_text_function() {
    let source = "use std/text\n\npub fn main() {\n    let text = \" a \"\n    println(\"${text::trim(text).len()}\")\n}\n";

    assert_eq!(run_source(source), Ok("1".to_string()));
}
