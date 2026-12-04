//! Second spellings and forms without an effect that only the type checker
//! can tell: each one is one error or, when the program is valid, one warning
//! of the phase `lint`, and its help shows the one way. The same forms the
//! formatter rewrites are in `one_spelling.rs`.

use rsc_conformance::{check_source, run_source, warnings_of_source};
use rsc_diagnostics::Severity;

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

/// The message and the help of the one warning of `source`, which checks
/// without an error and runs when it has a `main`.
fn only_warning(source: &str) -> (String, String) {
    let errors: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(errors, Vec::<String>::new());
    let mut warnings = warnings_of_source(source);
    assert_eq!(
        warnings.len(),
        1,
        "{:#?}",
        warnings
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<Vec<_>>()
    );
    let warning = warnings.remove(0);
    assert_eq!(
        (warning.severity, warning.phase),
        (Severity::Warning, "lint")
    );
    if source.contains("fn main") {
        assert_eq!(run_source(source).err(), None);
    }
    (warning.message, warning.help.unwrap_or_default())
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
fn comparison_with_false_is_one_warning() {
    let source = "fn open(done: Bool) -> Bool {\n    done == false\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a comparison with `true` or `false` is written without it",
            "write `!done`"
        )
    );
}

#[test]
fn comparison_with_true_is_one_warning() {
    let source = "fn open(done: Bool) -> Bool {\n    done == true\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a comparison with `true` or `false` is written without it",
            "write `done`"
        )
    );
}

#[test]
fn comparison_with_the_literal_in_front_is_one_warning() {
    let source = "fn open(done: Bool) -> Bool {\n    false != done\n}\n";

    assert_eq!(
        only_warning(source),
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
        only_warning(source),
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

// --- a number written in the program is a literal ---

#[test]
fn decimal_from_an_integer_literal_is_one_warning() {
    let source = "fn main() {\n    let one = Decimal.from_int(1)\n    println(\"${one}\")\n}\n";

    assert_eq!(
        only_warning(source),
        pair("`Decimal.from_int(1)` is written `1d`", "write `1d`")
    );
}

#[test]
fn decimal_from_a_negative_integer_literal_is_one_warning() {
    let source = "fn main() {\n    let debt = Decimal.from_int(-5)\n    println(\"${debt}\")\n}\n";

    assert_eq!(
        only_warning(source),
        pair("`Decimal.from_int(-5)` is written `-5d`", "write `-5d`")
    );
}

#[test]
fn decimal_from_an_integer_that_is_not_a_literal_is_accepted() {
    accepted("fn main() {\n    let count = 3\n    println(\"${Decimal.from_int(count)}\")\n}\n");
}

#[test]
fn decimal_literal_is_accepted() {
    accepted("fn main() {\n    println(\"${1d}\")\n}\n");
}

// --- a closure that only calls a function is the function ---

const DOUBLE: &str = "use std/list\n\nfn double(n: Int) -> Int {\n    n * 2\n}\n\n";

#[test]
fn closure_that_only_calls_a_function_with_its_parameter_is_one_warning() {
    let source = format!(
        "{DOUBLE}fn all(items: List<Int>) -> List<Int> {{\n    items.sort_by_key(fn(x) {{ double(x) }})\n}}\n"
    );

    assert_eq!(
        only_warning(&source),
        pair(
            "a closure that only calls `double` with its own parameters is written `double`",
            "write `double`"
        )
    );
}

#[test]
fn closure_with_two_parameters_in_the_same_order_is_one_warning() {
    let source = "use std/list\n\nfn add(a: Int, b: Int) -> Int {\n    a + b\n}\n\nfn total(items: List<Int>) -> Int {\n    items.fold(0, fn(sum, x) { add(sum, x) })\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a closure that only calls `add` with its own parameters is written `add`",
            "write `add`"
        )
    );
}

#[test]
fn function_as_an_argument_is_accepted() {
    accepted(&format!(
        "{DOUBLE}fn all(items: List<Int>) -> List<Int> {{\n    items.sort_by_key(double)\n}}\n"
    ));
}

