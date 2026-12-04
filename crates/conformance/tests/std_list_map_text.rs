//! What a list, a map or a text can be asked beyond `len`, `push`, `pop` and
//! `remove` comes from `std/list`, `std/map` and `std/text`: methods that a
//! file has when it imports the module.

use rsc_conformance::{check_source, run_source};

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn methods_of_std_list_run() {
    let source = r#"
use std/list

struct Item {
    name: String,
    group: Int,
}

pub fn main() {
    let numbers = [3, 1, 2]
    let items = [Item { name: "a", group: 1 }, Item { name: "b", group: 2 }, Item { name: "c", group: 1 }]
    let groups = items.group_by(fn(item) { item.group })
    let sorted = numbers.sort_by(fn(a, b) { a - b })
    let by_key = numbers.sort_by_key(fn(n) { 0 - n })
    let total = numbers.fold(10, fn(acc, n) { acc + n })
    let found = numbers.find(fn(n) { n > 1 }) ?? 0
    println("${numbers.sum()} ${numbers.all(fn(n) { n > 0 })} ${numbers.any(fn(n) { n > 2 })} ${numbers.contains(2)} ${numbers.is_empty()}")
    println("${found} ${total} ${["x", "y"].join("-")} ${sorted[0] ?? 0} ${by_key[0] ?? 0} ${groups.len()}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("6 true true true false\n3 16 x-y 1 3 2".to_string())
    );
}

#[test]
fn methods_of_std_map_run() {
    let source = r#"
use std/map

pub fn main() {
    let ages = {"a": 1, "b": 2}
    println("${ages.contains_key("a")} ${ages.is_empty()} ${ages.keys().len()} ${ages.values().len()}")
}
"#;

    assert_eq!(run_source(source), Ok("true false 2 2".to_string()));
}

#[test]
fn methods_of_std_text_run() {
    let source = r#"
use std/text

pub fn main() {
    let trimmed = "  Hello World  ".trim()
    println("${trimmed.to_upper()} ${trimmed.to_lower()} ${trimmed.contains("World")} ${trimmed.starts_with("He")} ${trimmed.ends_with("x")}")
    println("${trimmed.split(" ").len()} ${"abc".chars().len()} ${trimmed.replace("l", "L")} ${"".is_empty()}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("HELLO WORLD hello world true true false\n2 3 HeLLo WorLd true".to_string())
    );
}

#[test]
fn sum_of_a_list_of_texts_is_an_error() {
    let source = "use std/list\n\npub fn main() {\n    println(\"${[\"a\"].sum()}\")\n}\n";

    assert_eq!(
        messages(source),
        [
            "`sum` is a method of `List<Int>`, `List<Float>` and `List<Decimal>`, not of `List<String>`"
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
fn split_with_an_empty_separator_compiles_and_fails_when_it_runs() {
    let source = "use std/text\n\nfn main() {\n    let parts = \"abc\".split(\"\")\n    println(\"${parts.len()}\")\n}\n";

    assert_eq!(
        (
            check_source(source).len(),
            run_source(source)
                .is_err_and(|error| error.contains("`split` needs a separator that is not empty"))
        ),
        (0, true)
    );
}
