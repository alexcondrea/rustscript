//! The base changes a list with `for` only: a list has no `map` or `filter`
//! method. A function of a package or of the program itself named `map` or
//! `filter` that takes a list and a function compiles and runs, and the
//! linter advises `for` where it is defined and where it is called.

use rsc_conformance::{ProjectFixture, check_source};

const MESSAGE: &str = "the usual way to change a list is `for`";

const LISTS_TOML: &str = "[package]\nname = \"lists\"\nversion = \"0.1.0\"\nkind = \"pure\"\n";
const APP_WITH_LISTS: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\nlists = { path = \"../lists\" }\n";
const LISTS: &str = "pub fn map(items: List<Int>, change: fn(Int) -> Int) -> List<Int> {\n    for item in items {\n        change(item)\n    }\n}\n\npub fn filter(items: List<Int>, keep: fn(Int) -> Bool) -> List<Int> {\n    for item in items {\n        if !keep(item) {\n            continue\n        }\n        item\n    }\n}\n\npub fn first_of(items: List<Int>) -> Int {\n    items[0] ?? 0\n}\n";

fn project(main: &str) -> ProjectFixture {
    ProjectFixture::new(&[
        ("app/rsc.toml", APP_WITH_LISTS),
        ("app/src/main.rsx", main),
        ("lists/rsc.toml", LISTS_TOML),
        ("lists/src/lists.rsx", LISTS),
    ])
}

fn helps(fixture: &ProjectFixture) -> Vec<String> {
    fixture
        .warnings()
        .into_iter()
        .map(|warning| {
            assert_eq!(warning.message, MESSAGE);
            warning.help.unwrap_or_default()
        })
        .collect()
}

fn error_messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn map_on_a_base_list_is_an_unknown_method() {
    assert_eq!(
        error_messages(
            "fn main() {\n    let doubled = [1, 2].map(fn(x) { x * 2 })\n    println(\"${doubled.len()}\")\n}\n"
        ),
        ["type `List<Int>` has no method `map`"]
    );
}

#[test]
fn filter_on_a_base_list_is_an_unknown_method() {
    assert_eq!(
        error_messages(
            "fn main() {\n    let kept = [1, 2].filter(fn(x) { x > 1 })\n    println(\"${kept.len()}\")\n}\n"
        ),
        ["type `List<Int>` has no method `filter`"]
    );
}

#[test]
fn call_of_a_map_function_of_a_package_warns_and_runs() {
    let fixture = project(
        "use lists\nuse std/list\n\nfn main() {\n    let doubled = lists::map([1, 2, 3], fn(x) { x * 2 })\n    println(\"${doubled.len()} ${doubled.sum()}\")\n}\n",
    );

    assert_eq!(
        (
            fixture.check().len(),
            helps(&fixture)[0].clone(),
            fixture.run()
        ),
        (
            0,
            "write `for x in items { x * 2 }` instead of calling `map`".to_string(),
            Ok("3 12".to_string())
        )
    );
}

#[test]
fn call_of_a_filter_function_of_a_package_warns_and_runs() {
    let fixture = project(
        "use lists\n\nfn main() {\n    let items = [1, 2, 3]\n    let kept = lists::filter(items, fn(x) { x > 1 })\n    println(\"${kept.len()}\")\n}\n",
    );

    assert_eq!(
        (
            fixture.check().len(),
            helps(&fixture)[0].clone(),
            fixture.run()
        ),
        (
            0,
            "write `for x in items { if !(x > 1) { continue } x }` instead of calling `filter`"
                .to_string(),
            Ok("2".to_string())
        )
    );
}

#[test]
fn call_with_a_named_function_names_the_call_in_the_help() {
    let fixture = project(
        "use lists\n\nfn double(n: Int) -> Int {\n    n * 2\n}\n\nfn main() {\n    let items = [1, 2]\n    let doubled = lists::map(items, double)\n    println(\"${doubled.sum()}\")\n}\n",
    );

    assert_eq!(
        helps(&fixture)[0],
        "write `for x in items { double(x) }` instead of calling `map`"
    );
}

#[test]
fn definition_in_a_dependency_gives_the_app_no_warning() {
    let fixture =
        project("use lists\n\nfn main() {\n    println(\"${lists::first_of([4])}\")\n}\n");

    assert_eq!(
        (fixture.check().len(), helps(&fixture).len(), fixture.run()),
        (0, 0, Ok("4".to_string()))
    );
}

#[test]
fn definition_in_the_program_itself_warns_where_it_is_defined_and_called() {
    let fixture = ProjectFixture::new(&[(
        "app/src/main.rsx",
        "use std/list\n\nfn map(items: List<Int>, change: fn(Int) -> Int) -> List<Int> {\n    for item in items {\n        change(item)\n    }\n}\n\nfn main() {\n    let doubled = map([1, 2], fn(x) { x * 2 })\n    println(\"${doubled.sum()}\")\n}\n",
    )]);

    assert_eq!(
        (fixture.check().len(), helps(&fixture).len(), fixture.run()),
        (0, 2, Ok("6".to_string()))
    );
}

#[test]
fn function_named_map_without_a_list_or_without_a_function_is_not_advised_against() {
    let fixture = ProjectFixture::new(&[(
        "app/src/main.rsx",
        "fn map(name: String, change: fn(String) -> String) -> String {\n    change(name)\n}\n\nfn filter(items: List<Int>) -> List<Int> {\n    items\n}\n\nfn main() {\n    println(\"${map(\"a\", fn(s) { s })} ${filter([1]).len()}\")\n}\n",
    )]);

    assert_eq!(fixture.warnings().len(), 0);
}

#[test]
fn function_with_another_name_that_takes_a_list_and_a_function_is_not_advised_against() {
    let fixture = ProjectFixture::new(&[(
        "app/src/main.rsx",
        "use std/list\n\nfn each_twice(items: List<Int>, change: fn(Int) -> Int) -> List<Int> {\n    for item in items {\n        change(change(item))\n    }\n}\n\nfn main() {\n    println(\"${each_twice([1], fn(x) { x + 1 }).sum()}\")\n}\n",
    )]);

    assert_eq!(fixture.warnings().len(), 0);
}

#[test]
fn method_named_map_with_a_list_and_a_function_warns_where_it_is_defined_and_called() {
    let fixture = ProjectFixture::new(&[(
        "app/src/main.rsx",
        "use std/list\n\nstruct Tools {\n    n: Int,\n}\n\nimpl Tools {\n    fn map(self, items: List<Int>, change: fn(Int) -> Int) -> List<Int> {\n        for item in items {\n            change(item)\n        }\n    }\n}\n\nfn main() {\n    let tools = Tools { n: 1 }\n    let doubled = tools.map([1, 2], fn(x) { x * 2 })\n    println(\"${doubled.sum()}\")\n}\n",
    )]);

    assert_eq!(
        (fixture.check().len(), helps(&fixture).len(), fixture.run()),
        (0, 2, Ok("6".to_string()))
    );
}