#[test]
fn closure_that_changes_the_order_of_its_parameters_is_accepted() {
    accepted(
        "use std/list\n\nfn sub(a: Int, b: Int) -> Int {\n    a - b\n}\n\nfn total(items: List<Int>) -> Int {\n    items.fold(0, fn(sum, x) { sub(x, sum) })\n}\n",
    );
}

#[test]
fn closure_that_calls_a_method_of_its_parameter_is_accepted() {
    accepted(&format!(
        "use std/list\n\n{POINT}impl Point {{\n    fn sum(self) -> Int {{\n        self.x + self.y\n    }}\n}}\n\nfn sums(points: List<Point>) -> List<Point> {{\n    points.sort_by_key(fn(p) {{ p.sum() }})\n}}\n"
    ));
}

#[test]
fn closure_that_calls_a_function_with_a_default_parameter_is_accepted() {
    accepted(
        "use std/list\n\nfn scaled(n: Int, by: Int = 2) -> Int {\n    n * by\n}\n\nfn all(items: List<Int>) -> List<Int> {\n    items.sort_by_key(fn(x) { scaled(x) })\n}\n",
    );
}

#[test]
fn closure_that_does_more_than_the_call_is_accepted() {
    accepted(&format!(
        "{DOUBLE}fn all(items: List<Int>) -> List<Int> {{\n    items.sort_by_key(fn(x) {{ double(x) + 1 }})\n}}\n"
    ));
}

// --- a spelling error inside a warned form is still an error ---

#[test]
fn spelling_error_inside_a_warned_decimal_from_int_is_still_an_error() {
    let source = "fn main() {\n    println(\"${Decimal.from_int(1_000)}\")\n}\n";

    assert_eq!(
        only(source),
        pair("`1_000` is written without `_`", "write `1000`")
    );
}

#[test]
fn spelling_error_inside_a_warned_match_on_a_bool_is_still_an_error() {
    let source = "fn main() {\n    let done = true\n    println(\"${match done { true => 1_000, false => 0 }}\")\n}\n";

    assert_eq!(
        only(source),
        pair("`1_000` is written without `_`", "write `1000`")
    );
}

// --- a match on a Bool is an if ---

#[test]
fn match_on_a_bool_is_one_warning() {
    let source = "fn label(done: Bool) -> String {\n    match done {\n        true => \"done\",\n        false => \"open\",\n    }\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a `match` on a `Bool` is written `if`",
            "write `if done { \"done\" } else { \"open\" }`"
        )
    );
}

#[test]
fn match_on_a_bool_with_the_false_arm_first_is_one_warning() {
    let source = "fn label(done: Bool) -> Int {\n    match done {\n        false => 0,\n        true => 1,\n    }\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a `match` on a `Bool` is written `if`",
            "write `if done { 1 } else { 0 }`"
        )
    );
}

#[test]
fn match_on_a_comparison_is_one_warning() {
    let source = "fn label(n: Int) -> Int {\n    match n > 5 {\n        true => 1,\n        _ => 0,\n    }\n}\n";

    assert_eq!(
        only_warning(source),
        pair(
            "a `match` on a `Bool` is written `if`",
            "write `if n > 5 { 1 } else { 0 }`"
        )
    );
}

#[test]
fn guard_on_a_binding_is_one_error() {
    let source = "fn label(n: Int) -> Int {\n    match n {\n        x if x > 5 => 1,\n        _ => 0,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a guard on a pattern that matches everything is an `if`",
            "write `if x > 5 { 1 } else { ... }`"
        )
    );
}

#[test]
fn guard_on_a_wildcard_is_one_error() {
    let source = "fn label(done: Bool, n: Int) -> Int {\n    match n {\n        1 => 1,\n        _ if done => 2,\n        _ => 0,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a guard on a pattern that matches everything is an `if`",
            "write `if done { 2 } else { ... }`"
        )
    );
}

#[test]
fn guard_on_a_literal_falls_through_and_is_accepted() {
    accepted(
        "fn label(n: Int, big: Bool) -> Int {\n    match n {\n        1 if big => 1,\n        _ => 0,\n    }\n}\n",
    );
}

#[test]
fn guard_on_the_payload_of_an_optional_is_accepted() {
    accepted(
        "fn label(found: Int?) -> Int {\n    match found {\n        Some(n) if n > 5 => 1,\n        Some(_) => 2,\n        None => 0,\n    }\n}\n",
    );
}

