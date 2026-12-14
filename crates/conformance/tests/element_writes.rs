//! Changing an element in place: `cs[0].n = 5`, `m["a"][0] = 3`,
//! `grid[1][2] = 7` and `cs[0].inc()` on a `var`, with copy-on-write kept.

use rsc_conformance::{check_source, run_source};

const ITEMS: &str = "struct C { n: Int }\n\nimpl C {\n    fn inc(mut self) {\n        self.n += 1\n    }\n}\n\nstruct Bag { items: List<C> }\n\n";

fn run(body: &str) -> String {
    run_source(&format!("{ITEMS}fn main() {{\n{body}\n}}\n"))
        .unwrap_or_else(|error| error)
        .trim()
        .to_string()
}

fn errors(body: &str) -> Vec<(String, String)> {
    check_source(&format!("{ITEMS}fn main() {{\n{body}\n}}\n"))
        .into_iter()
        .map(|e| (e.message, e.help.unwrap_or_default()))
        .collect()
}

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

#[test]
fn a_field_of_an_element_is_assigned() {
    assert_eq!(
        run("var cs = [C { n: 1 }]\ncs[0].n = 5\nprintln(\"${cs[0]?.n}\")"),
        "Some(5)"
    );
}

#[test]
fn a_field_of_an_element_is_changed_with_plus_assign() {
    assert_eq!(
        run("var cs = [C { n: 1 }]\ncs[0].n += 1\nprintln(\"${cs[0]?.n}\")"),
        "Some(2)"
    );
}

#[test]
fn an_element_of_a_list_in_a_map_is_assigned() {
    assert_eq!(
        run("var m: Map<String, List<Int>> = {\"a\": [1, 2]}\nm[\"a\"][0] = 3\nprintln(\"${m}\")"),
        "{\"a\": [3, 2]}"
    );
}

#[test]
fn an_element_of_a_grid_is_assigned() {
    assert_eq!(
        run("var grid = [[0, 0, 0], [0, 0, 0]]\ngrid[1][2] = 7\nprintln(\"${grid}\")"),
        "[[0, 0, 0], [0, 0, 7]]"
    );
}

#[test]
fn an_element_of_a_list_in_a_field_is_assigned() {
    assert_eq!(
        run(
            "var p = Bag { items: [C { n: 1 }, C { n: 2 }] }\np.items[1] = C { n: 9 }\nprintln(\"${p.items[1]?.n}\")"
        ),
        "Some(9)"
    );
}

#[test]
fn a_mut_self_method_changes_an_element() {
    assert_eq!(
        run("var cs = [C { n: 1 }]\ncs[0].inc()\nprintln(\"${cs[0]?.n}\")"),
        "Some(2)"
    );
}

#[test]
fn a_mut_self_method_changes_a_value_of_a_map() {
    assert_eq!(
        run(
            "var m: Map<String, C> = {\"a\": C { n: 1 }}\nm[\"a\"].inc()\nprintln(\"${m[\"a\"]?.n}\")"
        ),
        "Some(2)"
    );
}

#[test]
fn a_list_in_a_list_grows_in_place() {
    assert_eq!(
        run("var grid = [[1], [2]]\ngrid[1].push(7)\nprintln(\"${grid}\")"),
        "[[1], [2, 7]]"
    );
}

#[test]
fn a_mut_self_method_inside_a_mut_self_method_changes_the_field_element() {
    let source = "struct C { n: Int }\nimpl C {\n    fn inc(mut self) {\n        self.n += 1\n    }\n}\nstruct Bag { items: List<C> }\nimpl Bag {\n    fn bump(mut self) {\n        self.items[0].inc()\n        self.items[0].n += 10\n    }\n}\nfn main() {\n    var b = Bag { items: [C { n: 1 }] }\n    b.bump()\n    println(\"${b.items[0]?.n}\")\n}\n";
    assert_eq!(run_source(source).unwrap_or_else(|e| e).trim(), "Some(12)");
}

#[test]
fn reading_an_element_stays_optional() {
    assert_eq!(
        errors("let cs = [C { n: 1 }]\nprintln(\"${cs[0].n}\")"),
        vec![pair("type `C?` has no field `n`", "")]
    );
}

#[test]
fn a_missing_index_on_the_way_is_a_runtime_error() {
    let out = run("var cs = [C { n: 1 }, C { n: 2 }]\ncs[5].n = 1");
    assert_eq!(out, "index 5 is out of bounds for a list of length 2");
}

#[test]
fn a_missing_key_on_the_way_is_a_runtime_error() {
    let out = run("var m: Map<String, List<Int>> = {}\nm[\"a\"][0] = 1");
    assert_eq!(out, "key \"a\" is not in the map");
}

#[test]
fn a_missing_index_in_a_method_call_is_a_runtime_error() {
    let out = run("var cs = [C { n: 1 }]\ncs[3].inc()");
    assert_eq!(out, "index 3 is out of bounds for a list of length 1");
}

#[test]
fn the_last_step_on_a_map_still_inserts() {
    assert_eq!(
        run("var m: Map<String, Int> = {}\nm[\"a\"] = 1\nprintln(\"${m}\")"),
        "{\"a\": 1}"
    );
}

#[test]
fn plus_assign_on_a_map_entry_keeps_its_error() {
    assert_eq!(
        errors("var m: Map<String, Int> = {}\nm[\"a\"] += 1"),
        vec![pair(
            "`+=` cannot change an element: `m[\"a\"]` is an `Int?`, `None` when the key is missing",
            "give the missing element a start value: `m[\"a\"] = (m[\"a\"] ?? 0) + 1`"
        )]
    );
}

