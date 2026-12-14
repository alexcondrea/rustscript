//! Where `rsc fmt` writes one spelling, the compiler reads only that one. Each
//! other spelling is one error whose help shows what to write, and the rest
//! of the file is still read.

use rsc_conformance::check_source;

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

/// What `rsc fmt` writes for `source`: it checks clean.
fn formatted_checks_clean(source: &str) {
    let formatted = rsc_fmt::format_source(source).expect("the formatter reads the source");
    let messages: Vec<String> = check_source(&formatted)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages, Vec::<String>::new(), "{formatted}");
}

fn accepted(source: &str) {
    let messages: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages, Vec::<String>::new());
}

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

// --- declarations ---

#[test]
fn import_of_one_name_without_braces_is_one_error() {
    let source = "use std/http::Response\n\nfn page() -> Response {\n    http::text(\"ok\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`use std/http::Response` names what it imports without braces",
            "write `use std/http::{Response}`"
        )
    );
}

#[test]
fn effect_without_its_own_mark_is_one_error() {
    let source = "use std/clock::{Clock}\nuse std/log::{Log}\n\nfn stamp() -> Int !Clock, Log {\n    Log.info(\"now\")\n    Clock.unix_ms()\n}\n";

    assert_eq!(
        only(source),
        pair(
            "every effect of a function has its own `!`",
            "write `!Clock, !Log`"
        )
    );
}

#[test]
fn effect_of_a_function_type_ends_at_the_next_parameter() {
    accepted(
        "use std/clock::{Clock}\n\nfn twice(action: fn(Int) -> Int !Clock, count: Int) -> Int !Clock {\n    action(count) + action(count)\n}\n",
    );
}

#[test]
fn semicolon_after_an_import_is_one_error() {
    let source = "use std/json;\n\nfn text() -> String {\n    json::encode(1)\n}\n";

    assert_eq!(
        only(source),
        pair("a line does not end with `;`", "remove the `;`")
    );
}

#[test]
fn struct_fields_without_commas_are_one_error() {
    let source = "struct Point {\n    x: Int\n    y: Int\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the fields of a struct are separated by commas",
            "write a `,` after the field `x`"
        )
    );
}

#[test]
fn enum_variants_without_commas_are_one_error() {
    let source = "enum Status {\n    Open\n    Closed\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the variants of an enum are separated by commas",
            "write a `,` after the variant `Open`"
        )
    );
}

#[test]
fn capability_without_braces_is_one_error() {
    let source = "capability Store\n\nfn one() -> Int {\n    1\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`capability Store` has no braces",
            "write `capability Store {}`"
        )
    );
}

#[test]
fn public_mark_on_an_interface_method_is_one_error() {
    let source = "interface Named {\n    pub fn label(self) -> String\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a method of an interface is not marked `pub`",
            "remove `pub`: every method of an interface can be called wherever the interface is visible"
        )
    );
}

#[test]
fn semicolon_after_an_interface_method_is_one_error() {
    let source = "interface Named {\n    fn label(self) -> String;\n}\n";

    assert_eq!(
        only(source),
        pair("a line does not end with `;`", "remove the `;`")
    );
}

#[test]
fn public_mark_on_a_capability_method_is_one_error() {
    let source = "capability Store {\n    pub fn size() -> Int\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a method of a capability is not marked `pub`",
            "remove `pub`: every method of a capability can be called wherever the capability is visible"
        )
    );
}

#[test]
fn parentheses_around_one_type_are_one_error() {
    let source = "fn double(n: (Int)) -> Int {\n    n * 2\n}\n";

    assert_eq!(
        only(source),
        pair("parentheses around one type are not used", "write `Int`")
    );
}

#[test]
fn type_arguments_on_the_type_of_an_impl_are_one_error() {
    let source = "struct Box<T> {\n    value: T,\n}\n\nimpl<T> Box<T> {\n    fn get(self) -> T {\n        self.value\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the type of an `impl` is written without type arguments",
            "write `impl<T> Box`: the type parameters belong to the `impl`, as in `impl<T> Box { ... }`"
        )
    );
}

#[test]
fn type_parameters_of_an_impl_are_accepted() {
    accepted(
        "struct Box<T> {\n    value: T,\n}\n\nimpl<T> Box {\n    fn get(self) -> T {\n        self.value\n    }\n}\n",
    );
}

#[test]
fn function_type_without_a_result_is_one_error() {
    let source =
        "fn twice(action: fn(Int), count: Int) {\n    action(count)\n    action(count)\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a function type has a result type, `()` when it has none",
            "write `fn(Int) -> ()`"
        )
    );
}