#[test]
fn guard_on_a_variant_is_accepted() {
    accepted(
        "enum Shape {\n    Circle(Int),\n    Square,\n}\n\nfn label(shape: Shape, big: Bool) -> Int {\n    match shape {\n        Shape::Circle(r) if big => r,\n        Shape::Circle(_) => 1,\n        Shape::Square => 0,\n    }\n}\n",
    );
}

// --- the result of main is not printed ---

#[test]
fn main_with_a_result_that_is_printed_is_one_error() {
    let source = "fn main() -> Int {\n    7\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`main` has no result to print: it returns nothing, or a `Result<(), E>`",
            "write `println(\"${...}\")` in `main` and remove its result type `Int`"
        )
    );
}

#[test]
fn main_with_a_result_of_text_is_one_error() {
    let source = "pub fn main() -> String {\n    \"hi\"\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`main` has no result to print: it returns nothing, or a `Result<(), E>`",
            "write `println(\"${...}\")` in `main` and remove its result type `String`"
        )
    );
}

#[test]
fn main_with_a_result_of_a_value_is_one_error() {
    let source = "fn main() -> Result<Int, String> {\n    Ok(1)\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`main` has no result to print: it returns nothing, or a `Result<(), E>`",
            "write `println(\"${...}\")` in `main` and remove its result type `Result<Int, String>`"
        )
    );
}

#[test]
fn main_without_a_result_is_accepted() {
    accepted("fn main() {\n    println(\"hi\")\n}\n");
}

#[test]
fn main_with_a_result_of_nothing_is_accepted() {
    accepted("fn main() -> Result<(), String> {\n    println(\"hi\")\n    Ok(())\n}\n");
}

#[test]
fn function_other_than_main_with_a_result_is_accepted() {
    accepted("fn seven() -> Int {\n    7\n}\n");
}

// --- two texts are joined by interpolation ---

#[test]
fn plus_on_two_texts_is_one_error() {
    let source = "fn full(first: String, last: String) -> String {\n    first + last\n}\n";

    assert_eq!(
        only(source),
        pair("`+` does not join texts", "write `\"${first}${last}\"`")
    );
}

#[test]
fn plus_on_a_text_and_a_literal_is_one_error() {
    let source = "fn greet(name: String) -> String {\n    \"Hello, \" + name\n}\n";

    assert_eq!(
        only(source),
        pair("`+` does not join texts", "write `\"Hello, ${name}\"`")
    );
}

#[test]
fn plus_on_several_texts_is_one_error() {
    let source = "fn full(first: String, last: String) -> String {\n    first + \" \" + last\n}\n";

    assert_eq!(
        only(source),
        pair("`+` does not join texts", "write `\"${first} ${last}\"`")
    );
}

#[test]
fn plus_assign_on_a_text_with_a_literal_is_one_error() {
    let source = "fn main() {\n    var s = \"a\"\n    s += \"b\"\n    println(s)\n}\n";

    assert_eq!(
        only(source),
        pair("`+=` does not join texts", "write `s = \"${s}b\"`")
    );
}

#[test]
fn plus_assign_on_a_text_with_a_variable_is_one_error() {
    let source =
        "fn main() {\n    var s = \"a\"\n    let t = \"b\"\n    s += t\n    println(s)\n}\n";

    assert_eq!(
        only(source),
        pair("`+=` does not join texts", "write `s = \"${s}${t}\"`")
    );
}

#[test]
fn plus_assign_on_a_number_is_accepted() {
    accepted("fn main() {\n    var n = 1\n    n += 2\n    println(\"${n}\")\n}\n");
}

#[test]
fn plus_on_two_lists_is_accepted() {
    accepted("fn both(a: List<Int>, b: List<Int>) -> List<Int> {\n    a + b\n}\n");
}

#[test]
fn interpolation_of_two_texts_is_accepted() {
    accepted("fn full(first: String, last: String) -> String {\n    \"${first}${last}\"\n}\n");
}

// --- a field is changed by assigning it ---

