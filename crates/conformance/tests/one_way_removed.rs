//! Second spellings and forms without an effect that only the type checker
//! can tell: each one is one error whose help shows the one way. The same
//! forms the formatter rewrites are in `one_spelling.rs`.

use rsc_conformance::check_source;

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

/// The message and the help of the one diagnostic of `source`.
fn only(source: &str) -> (String, String) {
    let mut diagnostics = check_source(source);
    assert_eq!(
        diagnostics.len(),
        1,
        "{:#?}",
        diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<Vec<_>>()
    );
    let diagnostic = diagnostics.remove(0);
    (diagnostic.message, diagnostic.help.unwrap_or_default())
}

fn accepted(source: &str) {
    let messages: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages, Vec::<String>::new());
}

const POINT: &str = "struct Point {\n    x: Int,\n    y: Int,\n}\n\n";

// --- a struct is built with braces ---

#[test]
fn struct_built_like_a_call_with_positional_arguments_is_one_error() {
    let source = format!("{POINT}fn make() -> Point {{\n    Point(1, 2)\n}}\n");

    assert_eq!(
        only(&source),
        pair(
            "a struct value is built with braces, not like a call",
            "write `Point { x: 1, y: 2 }`"
        )
    );
}

#[test]
fn struct_built_like_a_call_with_named_arguments_is_one_error() {
    let source = format!("{POINT}fn make() -> Point {{\n    Point(y: 2, x: 1)\n}}\n");

    assert_eq!(
        only(&source),
        pair(
            "a struct value is built with braces, not like a call",
            "write `Point { y: 2, x: 1 }`"
        )
    );
}

#[test]
fn struct_built_with_braces_is_accepted() {
    accepted(&format!(
        "{POINT}fn make() -> Point {{\n    Point {{ x: 1, y: 2 }}\n}}\n"
    ));
}

// --- a variant without data takes no parentheses ---

#[test]
fn variant_without_data_called_in_an_expression_is_one_error() {
    let source = "enum Status {\n    Open,\n    Closed,\n}\n\nfn start() -> Status {\n    Status::Open()\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a variant without data is written without `()`",
            "write `Status::Open`"
        )
    );
}

// --- a variant in a pattern is written with its enum ---

#[test]
fn bare_variant_in_a_pattern_is_one_error() {
    let source = "enum Status {\n    Open,\n    Closed,\n}\n\nfn code(status: Status) -> Int {\n    match status {\n        Open => 1,\n        Status::Closed => 2,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a variant in a pattern is written with its enum",
            "write `Status::Open`"
        )
    );
}

#[test]
fn bare_variant_with_data_in_a_pattern_is_one_error() {
    let source = "enum Shape {\n    Circle(Int),\n    Dot,\n}\n\nfn size(shape: Shape) -> Int {\n    match shape {\n        Circle(radius) => radius,\n        Shape::Dot => 0,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a variant in a pattern is written with its enum",
            "write `Shape::Circle`"
        )
    );
}

#[test]
fn some_none_ok_and_err_stay_bare_in_a_pattern() {
    accepted(
        "fn first(items: List<Int>) -> Int {\n    match items[0] {\n        Some(item) => item,\n        None => 0,\n    }\n}\n\nfn value(answer: Result<Int, String>) -> Int {\n    match answer {\n        Ok(number) => number,\n        Err(_) => 0,\n    }\n}\n",
    );
}

// --- a comparison with true or false ---

#[test]
fn comparison_with_false_is_one_error() {
    let source = "fn open(done: Bool) -> Bool {\n    done == false\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a comparison with `true` or `false` is written without it",
            "write `!done`"
        )
    );
}

#[test]
fn comparison_with_true_is_one_error() {
    let source = "fn open(done: Bool) -> Bool {\n    done == true\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a comparison with `true` or `false` is written without it",
            "write `done`"
        )
    );
}

#[test]
fn comparison_with_the_literal_in_front_is_one_error() {
    let source = "fn open(done: Bool) -> Bool {\n    false != done\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a comparison with `true` or `false` is written without it",
            "write `done`"
        )
    );
}

#[test]
fn comparison_of_a_longer_condition_with_false_is_grouped_in_the_help() {
    let source = "fn small(n: Int) -> Bool {\n    (n > 5) == false\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a comparison with `true` or `false` is written without it",
            "write `!(n > 5)`"
        )
    );
}

#[test]
fn comparison_of_two_conditions_is_accepted() {
    accepted("fn same(a: Bool, b: Bool) -> Bool {\n    a == b\n}\n");
}

// --- print and println take one String ---

#[test]
fn println_of_a_number_is_one_error() {
    let source = "fn main() {\n    let count = 3\n    println(count)\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`println` takes a `String`, found `Int`",
            "write `println(\"${count}\")`"
        )
    );
}

#[test]
fn print_of_a_list_is_one_error() {
    let source = "fn main() {\n    let items = [1, 2]\n    print(items)\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`print` takes a `String`, found `List<Int>`",
            "write `print(\"${items}\")`"
        )
    );
}

#[test]
fn println_with_several_arguments_is_one_error() {
    let source = "fn main() {\n    println(\"a\", 1, true)\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`println` takes exactly one `String`",
            "write `println(\"a ${1} ${true}\")`"
        )
    );
}

#[test]
fn println_without_an_argument_is_one_error() {
    let source = "fn main() {\n    println()\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`println` takes exactly one `String`",
            "write `println(\"\")`"
        )
    );
}

#[test]
fn println_of_a_string_and_of_an_interpolation_are_accepted() {
    accepted(
        "fn main() {\n    let name = \"Ada\"\n    println(name)\n    println(\"${1 + 1} done\")\n}\n",
    );
}

// --- clone does nothing ---

#[test]
fn clone_of_a_list_is_one_error() {
    let source = "fn copy(items: List<Int>) -> List<Int> {\n    items.clone()\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`clone` does nothing: values are copied when they are changed",
            "write `items`"
        )
    );
}

#[test]
fn clone_of_a_struct_is_one_error() {
    let source = format!("{POINT}fn copy(point: Point) -> Point {{\n    point.clone()\n}}\n");

    assert_eq!(
        only(&source),
        pair(
            "`clone` does nothing: values are copied when they are changed",
            "write `point`"
        )
    );
}

#[test]
fn clone_method_of_a_declared_type_is_still_legal() {
    accepted(
        "struct Stamp {\n    n: Int,\n}\n\nimpl Stamp {\n    fn clone(self) -> Stamp {\n        Stamp { n: self.n + 1 }\n    }\n}\n\nfn main() {\n    let stamp = Stamp { n: 1 }\n    println(\"${stamp.clone().n}\")\n}\n",
    );
}