#[test]
fn function_type_with_a_unit_result_is_accepted() {
    accepted(
        "fn twice(action: fn(Int) -> (), count: Int) {\n    action(count)\n    action(count)\n}\n",
    );
}

// --- statements and expressions ---

#[test]
fn semicolon_at_the_end_of_a_statement_is_one_error() {
    let source = "fn main() {\n    let a = 1;\n    println(\"${a}\")\n}\n";

    assert_eq!(
        only(source),
        pair("a line does not end with `;`", "remove the `;`")
    );
}

#[test]
fn semicolon_between_two_statements_of_one_line_is_one_error() {
    let source = "fn main() {\n    let sum = { let a = 1; a + 1 }\n    println(\"${sum}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "statements are not separated by `;`",
            "write each statement on its own line"
        )
    );
}

#[test]
fn two_statements_with_semicolons_are_two_errors() {
    let source = "fn main() {\n    let a = 1;\n    println(\"${a}\");\n}\n";

    assert_eq!(check_source(source).len(), 2);
}

#[test]
fn spread_behind_a_field_is_one_error() {
    let source = "struct Point {\n    x: Int,\n    y: Int,\n}\n\nfn moved(base: Point) -> Point {\n    Point { x: 9, ...base }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the spread comes first in a struct value",
            "write `Point { ...base, x: ... }`: the fields behind `...` replace those of the copied value"
        )
    );
}

#[test]
fn field_without_its_value_is_one_error() {
    let source = "struct Point {\n    x: Int,\n    y: Int,\n}\n\nfn point(x: Int, y: Int) -> Point {\n    Point { x, y: y }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a field of a struct value is written with its value",
            "write `x: x`"
        )
    );
}

#[test]
fn colons_before_the_type_of_a_method_call_are_one_error() {
    let source = "struct Chooser {\n    n: Int,\n}\n\nimpl Chooser {\n    fn pick<T>(self, value: T) -> T {\n        value\n    }\n}\n\nfn main() {\n    let chooser = Chooser { n: 1 }\n    println(\"${chooser.pick::<Int>(2)}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`::` is not written before the type of a call",
            "remove the `::`: `value.method<Type>(...)`"
        )
    );
}

#[test]
fn parentheses_around_the_condition_of_if_are_one_error() {
    let source = "fn size(n: Int) -> String {\n    if (n > 1) {\n        \"many\"\n    } else {\n        \"one\"\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the condition of `if` is written without parentheses",
            "remove the parentheses around the condition: `if count > 1 { ... }`"
        )
    );
}

#[test]
fn parentheses_that_group_a_part_of_a_condition_are_accepted() {
    accepted(
        "fn size(n: Int) -> String {\n    if (n + 1) * 2 > 4 {\n        \"many\"\n    } else {\n        \"one\"\n    }\n}\n",
    );
}

#[test]
fn parentheses_around_the_list_of_a_loop_are_one_error() {
    let source = "fn main() {\n    for i in (0..3) {\n        println(\"${i}\")\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the list of a `for` loop is written without parentheses",
            "remove the parentheses around it: `for i in 0..count { ... }`"
        )
    );
}

#[test]
fn match_arms_without_commas_are_one_error() {
    let source = "fn name(n: Int) -> String {\n    match n {\n        1 => \"one\"\n        _ => \"many\",\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the arms of a `match` are separated by commas",
            "write a `,` at the end of this arm"
        )
    );
}

#[test]
fn match_arm_that_is_a_block_needs_no_comma() {
    accepted(
        "fn name(n: Int) -> String {\n    match n {\n        1 => {\n            \"one\"\n        }\n        _ => \"many\",\n    }\n}\n",
    );
}

#[test]
fn comma_before_a_closing_bracket_on_the_same_line_is_one_error() {
    let source = "fn main() {\n    let items = [1, 2,]\n    println(\"${items.len()}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a `,` directly before `]` is not used",
            "remove the `,`: `[first, second]`"
        )
    );
}

#[test]
fn comma_before_a_closing_parenthesis_on_the_same_line_is_one_error() {
    let source = "fn add(a: Int, b: Int) -> Int {\n    a + b\n}\n\nfn main() {\n    println(\"${add(1, 2,)}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a `,` directly before `)` is not used",
            "remove the `,`: `(first, second)`"
        )
    );
}

