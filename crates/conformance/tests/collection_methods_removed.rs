//! The base keeps `len`, `push` and `pop` of a list, `len` and `remove` of a
//! map and `len` of a text. The rest of what a list, a map or a text can be
//! asked is added by `std/list`, `std/map` and `std/text`: without the
//! import a call is the ordinary "no method" error, and its help says which
//! module to import.

use rsc_conformance::check_source;

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn only_help(source: &str) -> String {
    let mut helps: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.help.unwrap_or_default())
        .collect();
    assert_eq!(helps.len(), 1, "{:?}", messages(source));
    helps.remove(0)
}

#[test]
fn method_of_std_list_without_the_import_is_unknown() {
    let source = "pub fn main() {\n    let prices = [1, 2]\n    println(\"${prices.sum()}\")\n}\n";

    assert_eq!(messages(source), ["type `List<Int>` has no method `sum`"]);
}

#[test]
fn help_of_a_method_of_std_list_names_the_module() {
    let source = "pub fn main() {\n    let prices = [1, 2]\n    println(\"${prices.sum()}\")\n}\n";

    assert_eq!(
        only_help(source),
        "`sum` comes from `std/list`: add `use std/list`"
    );
}

#[test]
fn help_of_a_method_of_std_map_names_the_module() {
    let source =
        "pub fn main() {\n    let ages = {\"a\": 1}\n    println(\"${ages.keys().len()}\")\n}\n";

    assert_eq!(
        only_help(source),
        "`keys` comes from `std/map`: add `use std/map`"
    );
}

#[test]
fn help_of_a_method_of_std_text_names_the_module() {
    let source = "pub fn main() {\n    let name = \" a \"\n    println(name.trim())\n}\n";

    assert_eq!(
        only_help(source),
        "`trim` comes from `std/text`: add `use std/text`"
    );
}

#[test]
fn the_same_name_on_another_type_names_that_types_module() {
    let source = "pub fn main() {\n    println(\"${\"a\".is_empty()} ${[1].is_empty()}\")\n}\n";

    assert_eq!(
        check_source(source)
            .into_iter()
            .map(|diagnostic| diagnostic.help.unwrap_or_default())
            .collect::<Vec<_>>(),
        [
            "`is_empty` comes from `std/text`: add `use std/text`",
            "`is_empty` comes from `std/list`: add `use std/list`"
        ]
    );
}

#[test]
fn a_file_that_imports_the_module_has_the_method() {
    let source = "use std/list\n\npub fn main() {\n    println(\"${[1, 2].sum()}\")\n}\n";

    assert_eq!(messages(source), Vec::<String>::new());
}