#[test]
fn a_let_list_cannot_change_its_elements() {
    assert_eq!(
        errors("let cs = [C { n: 1 }]\ncs[0].n = 5"),
        vec![pair(
            "`cs` is a `let`, so its elements cannot change",
            "declare it with `var cs = …`"
        )]
    );
}

#[test]
fn a_let_list_cannot_change_an_element_with_a_method() {
    assert_eq!(
        errors("let cs = [C { n: 1 }]\ncs[0].inc()"),
        vec![pair(
            "`cs` is a `let`, so its elements cannot change",
            "declare it with `var cs = …`"
        )]
    );
}

#[test]
fn an_optional_chain_is_read_only() {
    let source = "struct U { name: String }\nfn main() {\n    var user: U? = Some(U { name: \"a\" })\n    user?.name = \"b\"\n}\n";
    let found: Vec<(String, String)> = check_source(source)
        .into_iter()
        .map(|e| (e.message, e.help.unwrap_or_default()))
        .collect();
    assert_eq!(
        found,
        vec![pair(
            "an optional chain is read only",
            "read the value with `let Some(value) = user else { return }`, change `value`, and write it back with `user = Some(value)`"
        )]
    );
}

#[test]
fn a_copy_of_a_list_does_not_see_a_change_of_an_element() {
    assert_eq!(
        run("var a = [C { n: 1 }]\nlet b = a\na[0].n = 5\nprintln(\"${b[0]?.n} ${a[0]?.n}\")"),
        "Some(1) Some(5)"
    );
}

#[test]
fn a_copy_of_a_map_does_not_see_a_change_of_an_element() {
    assert_eq!(
        run(
            "var a: Map<String, C> = {\"k\": C { n: 1 }}\nlet b = a\na[\"k\"].inc()\nprintln(\"${b[\"k\"]?.n} ${a[\"k\"]?.n}\")"
        ),
        "Some(1) Some(2)"
    );
}

#[test]
fn a_copy_of_nested_lists_does_not_see_a_change() {
    assert_eq!(
        run("var a = [[1, 2], [3]]\nlet b = a\na[0][1] = 9\nprintln(\"${b} ${a}\")"),
        "[[1, 2], [3]] [[1, 9], [3]]"
    );
}

#[test]
fn a_closure_keeps_the_value_it_captured() {
    assert_eq!(
        run(
            "var a = [C { n: 1 }]\nlet read = fn() -> Int { a[0]?.n ?? 0 }\na[0].n = 5\nprintln(\"${read()} ${a[0]?.n}\")"
        ),
        "1 Some(5)"
    );
}

#[test]
fn a_field_that_holds_a_list_copies_on_write() {
    assert_eq!(
        run(
            "var p = Bag { items: [C { n: 1 }] }\nlet q = p\np.items[0].n = 5\nprintln(\"${q.items[0]?.n} ${p.items[0]?.n}\")"
        ),
        "Some(1) Some(5)"
    );
}

fn read_only(text: &str, write_back: &str) -> Vec<(String, String)> {
    vec![pair(
        "an optional chain is read only",
        &format!(
            "read the value with `let Some(value) = {text} else {{ return }}`, change `value`, and write it back with `{write_back}`"
        ),
    )]
}

#[test]
fn a_mut_self_call_through_an_optional_chain_is_read_only() {
    assert_eq!(
        errors("var o: C? = Some(C { n: 1 })\no?.inc()\nprintln(\"done\")"),
        read_only("o", "o = Some(value)")
    );
}

#[test]
fn a_mut_self_call_through_an_optional_element_is_read_only() {
    assert_eq!(
        errors("var cs = [C { n: 1 }]\ncs[0]?.inc()\nprintln(\"done\")"),
        read_only("cs[0]", "cs[0] = value")
    );
}

#[test]
fn a_mut_self_call_through_an_optional_field_is_read_only() {
    let source = format!(
        "{ITEMS}struct W {{ c: C? }}\n\nfn main() {{\n    var w = W {{ c: Some(C {{ n: 1 }}) }}\n    w.c?.inc()\n    println(\"done\")\n}}\n"
    );
    let found: Vec<(String, String)> = check_source(&source)
        .into_iter()
        .map(|e| (e.message, e.help.unwrap_or_default()))
        .collect();
    assert_eq!(found, read_only("w.c", "w.c = Some(value)"));
}

#[test]
fn a_push_through_an_optional_chain_is_read_only() {
    assert_eq!(
        errors("var xs: List<Int>? = Some([1])\nxs?.push(2)\nprintln(\"done\")"),
        read_only("xs", "xs = Some(value)")
    );
}

#[test]
fn a_reading_method_through_an_optional_chain_is_fine() {
    assert_eq!(
        run("let cs = [C { n: 1 }]\nprintln(\"${cs[0]?.n ?? 0}\")"),
        "1"
    );
}

#[test]
fn a_mut_self_call_on_a_returned_value_asks_for_a_var() {
    let source = format!(
        "{ITEMS}fn mk() -> C {{\n    C {{ n: 1 }}\n}}\n\nfn main() {{\n    mk().inc()\n    println(\"done\")\n}}\n"
    );
    let found: Vec<(String, String)> = check_source(&source)
        .into_iter()
        .map(|e| (e.message, e.help.unwrap_or_default()))
        .collect();
    assert_eq!(
        found,
        vec![pair(
            "`inc` is a `mut self` method, so it needs a `var` or a field or element of one",
            "keep the value in a `var` first: `var value = mk()`, then `value.inc()`"
        )]
    );
}