#[test]
fn comma_at_the_end_of_the_last_line_of_a_list_is_accepted() {
    accepted(
        "fn main() {\n    let items = [\n        1,\n        2,\n    ]\n    println(\"${items.len()}\")\n}\n",
    );
}

// --- literals ---

#[test]
fn digit_separator_is_one_error() {
    let source = "fn main() {\n    println(\"${1_000}\")\n}\n";

    assert_eq!(
        only(source),
        pair("`1_000` is written without `_`", "write `1000`")
    );
}

#[test]
fn leading_zeros_are_one_error() {
    let source = "fn main() {\n    println(\"${007}\")\n}\n";

    assert_eq!(
        only(source),
        pair("`007` is written without zeros in front", "write `7`")
    );
}

#[test]
fn zero_at_the_end_of_a_float_is_one_error() {
    let source = "fn main() {\n    println(\"${1.50}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`1.50` is written without the zero at the end",
            "write `1.5`"
        )
    );
}

#[test]
fn float_with_one_zero_and_decimal_with_its_digits_are_accepted() {
    accepted("fn main() {\n    println(\"${1.0} ${0.5} ${10} ${0} ${1.50d} ${0.10d}\")\n}\n");
}

#[test]
fn backslash_before_a_plain_dollar_sign_is_one_error() {
    let source = "fn main() {\n    println(\"\\$5\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`\\$` is written `$`",
            "remove the `\\`: a `$` needs it only before `{`, as in `\\${name}`"
        )
    );
}

#[test]
fn backslash_before_dollar_and_brace_is_accepted() {
    accepted("fn main() {\n    println(\"\\${name} costs $5\")\n}\n");
}

#[test]
fn three_dots_in_a_list_pattern_are_one_error() {
    let source = "fn first(items: List<Int>) -> Int {\n    match items {\n        [head, ...] => head,\n        _ => 0,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the rest of a list pattern is written with two dots",
            "write `..`"
        )
    );
}

// --- Html ---

#[test]
fn empty_element_with_a_closing_tag_is_one_error() {
    let source = "fn line() -> Html {\n    <br></br>\n}\n";

    assert_eq!(
        only(source),
        pair("an element without content closes itself", "write `<br />`")
    );
}

#[test]
fn empty_element_with_attributes_shows_where_the_slash_goes() {
    let source = "fn field() -> Html {\n    <input name=\"q\"></input>\n}\n";

    assert_eq!(
        only(source),
        pair(
            "an element without content closes itself",
            "write `<input ... />`, with the attributes where the dots are"
        )
    );
}

#[test]
fn text_as_an_attribute_value_in_braces_is_one_error() {
    let source = "fn box() -> Html {\n    <p class=${\"note\"}>\"x\"</p>\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a text as the value of `class` needs no `${}`",
            "write `class=\"note\"`"
        )
    );
}

#[test]
fn value_as_an_attribute_value_in_braces_is_accepted() {
    accepted("fn box(kind: String) -> Html {\n    <p class=${kind}>\"x\"</p>\n}\n");
}

#[test]
fn fields_without_values_and_a_semicolon_right_behind_them_are_three_errors() {
    let source = "struct Point {\n    x: Int,\n    y: Int,\n}\n\nfn make(x: Int, y: Int) -> Point {\n    let point = Point { x, y };\n    point\n}\n";

    assert_eq!(check_source(source).len(), 3);
}

// --- a spelling error stands beside the later checks ---