#[test]
fn variable_rebuilt_from_itself_with_one_field_is_one_warning() {
    let source = format!(
        "{POINT}fn main() {{\n    var point = Point {{ x: 1, y: 1 }}\n    point = Point {{ ...point, x: 2 }}\n    println(\"${{point.x}}\")\n}}\n"
    );

    assert_eq!(
        only_warning(&source),
        pair(
            "a field of `point` is changed by assigning it, not by building `point` again",
            "write `point.x = 2`"
        )
    );
}

#[test]
fn variable_rebuilt_from_itself_with_several_fields_is_one_warning() {
    let source = format!(
        "{POINT}fn main() {{\n    var point = Point {{ x: 1, y: 1 }}\n    point = Point {{ ...point, x: 2, y: 3 }}\n    println(\"${{point.x}}\")\n}}\n"
    );

    assert_eq!(
        only_warning(&source),
        pair(
            "a field of `point` is changed by assigning it, not by building `point` again",
            "write one assignment per field: `point.x = 2`, `point.y = 3`"
        )
    );
}

#[test]
fn variable_rebuilt_from_another_value_is_accepted() {
    accepted(&format!(
        "{POINT}fn main() {{\n    var point = Point {{ x: 1, y: 1 }}\n    let origin = Point {{ x: 0, y: 0 }}\n    point = Point {{ ...origin, x: 2 }}\n    println(\"${{point.x}}\")\n}}\n"
    ));
}

#[test]
fn field_assignment_is_accepted() {
    accepted(&format!(
        "{POINT}fn main() {{\n    var point = Point {{ x: 1, y: 1 }}\n    point.x = 2\n    println(\"${{point.x}}\")\n}}\n"
    ));
}

// --- named arguments ---

const AREA: &str = "fn area(w: Int, h: Int = 1) -> Int {\n    w * h\n}\n\n";

#[test]
fn named_arguments_of_a_function_are_one_error() {
    let source = format!("{AREA}fn main() {{\n    println(\"${{area(w: 2, h: 3)}}\")\n}}\n");

    assert_eq!(
        only(&source),
        pair("arguments are passed by position", "write `area(2, 3)`")
    );
}

#[test]
fn named_arguments_in_another_order_are_written_in_declaration_order() {
    let source = format!("{AREA}fn main() {{\n    println(\"${{area(h: 3, w: 2)}}\")\n}}\n");

    assert_eq!(
        only(&source),
        pair("arguments are passed by position", "write `area(2, 3)`")
    );
}

#[test]
fn named_argument_before_an_omitted_default_leaves_the_default_out() {
    let source = format!("{AREA}fn main() {{\n    println(\"${{area(w: 2)}}\")\n}}\n");

    assert_eq!(
        only(&source),
        pair("arguments are passed by position", "write `area(2)`")
    );
}

#[test]
fn positional_arguments_with_an_omitted_default_are_accepted() {
    accepted(&format!(
        "{AREA}fn main() {{\n    println(\"${{area(2)}} ${{area(2, 3)}}\")\n}}\n"
    ));
}

#[test]
fn named_argument_of_a_method_is_one_error() {
    let source = "struct Box {\n    side: Int,\n}\n\nimpl Box {\n    fn grow(self, by: Int, times: Int = 1) -> Int {\n        self.side + by * times\n    }\n}\n\nfn main() {\n    let box = Box { side: 1 }\n    println(\"${box.grow(times: 2, by: 3)}\")\n}\n";

    assert_eq!(
        only(source),
        pair("arguments are passed by position", "write `box.grow(3, 2)`")
    );
}

#[test]
fn named_argument_of_an_extension_method_is_one_error() {
    let source = "impl Int {\n    fn plus(self, other: Int) -> Int {\n        self + other\n    }\n}\n\nfn main() {\n    println(\"${1.plus(other: 2)}\")\n}\n";

    assert_eq!(
        only(source),
        pair("arguments are passed by position", "write `1.plus(2)`")
    );
}

#[test]
fn named_argument_of_a_capability_method_is_one_error() {
    let source = "use std/crypto::{Crypto}\n\nfn token() -> String !Crypto {\n    Crypto.random_token(bytes: 16)\n}\n";

    assert_eq!(
        only(source),
        pair(
            "arguments are passed by position",
            "write `Crypto.random_token(16)`"
        )
    );
}

