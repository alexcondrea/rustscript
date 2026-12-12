//! An `if` without `else` has no value, and a function is never compared.

use rsc_conformance::check_source;

fn errors(source: &str) -> Vec<(String, String)> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

fn in_main(body: &str) -> String {
    format!(
        "fn side() -> Int {{\n    1\n}}\n\nfn take(n: Int) -> Int {{\n    n\n}}\n\nfn main() {{\n{body}\n}}\n"
    )
}

fn no_value() -> Vec<(String, String)> {
    vec![(
        "an `if` without `else` has no value".to_string(),
        "add `else { ... }`".to_string(),
    )]
}

fn not_compared() -> Vec<(String, String)> {
    vec![(
        "functions cannot be compared".to_string(),
        "compare the values the functions return".to_string(),
    )]
}

#[test]
fn if_without_else_in_a_let_is_an_error() {
    assert_eq!(
        errors(&in_main(
            "let c = true\nlet x = if c { 1 }\nprintln(\"${x}\")"
        )),
        no_value()
    );
}

#[test]
fn if_without_else_as_an_argument_is_an_error() {
    assert_eq!(
        errors(&in_main("let c = true\nprintln(\"${take(if c { 1 })}\")")),
        no_value()
    );
}

#[test]
fn if_without_else_as_a_returned_value_is_an_error() {
    let source =
        "fn pick(c: Bool) -> Int {\n    if c {\n        return if c { 1 }\n    }\n    2\n}\n";

    assert_eq!(errors(source), no_value());
}

#[test]
fn if_without_else_as_a_field_is_an_error() {
    let source =
        "struct P {\n    n: Int,\n}\n\nfn make(c: Bool) -> P {\n    P { n: if c { 1 } }\n}\n";

    assert_eq!(errors(source), no_value());
}

#[test]
fn if_without_else_ending_a_block_whose_value_is_used_is_an_error() {
    let source = "fn pick(c: Bool) -> Int {\n    let x = {\n        if c { 1 }\n    }\n    2\n}\n";

    assert_eq!(errors(source), no_value());
}

#[test]
fn if_without_else_as_a_statement_stays_allowed() {
    assert_eq!(
        errors(&in_main("let c = true\nif c { side() }\nprintln(\"done\")")),
        []
    );
}

#[test]
fn if_without_else_ending_an_outer_statement_if_stays_allowed() {
    assert_eq!(
        errors(&in_main(
            "let c = true\nif c { if c { side() } }\nprintln(\"done\")"
        )),
        []
    );
}

#[test]
fn if_without_else_ending_a_function_without_a_result_stays_allowed() {
    let source = "fn run(c: Bool) {\n    if c { println(\"x\") }\n}\n";

    assert_eq!(errors(source), []);
}

#[test]
fn if_without_else_ending_a_loop_body_stays_allowed() {
    assert_eq!(
        errors(&in_main("for i in 0..3 {\n    if i == 1 { side() }\n}")),
        []
    );
}

#[test]
fn comparing_two_functions_is_an_error() {
    assert_eq!(
        errors(&in_main(
            "let f = fn() { 1 }\nlet g = fn() { 1 }\nprintln(\"${f == g}\")"
        )),
        not_compared()
    );
}

#[test]
fn comparing_two_functions_with_not_equal_is_an_error() {
    assert_eq!(
        errors(&in_main("let f = fn() { 1 }\nprintln(\"${f != f}\")")),
        not_compared()
    );
}

#[test]
fn comparing_lists_that_hold_functions_is_an_error() {
    let body = "let f = fn() { 1 }\nlet a = [f]\nlet b = [f]\nprintln(\"${a == b}\")";

    assert_eq!(errors(&in_main(body)), not_compared());
}

#[test]
fn comparing_structs_that_hold_a_function_is_an_error() {
    let source = "struct H {\n    run: fn() -> Int,\n}\n\nfn main() {\n    let a = H { run: fn() { 1 } }\n    println(\"${a == a}\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn comparing_enums_that_hold_a_function_is_an_error() {
    let source = "enum E {\n    Call(fn() -> Int),\n    Idle,\n}\n\nfn main() {\n    let a = E::Idle\n    println(\"${a == a}\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn function_type_as_a_map_key_is_an_error() {
    let source = "fn main() {\n    let names: Map<fn() -> Int, String> = {}\n    println(\"${names.len()}\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn comparing_values_without_functions_is_fine() {
    assert_eq!(
        errors(&in_main("let a = [1, 2]\nprintln(\"${a == [1, 2]}\")")),
        []
    );
}

#[test]
fn if_without_else_as_a_child_of_an_element_stays_allowed() {
    let source = "pub fn Note(show: Bool) -> Html {\n    <p>${if show {\n        <b>\"x\"</b>\n    }}</p>\n}\n";

    assert_eq!(errors(source), []);
}

// --- functions in every place that compares ---

#[test]
fn list_contains_of_functions_is_an_error() {
    let source = "use std/list\n\nfn main() {\n    let f = fn() { 1 }\n    let fs = [f]\n    println(\"${fs.contains(f)}\")\n}\n";

    assert_eq!(
        errors(source),
        vec![(
            "`contains` needs `T: Equatable`, and `fn() -> Int` cannot be compared".to_string(),
            "compare the values the functions return".to_string()
        )]
    );
}

#[test]
fn list_contains_of_values_without_functions_is_fine() {
    let source =
        "use std/list\n\nfn main() {\n    let a = [1, 2]\n    println(\"${a.contains(2)}\")\n}\n";

    assert_eq!(errors(source), []);
}

