//! A thing is written one way. A second spelling that another language has is
//! one error whose help shows the one way, and a method of the same name on a
//! type the program declares stays legal.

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

fn message_and_help(source: &str) -> (Vec<String>, String) {
    (messages(source), only_help(source))
}

const NO_VALUE_HELP: &str = "the type of \"no value\" is written `()`: `-> Result<(), Error>`; a function that returns nothing needs no `->` at all";

#[test]
fn unit_as_a_type_name_points_to_the_empty_parentheses() {
    let source = r#"
pub fn save(name: String) -> Result<Unit, String> {
    Ok(())
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["unknown type `Unit`".to_string()],
            NO_VALUE_HELP.to_string()
        )
    );
}

#[test]
fn void_gets_the_same_help_as_unit() {
    let source = "pub fn log_it(line: String) -> void {\n}\n";

    assert_eq!(only_help(source), NO_VALUE_HELP);
}

#[test]
fn empty_parentheses_and_no_return_type_compile() {
    let source = r#"
pub fn save(name: String) -> Result<(), String> {
    Ok(())
}

pub fn log_it(line: String) {
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn struct_called_unit_is_still_a_type() {
    let source = r#"
pub struct Unit { pub label: String }

pub fn label(unit: Unit) -> String {
    unit.label
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn mismatch_with_no_value_prints_the_empty_parentheses() {
    let source = r#"
pub fn log_it(line: String) {
}

pub fn main() -> Int {
    log_it("a")
}
"#;

    assert_eq!(
        messages(source),
        vec!["type mismatch: expected `Int`, found `()`"]
    );
}

fn text_of(declaration: &str, receiver: &str) -> (Vec<String>, String) {
    let source =
        format!("pub fn main() -> String {{\n    {declaration}\n    {receiver}.to_string()\n}}\n");
    message_and_help(&source)
}

#[test]
fn to_string_on_an_int_points_to_interpolation() {
    assert_eq!(
        text_of("let count = 3", "count"),
        (
            vec!["type `Int` has no method `to_string`".to_string()],
            "a value becomes text by interpolation: `\"${count}\"`".to_string()
        )
    );
}

#[test]
fn to_string_on_a_decimal_a_float_and_a_bool_get_the_same_help() {
    let helps = [
        text_of("let price = 19.99d", "price").1,
        text_of("let ratio = 0.5", "ratio").1,
        text_of("let done = true", "done").1,
    ];

    assert_eq!(
        helps,
        [
            "a value becomes text by interpolation: `\"${price}\"`",
            "a value becomes text by interpolation: `\"${ratio}\"`",
            "a value becomes text by interpolation: `\"${done}\"`",
        ]
    );
}

#[test]
fn to_string_on_a_string_says_there_is_nothing_to_convert() {
    assert_eq!(
        text_of("let name = \"Ada\"", "name"),
        (
            vec!["type `String` has no method `to_string`".to_string()],
            "`name` is already a `String`, there is nothing to convert: write `name`".to_string()
        )
    );
}

#[test]
fn interpolation_named_in_the_to_string_help_compiles() {
    let source = r#"
pub fn main() -> String {
    let count = 3
    let price = 19.99d
    "${count} ${price} ${true} ${0.5}"
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn to_string_method_of_a_struct_is_still_legal() {
    let source = r#"
pub struct Money { pub cents: Int }

impl Money {
    pub fn to_string(self) -> String {
        "${self.cents} ct"
    }
}

pub fn main() -> String {
    Money { cents: 5 }.to_string()
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

fn with_a_map_and_a_list(expression: &str) -> (Vec<String>, String) {
    let source = format!(
        r#"
pub fn main() -> Int {{
    var totals: Map<String, Int> = {{}}
    totals["a"] = 1
    let scores = [1, 2, 3]
    let name = "a"
    let value = {expression}
    1
}}
"#
    );
    message_and_help(&source)
}

#[test]
fn get_on_a_map_points_to_the_index() {
    assert_eq!(
        with_a_map_and_a_list("totals.get(name)"),
        (
            vec!["type `Map<String, Int>` has no method `get`".to_string()],
            "a map is read with an index: `totals[name]` is a `V?`, `None` when the key is missing (`totals[name] ?? fallback`, or `let Some(value) = totals[name] else { return ... }`)".to_string()
        )
    );
}

#[test]
fn get_on_a_list_points_to_the_index() {
    assert_eq!(
        with_a_map_and_a_list("scores.get(0)"),
        (
            vec!["type `List<Int>` has no method `get`".to_string()],
            "a list is read with an index: `scores[0]` is a `T?`, `None` when the index is out of range (`scores[0] ?? fallback`, or `let Some(item) = scores[0] else { return ... }`)".to_string()
        )
    );
}

#[test]
fn indexes_named_in_the_get_helps_compile() {
    let source = r#"
pub fn main() -> Int {
    var totals: Map<String, Int> = {}
    totals["a"] = 1
    let scores = [1, 2, 3]
    let Some(first) = scores[0] else { return 0 }
    let Some(total) = totals["a"] else { return 0 }
    first + total + (totals["b"] ?? 0) + (scores[9] ?? 0)
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn get_and_insert_methods_of_a_struct_are_still_legal() {
    let source = r#"
pub struct Shelf { pub books: List<String> }

impl Shelf {
    pub fn get(self, position: Int) -> String {
        self.books[position] ?? ""
    }

    pub fn insert(mut self, title: String) {
        self.books.push(title)
    }
}

pub fn main() -> String {
    var shelf = Shelf { books: [] }
    shelf.insert("Dune")
    shelf.get(0)
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn insert_on_a_map_points_to_the_index_assignment() {
    let source = r#"
pub fn main() -> Int {
    var totals: Map<String, Int> = {}
    let name = "a"
    let count = 2
    totals.insert(name, count)
    totals.len()
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["type `Map<String, Int>` has no method `insert`".to_string()],
            "a map is written with an index: `totals[name] = count` adds the key or replaces its value (`totals` must be a `var`)".to_string()
        )
    );
}

#[test]
fn index_assignment_named_in_the_insert_help_compiles() {
    let source = r#"
pub fn main() -> Int {
    var totals: Map<String, Int> = {}
    let name = "a"
    let count = 2
    totals[name] = count
    totals.len()
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

fn walk(header: &str) -> (Vec<String>, String) {
    let source = format!(
        r#"
pub fn main() -> Int {{
    var totals: Map<String, Int> = {{}}
    totals["a"] = 1
    var count = 0
    {header} {{
        count += 1
    }}
    count
}}
"#
    );
    message_and_help(&source)
}

#[test]
fn loop_over_the_keys_of_a_map_points_to_the_pair_loop() {
    assert_eq!(
        walk("for name in totals.keys()"),
        (
            vec!["a map is walked directly, not through `keys()`".to_string()],
            "`for (key, value) in totals { ... }` visits every key with its value, in insertion order; here that is `for (name, _) in totals { ... }`, where `_` leaves the values unnamed".to_string()
        )
    );
}

#[test]
fn loop_over_the_values_of_a_map_points_to_the_pair_loop() {
    assert_eq!(
        walk("for total in totals.values()"),
        (
            vec!["a map is walked directly, not through `values()`".to_string()],
            "`for (key, value) in totals { ... }` visits every key with its value, in insertion order; here that is `for (_, total) in totals { ... }`, where `_` leaves the keys unnamed".to_string()
        )
    );
}

#[test]
fn list_built_by_a_loop_over_the_keys_is_rejected_too() {
    let source = r#"
pub fn main() -> List<String> {
    var totals: Map<String, Int> = {}
    totals["a"] = 1
    for name in totals.keys() { "${name}!" }
}
"#;

    assert_eq!(
        messages(source),
        vec!["a map is walked directly, not through `keys()`"]
    );
}

#[test]
fn keys_and_values_outside_a_loop_header_are_lists() {
    let source = r#"
pub fn main() -> String {
    var totals: Map<String, Int> = {}
    totals["a"] = 1
    let names = totals.keys()
    var seen = 0
    for name in names {
        seen += name.len()
    }
    "${totals.keys().join(",")} ${totals.values().sum()} ${seen}"
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn keys_method_of_a_struct_can_be_looped_over() {
    let source = r#"
pub struct Ring { pub labels: List<String> }

impl Ring {
    pub fn keys(self) -> List<String> {
        self.labels
    }
}

pub fn main() -> Int {
    let ring = Ring { labels: ["a", "b"] }
    var count = 0
    for label in ring.keys() {
        count += label.len()
    }
    count
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}