#[test]
fn named_argument_of_a_std_function_is_one_error() {
    let source = "use std/http::{Response}\n\nfn gone() -> Response {\n    http::text(\"gone\", status: 410)\n}\n";

    assert_eq!(
        only(source),
        pair(
            "arguments are passed by position",
            "write `http::text(\"gone\", 410)`"
        )
    );
}

#[test]
fn named_argument_of_a_closure_is_one_error() {
    let source = "fn main() {\n    let add = fn(a: Int, b: Int) -> Int { a + b }\n    println(\"${add(a: 1, b: 2)}\")\n}\n";

    assert_eq!(
        only(source),
        pair("arguments are passed by position", "write `add(1, 2)`")
    );
}

#[test]
fn parameter_with_a_default_before_one_without_is_one_error() {
    let source = "fn area(w: Int = 1, h: Int) -> Int {\n    w * h\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a parameter with a default comes after every parameter without one",
            "write the parameters as `(h: Int, w: Int = 1)`"
        )
    );
}

#[test]
fn parameters_with_defaults_last_are_accepted() {
    accepted("fn area(h: Int, w: Int = 1, d: Int = 2) -> Int {\n    w * h * d\n}\n");
}

// --- a struct is not taken apart by a pattern ---

const MESSAGE_OF_STRUCT_PATTERN: &str =
    "a struct is read by its fields, not taken apart by a pattern";

#[test]
fn let_that_takes_a_struct_apart_is_one_error() {
    let source = format!(
        "{POINT}fn left(point: Point) -> Int {{\n    let Point {{ x }} = point\n    x\n}}\n"
    );

    assert_eq!(
        only(&source),
        pair(MESSAGE_OF_STRUCT_PATTERN, "write `point.x`")
    );
}

#[test]
fn let_that_takes_several_fields_apart_names_each_one() {
    let source = format!(
        "{POINT}fn sum(point: Point) -> Int {{\n    let Point {{ x, y }} = point\n    x + y\n}}\n"
    );

    assert_eq!(
        only(&source),
        pair(MESSAGE_OF_STRUCT_PATTERN, "write `point.x`, `point.y`")
    );
}

#[test]
fn match_arm_that_takes_a_struct_apart_is_one_error() {
    let source = format!(
        "{POINT}fn left(point: Point) -> Int {{\n    match point {{\n        Point {{ x }} => x,\n        _ => 0,\n    }}\n}}\n"
    );

    assert_eq!(
        only(&source),
        pair(MESSAGE_OF_STRUCT_PATTERN, "write `point.x`")
    );
}

#[test]
fn struct_inside_a_tuple_pattern_is_one_error() {
    let source = format!(
        "{POINT}fn left(point: Point, n: Int) -> Int {{\n    let (Point {{ x }}, m) = (point, n)\n    x + m\n}}\n"
    );

    assert_eq!(
        only(&source),
        pair(MESSAGE_OF_STRUCT_PATTERN, "write `value.x`")
    );
}

#[test]
fn enum_struct_variant_in_a_match_is_accepted() {
    accepted(
        "enum OrderStatus {\n    Pending,\n    Paid { receipt_id: String },\n}\n\nfn describe(status: OrderStatus) -> String {\n    match status {\n        OrderStatus::Pending => \"open\",\n        OrderStatus::Paid { receipt_id } => receipt_id,\n    }\n}\n",
    );
}

#[test]
fn let_else_on_an_optional_is_accepted() {
    accepted(
        "fn first(found: Int?) -> Int {\n    let Some(x) = found else { return 0 }\n    x\n}\n",
    );
}

#[test]
fn for_over_the_entries_of_a_map_is_accepted() {
    accepted(
        "fn total(m: Map<String, Int>) -> Int {\n    var sum = 0\n    for (k, v) in m {\n        sum = sum + v + k.len()\n    }\n    sum\n}\n",
    );
}

#[test]
fn tuple_pattern_is_accepted() {
    accepted("fn sum(pair: (Int, Int)) -> Int {\n    let (a, b) = pair\n    a + b\n}\n");
}