#[test]
fn list_contains_of_a_struct_that_holds_a_function_is_an_error() {
    let source = "use std/list\n\nstruct H {\n    run: fn() -> Int,\n}\n\nfn main() {\n    let a = H { run: fn() { 1 } }\n    let hs = [a]\n    println(\"${hs.contains(a)}\")\n}\n";

    assert_eq!(
        errors(source),
        vec![(
            "`contains` needs `T: Equatable`, and `H` cannot be compared".to_string(),
            "compare the values the functions return".to_string()
        )]
    );
}

#[test]
fn map_contains_key_of_a_function_is_an_error() {
    let source = "use std/map\n\nfn empty<K>() -> Map<K, Int> {\n    {}\n}\n\nfn main() {\n    let f = fn() { 1 }\n    let m = empty()\n    println(\"${m.contains_key(f)}\")\n}\n";

    assert_eq!(
        errors(source),
        vec![(
            "`contains_key` needs `K: Equatable`, and `fn() -> Int` cannot be compared".to_string(),
            "compare the values the functions return".to_string()
        )]
    );
}

#[test]
fn map_remove_by_a_function_is_an_error() {
    let source = "fn empty<K>() -> Map<K, Int> {\n    {}\n}\n\nfn main() {\n    let f = fn() { 1 }\n    var m = empty()\n    println(\"${m.remove(f)}\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn map_index_by_a_function_is_an_error() {
    let source = "fn empty<K>() -> Map<K, Int> {\n    {}\n}\n\nfn main() {\n    let f = fn() { 1 }\n    let m = empty()\n    println(\"${m[f]}\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn map_index_assign_by_a_function_is_an_error() {
    let source = "fn empty<K>() -> Map<K, Int> {\n    {}\n}\n\nfn main() {\n    let f = fn() { 1 }\n    var m = empty()\n    m[f] = 1\n    println(\"ok\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn map_field_keyed_by_a_function_is_an_error() {
    let source = "struct Table {\n    names: Map<fn() -> Int, String>,\n}\n\nfn main() {\n    println(\"ok\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn map_field_keyed_by_a_struct_that_holds_a_function_is_an_error_wherever_it_is_declared() {
    let source = "struct Table {\n    names: Map<Key, String>,\n}\n\nstruct Key {\n    run: fn() -> Int,\n}\n\nfn main() {\n    println(\"ok\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn map_key_enum_that_holds_a_function_is_an_error_in_a_signature() {
    let source = "enum Key {\n    Call(fn() -> Int),\n    Idle,\n}\n\nfn count(names: Map<Key, String>) -> Int {\n    names.len()\n}\n\nfn main() {\n    println(\"ok\")\n}\n";

    assert_eq!(errors(source), not_compared());
}

#[test]
fn map_key_of_a_recursive_struct_without_functions_is_fine() {
    let source = "struct Node {\n    next: Node?,\n    id: Int,\n}\n\nfn count(names: Map<Node, String>) -> Int {\n    names.len()\n}\n\nfn main() {\n    println(\"ok\")\n}\n";

    assert_eq!(errors(source), []);
}

#[test]
fn group_by_a_function_is_an_error() {
    let source = "use std/list\n\nfn main() {\n    let ns = [1, 2]\n    let groups = ns.group_by(fn(n) { fn() { n } })\n    println(\"${groups.len()}\")\n}\n";

    assert_eq!(
        errors(source),
        vec![(
            "`group_by` needs `K: Equatable`, and `fn() -> Int` cannot be compared".to_string(),
            "compare the values the functions return".to_string()
        )]
    );
}

const NAMED: &str = "interface Named {\n    fn name(self) -> String\n}\n\nstruct F {\n    n: Int,\n}\n\nimpl Named for F {\n    fn name(self) -> String {\n        \"f\"\n    }\n}\n";

fn interface_not_compared() -> Vec<(String, String)> {
    vec![(
        "interface values cannot be compared".to_string(),
        "compare what a method of `Named` returns, as in `a.name() == b.name()`".to_string(),
    )]
}

#[test]
fn equals_on_interface_values_is_an_error() {
    let source = format!(
        "{NAMED}\nfn main() {{\n    let a: Named = F {{ n: 1 }}\n    let b: Named = F {{ n: 1 }}\n    println(\"${{a == b}}\")\n}}\n"
    );

    assert_eq!(errors(&source), interface_not_compared());
}

#[test]
fn equals_on_lists_of_interface_values_is_an_error() {
    let source = format!(
        "{NAMED}\nfn main() {{\n    let a: List<Named> = [F {{ n: 1 }}]\n    let b: List<Named> = [F {{ n: 1 }}]\n    println(\"${{a == b}}\")\n}}\n"
    );

    assert_eq!(errors(&source), interface_not_compared());
}

#[test]
fn an_interface_is_not_an_equatable_argument() {
    let source = format!(
        "{NAMED}\nfn eq<T: Equatable>(a: T, b: T) -> Bool {{\n    a == b\n}}\n\nfn main() {{\n    let a: Named = F {{ n: 1 }}\n    println(\"${{eq(a, a)}}\")\n}}\n"
    );

    assert_eq!(
        errors(&source),
        vec![(
            "`eq` needs `T: Equatable`, and `Named` cannot be compared".to_string(),
            "compare what a method of `Named` returns, as in `a.name() == b.name()`".to_string(),
        )]
    );
}

#[test]
fn comparing_what_an_interface_method_returns_is_fine() {
    let source = format!(
        "{NAMED}\nfn main() {{\n    let a: Named = F {{ n: 1 }}\n    let b: Named = F {{ n: 2 }}\n    println(\"${{a.name() == b.name()}}\")\n}}\n"
    );

    assert_eq!(errors(&source), []);
}