fn messages_of(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn spelling_error_and_type_error_in_one_file_are_both_reported() {
    let source = "fn first(pair: (Int)) -> Int {\n    pair\n}\n\nfn main() {\n    let count: Int = \"many\"\n    println(\"${first(count)}\")\n}\n";

    assert_eq!(
        messages_of(source),
        vec![
            "parentheses around one type are not used".to_string(),
            "type mismatch: expected `Int`, found `String`".to_string()
        ]
    );
}

#[test]
fn spelling_error_and_unknown_name_in_one_file_are_both_reported() {
    let source = "fn first(pair: (Int)) -> Int {\n    pair\n}\n\nfn main() {\n    println(\"${first(missing)}\")\n}\n";

    assert_eq!(
        messages_of(source),
        vec![
            "parentheses around one type are not used".to_string(),
            "unknown identifier `missing`".to_string()
        ]
    );
}

#[test]
fn spelling_error_and_import_error_in_one_file_are_both_reported() {
    let source = "use std/nothing\n\nfn first(pair: (Int)) -> Int {\n    pair\n}\n\nfn main() {\n    println(\"ok\")\n}\n";

    assert_eq!(messages_of(source).len(), 2);
}

// --- removed second spellings: one error, and the formatter writes the one way ---

#[test]
fn unit_result_on_a_function_is_one_error() {
    let source = "fn save() -> () {\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a function that returns nothing has no `->`",
            "remove `-> ()`: the type of \"no value\" is written only where a type is needed, as in `Result<(), Error>`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn unit_result_on_a_closure_is_one_error() {
    let source = "fn main() {\n    let save = fn() -> () { println(\"x\") }\n    save()\n}\n";

    assert_eq!(
        only(source).0,
        "a function that returns nothing has no `->`"
    );
    formatted_checks_clean(source);
}

#[test]
fn unit_result_inside_a_type_is_accepted() {
    accepted(
        "fn run(action: fn(Int) -> ()) -> Result<(), String> {\n    action(1)\n    Ok(())\n}\n",
    );
}

#[test]
fn variant_with_empty_parentheses_in_an_enum_is_one_error() {
    let source = "enum Status {\n    Open(),\n    Closed,\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a variant without data is written without `()`",
            "write `Open`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn variant_with_empty_parentheses_in_a_pattern_is_one_error() {
    let source = "enum Status {\n    Open,\n    Closed,\n}\n\nfn code(status: Status) -> Int {\n    match status {\n        Status::Open() => 1,\n        Status::Closed => 2,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a variant without data is written without `()`",
            "write `Status::Open`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn return_as_the_last_line_of_a_function_is_one_error() {
    let source = "fn double(n: Int) -> Int {\n    let total = n * 2\n    return total\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the last line of a function is its result, without `return`",
            "write `total` as the last line"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn return_before_the_last_line_is_accepted() {
    accepted(
        "fn double(n: Int) -> Int {\n    if n > 5 {\n        return 10\n    }\n    n * 2\n}\n",
    );
}

#[test]
fn return_as_the_last_line_of_a_function_without_a_result_is_one_error() {
    let source = "fn main() {\n    println(\"x\")\n    return\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`return` as the last line of a function without a result does nothing",
            "remove the line"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn unit_as_the_last_line_of_a_function_without_a_result_is_one_error() {
    let source = "fn main() {\n    println(\"x\")\n    ()\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`()` as the last line of a function without a result does nothing",
            "remove the line"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn comma_after_a_match_arm_that_is_a_block_is_one_error() {
    let source = "fn name(n: Int) -> String {\n    match n {\n        1 => {\n            \"one\"\n        },\n        _ => \"many\",\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a `match` arm that is a block is not followed by a `,`",
            "remove the `,`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn list_over_several_lines_without_its_last_comma_is_one_error() {
    let source = "fn main() {\n    let items = [\n        1,\n        2\n    ]\n    println(\"${items.len()}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the last element of a list broken over several lines is followed by a `,`",
            "write a `,` after it"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn map_over_several_lines_without_its_last_comma_is_one_error() {
    let source = "fn main() {\n    let totals = {\n        \"a\": 1,\n        \"b\": 2\n    }\n    println(\"${totals.len()}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the last element of a map broken over several lines is followed by a `,`",
            "write a `,` after it"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn arguments_over_several_lines_without_their_last_comma_are_one_error() {
    let source = "fn add(a: Int, b: Int) -> Int {\n    a + b\n}\n\nfn main() {\n    println(\"${add(\n        1,\n        2\n    )}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "the last element of the arguments of a call broken over several lines is followed by a `,`",
            "write a `,` after it"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn mock_whose_body_is_only_another_mock_is_one_error() {
    let source = "use std/log::{Log}\nuse std/clock::{Clock}\n\ntest \"nested\" {\n    mock Log {\n        info(_message, _fields) => ()\n    } in {\n        mock Clock {\n            unix_ms() => 1\n        } in {\n            assert_eq(1, 1)\n        }\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a `mock` whose body is only another `mock` is written as one `mock` with several clauses",
            "write one `mock`: `mock Log { ... }, Clock { ... } in { ... }`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn mock_with_several_clauses_is_accepted() {
    accepted(
        "use std/log::{Log}\nuse std/clock::{Clock}\n\ntest \"one\" {\n    mock Log {\n        info(_message, _fields) => ()\n    }, Clock {\n        unix_ms() => 1\n    } in {\n        assert_eq(1, 1)\n    }\n}\n",
    );
}

#[test]
fn text_as_a_child_in_braces_is_one_error() {
    let source = "fn line() -> Html {\n    <p>${\"hi\"}</p>\n}\n";

    assert_eq!(
        only(source),
        pair("a text as a child needs no `${}`", "write `\"hi\"`")
    );
    formatted_checks_clean(source);
}

#[test]
fn true_as_an_attribute_value_in_braces_is_one_error() {
    let source = "fn field() -> Html {\n    <input disabled=${true} />\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`disabled=${true}` is written `disabled`",
            "write `disabled`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn false_as_an_attribute_value_in_braces_is_one_error() {
    let source = "fn field() -> Html {\n    <input disabled=${false} />\n}\n";

    assert_eq!(
        only(source),
        pair("`disabled=${false}` sets nothing", "leave `disabled` out")
    );
    formatted_checks_clean(source);
}

#[test]
fn effect_of_its_own_capability_on_a_method_is_one_error() {
    let source = "capability Store {\n    fn put(key: String) -> Int !Store\n}\n";

    assert_eq!(
        only(source),
        pair(
            "`!Store` on a method of `capability Store` does nothing: every method has the effect of its capability",
            "write `fn put(key: String) -> Int`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn empty_else_is_one_error() {
    let source = "fn main() {\n    var count = 0\n    if true {\n        count = 1\n    } else {}\n    println(\"${count}\")\n}\n";

    assert_eq!(
        only(source),
        pair("an empty `else` does nothing", "remove the `else {}`")
    );
    formatted_checks_clean(source);
}

#[test]
fn empty_else_that_is_an_empty_map_is_accepted() {
    accepted(
        "fn pick(first: Bool) -> Map<String, Int> {\n    if first { {\"a\": 1} } else {}\n}\n",
    );
}

#[test]
fn two_dots_in_a_struct_pattern_are_one_error() {
    let source = "enum Shape {\n    Rect { x: Int, y: Int },\n}\n\nfn left(shape: Shape) -> Int {\n    match shape {\n        Shape::Rect { x, .. } => x,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair(
            "a struct pattern need not name every field",
            "remove `..`: `Shape::Rect { x }`"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn empty_else_behind_a_value_of_no_value_is_one_error() {
    let source = "fn main() {\n    if true {\n        println(\"x\")\n    } else {}\n}\n";

    assert_eq!(
        only(source),
        pair("an empty `else` does nothing", "remove the `else {}`")
    );
}

#[test]
fn empty_else_behind_a_statement_is_dropped_by_the_formatter() {
    let source = "fn main() {\n    if true {\n        println(\"x\")\n    } else {}\n    println(\"y\")\n}\n";

    assert_eq!(
        only(source),
        pair("an empty `else` does nothing", "remove the `else {}`")
    );
    formatted_checks_clean(source);
}

// --- one statement to a line ---

#[test]
fn two_statements_on_one_line_without_a_separator_are_one_error() {
    let source = "fn main() {\n    let a = 1 let b = 2\n    println(\"${a + b}\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "each statement is written on its own line",
            "write each statement on its own line"
        )
    );
    formatted_checks_clean(source);
}

#[test]
fn call_after_a_statement_on_one_line_is_one_error() {
    let source = "fn main() {\n    println(\"a\") println(\"b\")\n}\n";

    assert_eq!(
        only(source),
        pair(
            "each statement is written on its own line",
            "write each statement on its own line"
        )
    );
}

#[test]
fn block_with_one_value_on_one_line_is_accepted() {
    accepted("fn pick(first: Bool) -> Int {\n    if first { 1 } else { 2 }\n}\n");
}

// --- a field pattern that binds its own name ---

#[test]
fn field_pattern_bound_to_its_own_name_is_one_error() {
    let source = "enum Shape {\n    Rect { x: Int, y: Int },\n}\n\nfn left(shape: Shape) -> Int {\n    match shape {\n        Shape::Rect { x: x, y } => x + y,\n    }\n}\n";

    assert_eq!(
        only(source),
        pair("a field pattern `x: x` is written `x`", "write `x`")
    );
    formatted_checks_clean(source);
}

#[test]
fn field_pattern_bound_to_another_name_is_accepted() {
    accepted(
        "enum Shape {\n    Rect { x: Int, y: Int },\n}\n\nfn left(shape: Shape) -> Int {\n    match shape {\n        Shape::Rect { x: column, y } => column + y,\n    }\n}\n",
    );
}

#[test]
fn field_of_a_struct_value_named_like_its_value_is_written_out() {
    accepted(
        "struct Point {\n    x: Int,\n    y: Int,\n}\n\nfn make(x: Int) -> Point {\n    Point { x: x, y: 1 }\n}\n",
    );
}
