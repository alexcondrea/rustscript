//! Every mistake is reported once; what merely follows from it stays quiet.
//! A model repairing its own draft needs all real mistakes in one round and
//! none of the noise.

use rsc_conformance::{check_source, single_token_mutations};

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn wrong_arrow_in_a_mock_arm_is_one_error() {
    let source = r#"
test "t" {
    mock Sql {
        query(sql, params) < {
            Ok(1)
        }
    } in {
        assert(true)
    }
}
"#;

    assert_eq!(messages(source), vec!["expected `=>`, found `<`"]);
}

#[test]
fn mistakes_in_two_functions_are_two_errors() {
    let source = r#"
pub fn first() -> Int {
    let a = )
    1
}

pub fn second() -> Int {
    let b = )
    2
}
"#;

    assert_eq!(messages(source).len(), 2);
}

#[test]
fn function_after_a_broken_function_is_still_checked() {
    let source = r#"
pub fn broken() -> Int {
    let a = )
    1
}

pub fn fine() -> Int {
    2
}
"#;

    assert_eq!(messages(source).len(), 1);
}

#[test]
fn separate_mistakes_in_one_test_block_are_all_reported() {
    let source = r#"
test "t" {
    let total = 1 + 2
    assert_eq!(total, 3)
    assert_eq!(total + 1, 4)
    assert_eq!(total + 2, 5)
}
"#;

    assert_eq!(
        messages(source),
        vec!["`assert_eq!(...)` macro syntax is not used in RustScript"; 3]
    );
}

#[test]
fn single_token_mistake_is_reported_with_few_errors() {
    let error_counts: Vec<usize> =
        single_token_mutations(include_str!("../../../examples/degrees/app.rsx"))
            .step_by(7)
            .map(|source| check_source(&source).len())
            .filter(|error_count| *error_count > 0)
            .collect();

    let average = error_counts.iter().sum::<usize>() as f64 / error_counts.len() as f64;

    assert!(average < 5.0, "average errors per mistake: {average:.1}");
}

const IF_LET: &str = r#"
pub fn first_or_zero(items: List<Int>) -> Int {
    if let Some(first) = items[0] {
        return first
    }
    0
}

pub fn untouched() -> Int {
    1
}
"#;

#[test]
fn rust_if_let_is_one_error() {
    assert_eq!(messages(IF_LET), vec!["`if let` is not used in RustScript"]);
}

#[test]
fn rust_if_let_error_shows_the_rustscript_way() {
    let help = check_source(IF_LET).remove(0).help.unwrap_or_default();

    assert!(help.contains("let Some(x) = value else"), "{help}");
}

const IGNORED_RESULT: &str = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn demo() -> String {
    risky()
    "nobody looked at the error"
}
"#;

#[test]
fn ignored_result_is_an_error() {
    assert_eq!(
        messages(IGNORED_RESULT),
        vec!["the `Result<Int, String>` of this expression is ignored"]
    );
}

#[test]
fn ignored_result_error_names_the_ways_out() {
    let help = check_source(IGNORED_RESULT)
        .remove(0)
        .help
        .unwrap_or_default();

    assert!(
        help.contains("?") && help.contains("match") && help.contains("let _ = "),
        "{help}"
    );
}

#[test]
fn ignored_sql_execute_is_an_error() {
    let source = r#"
use std/sql::{Sql, Error}

pub fn wipe() -> Result<Int, Error> !Sql {
    Sql.execute("DELETE FROM nothing")
    Ok(0)
}
"#;

    assert_eq!(messages(source).len(), 1);
}

#[test]
fn result_dropped_on_purpose_with_let_underscore_is_fine() {
    let source = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn demo() -> String {
    let _ = risky()
    "dropped on purpose"
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn result_as_the_value_of_a_block_is_fine() {
    let source = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn twice() -> Result<Int, String> {
    risky()?
    risky()
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

const HTML_CONTAINS: &str = r#"
pub fn Credits(n: Int) -> Html {
    <p>"${n} credits"</p>
}

test "page shows credits" {
    let page = Credits(6)
    assert_eq(page.contains("6 credits"), true)
}
"#;

#[test]
fn string_method_on_html_points_to_render() {
    let help = check_source(HTML_CONTAINS)
        .remove(0)
        .help
        .unwrap_or_default();

    assert!(help.contains("page.render().contains("), "{help}");
}

const BORROWS: &str = r#"
pub struct Degree { pub code: String }

fn label(degree: &Degree) -> String {
    degree.code
}

pub fn demo() -> String {
    let degree = Degree { code: "BSC" }
    label(&degree)
}
"#;

#[test]
fn borrow_in_an_expression_is_one_error() {
    let source = r#"
pub fn total(items: List<Int>) -> Int { items.sum() }

pub fn demo() -> Int {
    let items = [1, 2]
    total(&items)
}
"#;

    assert_eq!(
        messages(source),
        vec!["`&` borrows are not used in RustScript"]
    );
}

#[test]
fn borrow_error_says_to_remove_the_ampersand() {
    let help = check_source(BORROWS).remove(0).help.unwrap_or_default();

    assert!(help.contains("remove the `&`"), "{help}");
}

#[test]
fn borrows_in_a_type_and_an_argument_are_two_errors() {
    assert_eq!(
        messages(BORROWS),
        vec!["`&` borrows are not used in RustScript"; 2]
    );
}

#[test]
fn mutable_borrow_is_one_error() {
    let source = r#"
pub fn demo() -> Int {
    var items = [1]
    let more = &mut items
    1
}
"#;

    assert_eq!(
        messages(source),
        vec!["`&` borrows are not used in RustScript"]
    );
}

#[test]
fn logical_and_still_works() {
    let source = r#"
pub fn both(a: Bool, b: Bool) -> Bool { a && b }
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn ampersand_in_strings_and_html_text_is_text() {
    let source = r#"
pub fn Title() -> Html {
    <h1>"Q&A"</h1>
}

pub fn name() -> String { "Tom & Jerry" }
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn less_than_without_a_tag_name_is_an_expected_expression_error() {
    let source = r#"
pub fn demo() -> Int {
    let total = < {
        1
    }
    total
}
"#;

    assert_eq!(messages(source), vec!["expected expression, found `<`"]);
}

#[test]
fn less_than_followed_by_a_tag_name_is_html() {
    let source = r#"
pub fn Badge() -> Html {
    <span class="badge">"new"</span>
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn argument_count_without_a_range_names_the_exact_number() {
    let source = r#"
fn add(a: Int, b: Int) -> Int { a + b }
pub fn demo() -> Int { add(1) }
"#;

    assert_eq!(messages(source), vec!["`add` expects 2 arguments, found 1"]);
}

#[test]
fn argument_count_with_a_default_names_the_range() {
    let source = r#"
fn add(a: Int, b: Int = 1) -> Int { a + b }
pub fn demo() -> Int { add() }
"#;

    assert_eq!(
        messages(source),
        vec!["`add` expects 1 to 2 arguments, found 0"]
    );
}

#[test]
fn unknown_method_on_html_names_render_without_promising_the_method() {
    let source = r#"
pub fn Credits() -> Html {
    <p>"6 credits"</p>
}

pub fn demo() -> Int {
    Credits().frobnicate()
}
"#;

    let help = check_source(source).remove(0).help.unwrap_or_default();

    assert!(!help.contains("frobnicate"), "{help}");
}

fn helps(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.help.unwrap_or_default())
        .collect()
}

#[test]
fn range_in_a_for_header_is_fine() {
    let source = r#"
pub fn demo() -> Int {
    var total = 0
    for i in 0..3 {
        total += i
    }
    total
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn range_is_a_list_of_int() {
    let source = r#"
pub fn demo() -> String {
    let numbers: List<String> = 0..3
    "never"
}
"#;

    assert_eq!(
        messages(source),
        vec!["type mismatch: expected `String`, found `Int`"]
    );
}

#[test]
fn range_end_must_be_an_int() {
    let source = r#"
pub fn demo() -> Int {
    (0.."three").len()
}
"#;

    assert_eq!(
        messages(source),
        vec!["type mismatch: expected `Int`, found `String`"]
    );
}

const INCLUSIVE_RANGE: &str = r#"
pub fn demo() -> Int {
    var total = 0
    for i in 1..=3 {
        total += i
    }
    total
}
"#;

#[test]
fn inclusive_range_is_one_error() {
    assert_eq!(
        messages(INCLUSIVE_RANGE),
        vec!["`..=` is not used in RustScript"]
    );
}

#[test]
fn inclusive_range_error_says_the_end_is_not_included() {
    let help = helps(INCLUSIVE_RANGE).remove(0);

    assert!(
        help.contains("not included") && help.contains("start..end + 1"),
        "{help}"
    );
}

#[test]
fn range_without_an_end_is_one_error() {
    let source = r#"
pub fn demo() -> Int {
    var total = 0
    for i in 0.. {
        total += i
    }
    total
}
"#;

    assert_eq!(messages(source), vec!["a range needs an end"]);
}

#[test]
fn range_without_a_start_is_one_error() {
    let source = r#"
pub fn demo() -> Int {
    let n = 3
    var total = 0
    for i in ..n {
        total += i
    }
    total
}
"#;

    assert_eq!(messages(source), vec!["a range needs a start"]);
}

#[test]
fn open_range_error_shows_both_ends() {
    let source = r#"
pub fn demo() -> Int {
    let numbers = [1, 2, 3]
    let rest = numbers[1..]
    1
}
"#;

    let help = helps(source).remove(0);

    assert!(help.contains("start..end"), "{help}");
}

#[test]
fn range_with_a_step_is_one_error() {
    let source = r#"
pub fn demo() -> Int {
    var total = 0
    for i in 0..10..2 {
        total += i
    }
    total
}
"#;

    assert_eq!(messages(source), vec!["a range has no step"]);
}

#[test]
fn rest_patterns_still_use_two_dots() {
    let source = r#"
pub enum Shape { Circle { radius: Int, label: String }, Dot }

pub fn radius(shape: Shape) -> Int {
    match shape {
        Shape::Circle { radius } => radius,
        Shape::Dot => 0,
    }
}

pub fn first(items: List<Int>) -> Int {
    match items {
        [first, ..] => first,
        _ => 0,
    }
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn match_on_a_failed_expression_reports_only_that_expression() {
    let source = r#"
pub fn quantity(raw: String) -> Int {
    match raw.to_int() {
        Some(value) => value + 1,
        None => 0,
    }
}
"#;

    assert_eq!(
        messages(source),
        vec!["type `String` has no method `to_int`"]
    );
}

#[test]
fn let_else_on_a_failed_expression_reports_only_that_expression() {
    let source = r#"
pub fn quantity(raw: String) -> Int {
    let Some(value) = raw.to_int() else { return 0 }
    value + 1
}
"#;

    assert_eq!(
        messages(source),
        vec!["type `String` has no method `to_int`"]
    );
}

#[test]
fn loop_over_a_failed_expression_reports_only_that_expression() {
    let source = r#"
pub fn total() -> Int {
    var sum = 0
    for (name, amount) in missing {
        sum += amount + name.len()
    }
    sum
}
"#;

    assert_eq!(messages(source), vec!["unknown identifier `missing`"]);
}

#[test]
fn pattern_that_cannot_match_reports_only_the_pattern() {
    let source = r#"
pub fn quantity(count: Int) -> Int {
    match count {
        Some(value) => value + 1,
        _ => 0,
    }
}
"#;

    assert_eq!(
        messages(source),
        vec!["cannot match pattern `Some` against `Int`"]
    );
}

#[test]
fn tuple_pattern_of_the_wrong_size_reports_only_the_pattern() {
    let source = r#"
pub fn sum(pair: (Int, Int)) -> Int {
    let (first, second, third) = pair
    first + second + third
}
"#;

    assert_eq!(
        messages(source),
        vec!["cannot match 3-element tuple pattern against `(Int, Int)`"]
    );
}

#[test]
fn arithmetic_on_two_different_types_is_one_error() {
    let source = r#"
pub fn label(count: Int, name: String) -> String {
    let text: String = count + name
    text
}
"#;

    assert_eq!(
        messages(source),
        vec!["type mismatch: expected `Int`, found `String`"]
    );
}

fn only_help(source: &str) -> String {
    let mut all = helps(source);
    assert_eq!(all.len(), 1, "{:?}", messages(source));
    all.remove(0)
}

#[test]
fn unknown_method_lists_the_methods_of_the_type() {
    let source = r#"
pub fn demo() -> Int {
    "abc".frobnicate()
}
"#;

    assert_eq!(
        only_help(source),
        "`String` has these methods: `compare`, `len`, `max`, `min`"
    );
}

#[test]
fn unknown_method_close_to_a_real_one_names_it_first() {
    let source = r#"
use std/text

pub fn demo() -> String {
    "abc".to_uppercase()
}
"#;

    assert!(
        only_help(source).starts_with("did you mean `to_upper`? `String` has these methods: "),
        "{}",
        only_help(source)
    );
}

#[test]
fn camel_case_method_name_points_to_the_snake_case_one() {
    let source = r#"
use std/text

pub fn demo() -> Bool {
    "abc".startsWith("a")
}
"#;

    assert!(
        only_help(source).starts_with("did you mean `starts_with`?"),
        "{}",
        only_help(source)
    );
}

#[test]
fn length_on_a_list_points_to_len() {
    let source = r#"
pub fn demo() -> Int {
    [1, 2].length()
}
"#;

    assert!(
        only_help(source)
            .starts_with("did you mean `len`? `List<Int>` has these methods: `len`, `pop`, `push`"),
        "{}",
        only_help(source)
    );
}

#[test]
fn unknown_method_far_from_every_real_one_suggests_none() {
    let source = r#"
pub fn demo() -> Int {
    [1, 2].shuffle()
}
"#;

    assert!(
        only_help(source).starts_with("`List<Int>` has these methods: "),
        "{}",
        only_help(source)
    );
}

const STRUCT_WITH_METHODS: &str = r#"
use std/list

pub struct Cart { pub items: List<Int> }

impl Cart {
    pub fn empty() -> Cart { Cart { items: [] } }
    pub fn total(self) -> Int { self.items.sum() }
    pub fn count(self) -> Int { self.items.len() }
}
"#;

#[test]
fn unknown_method_on_a_struct_lists_its_methods() {
    let source = format!(
        "{STRUCT_WITH_METHODS}
pub fn demo() -> Int {{
    Cart.empty().size()
}}
"
    );

    assert_eq!(
        only_help(&source),
        "`Cart` has these methods: `count`, `total`"
    );
}

#[test]
fn field_called_like_a_method_is_named_as_a_field() {
    let source = format!(
        "{STRUCT_WITH_METHODS}
pub fn demo() -> List<Int> {{
    let cart = Cart.empty()
    cart.items()
}}
"
    );

    assert_eq!(
        only_help(&source),
        "`items` is a field of `Cart`, not a method: write `cart.items` without `()`"
    );
}

#[test]
fn unknown_static_method_on_a_struct_lists_its_static_methods() {
    let source = format!(
        "{STRUCT_WITH_METHODS}
pub fn demo() -> Int {{
    Cart.new().total()
}}
"
    );

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["type `Cart` has no static method `new`".to_string()],
            "`Cart` has this static method: `Cart.empty(...)`; a struct is built with `Cart { field: value }`".to_string()
        )
    );
}

#[test]
fn unknown_static_method_on_a_built_in_type_lists_its_static_methods() {
    let source = r#"
pub fn demo() -> Decimal {
    Decimal.new("1.50")
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["type `Decimal` has no static method `new`".to_string()],
            "`Decimal` has these static methods: `Decimal.from_int(...)`, `Decimal.parse(...)`"
                .to_string()
        )
    );
}

#[test]
fn unknown_method_on_an_interface_lists_its_methods() {
    let source = r#"
pub interface Notifier {
    fn notify(self, message: String) -> Bool
}

pub fn ping(notifier: Notifier) -> Bool {
    notifier.send("ping")
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["interface `Notifier` has no method `send`".to_string()],
            "`Notifier` has this method: `notify`".to_string()
        )
    );
}

#[test]
fn unknown_method_on_a_type_without_methods_says_so() {
    let source = r#"
pub fn demo() -> Int {
    (1, 2).first()
}
"#;

    assert_eq!(only_help(source), "`(Int, Int)` has no methods");
}

const LINE: &str = r#"
pub struct Line { pub price: Decimal, pub qty: Int }
"#;

fn int_where_decimal_is_needed(body: &str) -> (Vec<String>, String) {
    let source = format!("{LINE}\npub fn total(line: Line) -> Decimal {{\n{body}\n}}\n");

    (messages(&source), only_help(&source))
}

#[test]
fn decimal_times_int_shows_the_conversion_of_the_int() {
    let (messages, help) = int_where_decimal_is_needed("    line.price * line.qty");

    assert_eq!(
        (messages, help),
        (
            vec!["type mismatch: expected `Decimal`, found `Int`".to_string()],
            "`Int` and `Decimal` do not mix: `line.qty` is an `Int`, convert it with `Decimal.from_int(line.qty)`".to_string()
        )
    );
}

#[test]
fn int_times_decimal_shows_the_conversion_of_the_int() {
    let (messages, help) = int_where_decimal_is_needed("    line.qty * line.price");

    assert_eq!(
        (messages, help),
        (
            vec!["type mismatch: expected `Decimal`, found `Int`".to_string()],
            "`Int` and `Decimal` do not mix: `line.qty` is an `Int`, convert it with `Decimal.from_int(line.qty)`".to_string()
        )
    );
}

#[test]
fn decimal_times_an_int_literal_shows_the_decimal_literal() {
    let (_, help) = int_where_decimal_is_needed("    line.price * 2");

    assert_eq!(
        help,
        "`Int` and `Decimal` do not mix: write the number as a `Decimal`, `2d`"
    );
}

#[test]
fn decimal_compared_with_int_shows_the_conversion_of_the_int() {
    let (_, help) =
        int_where_decimal_is_needed("    if line.price > line.qty { return 0d }\n    line.price");

    assert!(help.contains("Decimal.from_int(line.qty)"), "{help}");
}

#[test]
fn int_assigned_to_a_decimal_shows_the_conversion() {
    let (_, help) = int_where_decimal_is_needed(
        "    let quantity: Decimal = line.qty\n    line.price * quantity",
    );

    assert_eq!(
        help,
        "`line.qty` is an `Int`, convert it with `Decimal.from_int(line.qty)`"
    );
}

#[test]
fn int_added_to_a_decimal_variable_shows_the_conversion() {
    let (_, help) = int_where_decimal_is_needed("    var sum = 0d\n    sum += line.qty\n    sum");

    assert!(help.contains("Decimal.from_int(line.qty)"), "{help}");
}

#[test]
fn int_passed_for_a_decimal_parameter_shows_the_conversion() {
    let source = format!(
        "{LINE}
fn half(amount: Decimal) -> Decimal {{ amount / 2d }}

pub fn total(line: Line) -> Decimal {{
    half(line.qty)
}}
"
    );

    assert!(
        only_help(&source).contains("Decimal.from_int(line.qty)"),
        "{}",
        only_help(&source)
    );
}

#[test]
fn int_in_a_decimal_field_shows_the_decimal_literal() {
    let source = format!(
        "{LINE}
pub fn free() -> Line {{
    Line {{ price: 0, qty: 1 }}
}}
"
    );

    assert!(
        only_help(&source).contains("`0d`"),
        "{}",
        only_help(&source)
    );
}

#[test]
fn to_decimal_on_an_int_shows_the_conversion() {
    let (messages, help) = int_where_decimal_is_needed("    line.price * line.qty.to_decimal()");

    assert_eq!(
        (messages, help),
        (
            vec!["type `Int` has no method `to_decimal`".to_string()],
            "`line.qty` is an `Int`, convert it with `Decimal.from_int(line.qty)`".to_string()
        )
    );
}

#[test]
fn decimal_where_an_int_is_needed_shows_the_conversion_that_cuts_the_fraction() {
    let source = format!(
        "{LINE}
pub fn count(line: Line) -> Int {{
    let count: Int = line.price
    count
}}
"
    );

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["type mismatch: expected `Int`, found `Decimal`".to_string()],
            "a `Decimal` becomes an `Int` only on purpose: `Int.from_decimal(...)` cuts off the fraction (round first with `.round(0)` for the nearest `Int`), or make the target a `Decimal`".to_string()
        )
    );
}

fn text_to_number(call: &str) -> (Vec<String>, String) {
    let source =
        format!("use std/text\n\npub fn quantity(raw: String) -> Int {{\n    {call} ?? 0\n}}\n");

    (messages(&source), only_help(&source))
}

#[test]
fn to_int_on_a_string_points_to_int_parse() {
    assert_eq!(
        text_to_number("raw.to_int()"),
        (
            vec!["type `String` has no method `to_int`".to_string()],
            "parse text with `Int.parse(raw)`: it returns `Int?`, `None` when the text is not a number (`Int.parse(raw) ?? 0`, or `let Some(number) = Int.parse(raw) else { return ... }`); `Decimal.parse(raw)` does the same for a `Decimal`".to_string()
        )
    );
}

#[test]
fn parse_on_a_string_points_to_int_parse() {
    let (_, help) = text_to_number("raw.parse()");

    assert!(
        help.starts_with("parse text with `Int.parse(raw)`"),
        "{help}"
    );
}

#[test]
fn rust_turbofish_parse_on_a_string_is_one_error_pointing_to_int_parse() {
    let (messages, help) = text_to_number("raw.trim().parse::<i64>()");

    assert_eq!(
        (
            messages,
            help.starts_with("parse text with `Int.parse(raw.trim())`")
        ),
        (
            vec!["type `String` has no method `parse`".to_string()],
            true
        )
    );
}

#[test]
fn to_decimal_on_a_string_points_to_decimal_parse() {
    let source = r#"
pub fn price(raw: String) -> Decimal {
    raw.to_decimal() ?? 0d
}
"#;

    assert!(
        only_help(source)
            .starts_with("parse text with `Decimal.parse(raw)`: it returns `Decimal?`"),
        "{}",
        only_help(source)
    );
}

#[test]
fn to_float_on_a_string_points_to_float_parse() {
    let source = r#"
pub fn ratio(raw: String) -> Float {
    raw.to_float() ?? 0.0
}
"#;

    assert!(
        only_help(source).starts_with("parse text with `Float.parse(raw)`: it returns `Float?`"),
        "{}",
        only_help(source)
    );
}

#[test]
fn unwrap_on_an_optional_points_to_the_three_ways_to_unwrap_it() {
    let source = r#"
pub fn first(items: List<Int>) -> Int {
    let head = items[0]
    head.unwrap()
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["type `Int?` has no method `unwrap`".to_string()],
            "an optional is not unwrapped with a method: give a fallback with `head ?? fallback`, leave early with `let Some(x) = head else { return ... }`, or pass `None` on with `head?` in a function that returns an optional".to_string()
        )
    );
}

#[test]
fn expect_on_an_optional_gets_the_same_help_as_unwrap() {
    let source = r#"
pub fn first(items: List<Int>) -> Int {
    items[0].expect("at least one item")
}
"#;

    assert!(
        only_help(source).contains("`items[0] ?? fallback`"),
        "{}",
        only_help(source)
    );
}

#[test]
fn unwrap_on_a_result_points_to_the_question_mark_and_match() {
    let source = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn demo() -> Int {
    let outcome = risky()
    outcome.unwrap()
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["type `Result<Int, String>` has no method `unwrap`".to_string()],
            "a `Result` is not unwrapped with a method: pass the error on with `outcome?` (in a function that returns a `Result`, or in a `test`), or handle both cases with `match outcome { Ok(x) => ..., Err(error) => ... }` or `let Ok(x) = outcome else { return ... }`".to_string()
        )
    );
}

#[test]
fn unwrap_or_else_on_a_result_gets_the_same_help_as_unwrap() {
    let source = r#"
fn risky() -> Result<Int, String> { Err("boom") }

pub fn demo() -> Int {
    risky().unwrap_or_else(fn(error) { 0 })
}
"#;

    assert!(
        only_help(source).starts_with("a `Result` is not unwrapped with a method"),
        "{}",
        only_help(source)
    );
}

#[test]
fn format_call_points_to_string_interpolation() {
    let source = r#"
pub fn label(count: Int) -> String {
    format("{} items", count)
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["RustScript has no `format` function".to_string()],
            "build text with string interpolation instead: `\"total: ${total}\"` (any expression goes into `${...}`)".to_string()
        )
    );
}

#[test]
fn format_macro_points_to_string_interpolation() {
    let source = r#"
pub fn label(count: Int) -> String {
    format!("{} items", count)
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["`format!(...)` macro syntax is not used in RustScript".to_string()],
            "build text with string interpolation instead: `\"total: ${total}\"` (any expression goes into `${...}`)".to_string()
        )
    );
}

#[test]
fn println_macro_points_to_println_with_string_interpolation() {
    let source = r#"
pub fn show(total: Int) {
    println!("total: {}", total)
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["`println!(...)` macro syntax is not used in RustScript".to_string()],
            "call `println(...)` without `!` and build its text with string interpolation instead of `{}` placeholders: `println(\"total: ${total}\")`".to_string()
        )
    );
}

#[test]
fn print_macro_points_to_print_with_string_interpolation() {
    let source = r#"
pub fn show(total: Int) {
    print!("total: {}", total)
}
"#;

    assert!(
        only_help(source).ends_with("`print(\"total: ${total}\")`"),
        "{}",
        only_help(source)
    );
}

#[test]
fn other_macros_are_still_told_to_drop_the_bang() {
    let source = r#"
test "t" {
    assert_eq!(1, 1)
}
"#;

    assert_eq!(
        only_help(source),
        "call `assert_eq(...)` directly as a normal function without `!`"
    );
}

#[test]
fn function_named_format_declared_in_the_program_is_fine() {
    let source = r#"
fn format(count: Int) -> String { "${count} items" }

pub fn label(count: Int) -> String {
    format(count)
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

const LOOP_HELP: &str = "the only loop is `for`: `for item in items { ... }` goes through a list, `for i in 0..n { ... }` repeats n times, and `break` leaves it early (`for attempt in 0..limit { if done { break } ... }`)";

fn loop_that_is_not_for(header: &str) -> (Vec<String>, String) {
    let source = format!(
        "pub fn count(n: Int) -> Int {{
    var items = [1, 2, 3]
    var i = 0
    {header} {{
        i += 1
        if i > 10 {{ break }}
    }}
    i
}}

pub fn untouched() -> Int {{
    1
}}
"
    );

    (messages(&source), only_help(&source))
}

#[test]
fn while_loop_is_one_error_that_names_the_for_loop() {
    assert_eq!(
        loop_that_is_not_for("while i < n"),
        (
            vec!["`while` is not used in RustScript".to_string()],
            LOOP_HELP.to_string()
        )
    );
}

#[test]
fn while_loop_with_a_parenthesised_condition_is_one_error() {
    let (messages, _) = loop_that_is_not_for("while (i < n)");

    assert_eq!(messages, vec!["`while` is not used in RustScript"]);
}

#[test]
fn while_true_is_one_error() {
    let (messages, _) = loop_that_is_not_for("while true");

    assert_eq!(messages, vec!["`while` is not used in RustScript"]);
}

#[test]
fn while_let_is_one_error() {
    let (messages, _) = loop_that_is_not_for("while let Some(item) = items.pop()");

    assert_eq!(messages, vec!["`while` is not used in RustScript"]);
}

#[test]
fn endless_loop_is_one_error_that_names_the_for_loop() {
    assert_eq!(
        loop_that_is_not_for("loop"),
        (
            vec!["`loop` is not used in RustScript".to_string()],
            LOOP_HELP.to_string()
        )
    );
}

#[test]
fn mistake_behind_a_rejected_loop_is_still_reported() {
    let source = r#"
pub fn count(n: Int) -> Int {
    var i = 0
    while i < n {
        i += 1
    }
    i
}

pub fn broken() -> Int {
    let a = )
    1
}
"#;

    assert_eq!(messages(source).len(), 2);
}

const IMPORT_HELP: &str = "remove the line: built-in types (`Int`, `Decimal`, `String`, `List<T>`, `Map<K, V>`, ...) are always available. Only capabilities and packages are imported, as in `use std/sql::{Sql}`";

fn program_with_import(import: &str) -> String {
    format!("{import}\n\npub fn price() -> Decimal {{\n    19.99d\n}}\n")
}

#[test]
fn dotted_import_of_a_built_in_type_is_one_error() {
    let source = program_with_import("use decimal.Decimal;");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["`Decimal` is a built-in type and needs no import".to_string()],
            IMPORT_HELP.to_string()
        )
    );
}

#[test]
fn rust_path_import_is_one_error() {
    let source = program_with_import("use std::collections::HashMap;");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["this `use` line is not a RustScript import".to_string()],
            IMPORT_HELP.to_string()
        )
    );
}

#[test]
fn rust_path_import_of_several_names_is_one_error() {
    let source = program_with_import("use std::collections::{HashMap, HashSet};");

    assert_eq!(
        messages(&source),
        vec!["this `use` line is not a RustScript import"]
    );
}

#[test]
fn rust_path_import_of_a_built_in_type_names_the_type() {
    let source = program_with_import("use rust_decimal::prelude::Decimal");

    assert_eq!(
        messages(&source),
        vec!["`Decimal` is a built-in type and needs no import"]
    );
}

#[test]
fn item_behind_a_rejected_import_is_still_checked() {
    let source =
        "use decimal.Decimal;\n\npub fn price() -> Decimal {\n    let a = )\n    19.99d\n}\n";

    assert_eq!(messages(source).len(), 2);
}

#[test]
fn rustscript_imports_of_a_module_and_of_its_names_are_fine() {
    let source = r#"
use std/sql::{Sql, Error}
use std/json

pub fn count() -> Result<Int, Error> !Sql {
    Sql.execute("DELETE FROM nothing")
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn short_method_name_one_letter_from_another_is_not_suggested() {
    let source = r#"
pub fn demo() -> Int {
    [3, 1].pip()
}
"#;

    assert!(
        only_help(source).starts_with("`List<Int>` has these methods: "),
        "{}",
        only_help(source)
    );
}

#[test]
fn set_on_a_map_points_to_the_index_assignment() {
    let source = r#"
pub fn demo() -> Int {
    var counts: Map<String, Int> = {}
    counts.set("k", 1)
    1
}
"#;

    assert_eq!(
        only_help(source),
        "a map is written with an index: `counts[\"k\"] = 1` adds the key or replaces its value (`counts` must be a `var`)"
    );
}

#[test]
fn typo_in_a_longer_method_name_is_still_suggested() {
    let source = r#"
use std/text

pub fn demo() -> Bool {
    "abc".contians("a")
}
"#;

    assert!(
        only_help(source).starts_with("did you mean `contains`?"),
        "{}",
        only_help(source)
    );
}

#[test]
fn step_by_on_a_range_says_that_a_range_has_no_step() {
    let source = r#"
pub fn demo() -> Int {
    var total = 0
    for i in (0..10).step_by(2) {
        total += i
    }
    total
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["type `List<Int>` has no method `step_by`".to_string()],
            "a range counts up by one from `start` to `end`: compute other values inside the loop, `for i in 0..n { let value = first + i * step ... }`".to_string()
        )
    );
}

fn method_on_an_optional(call: &str) -> (Vec<String>, String) {
    let source = format!(
        r#"
pub fn demo() -> String {{
    let head: Int? = Some(1)
    let outcome = {call}
    "${{outcome}}"
}}
"#
    );
    (messages(&source), only_help(&source))
}

fn method_on_a_result(call: &str) -> (Vec<String>, String) {
    let source = format!(
        r#"
fn risky() -> Result<Int, String> {{ Err("boom") }}

pub fn demo() -> String {{
    let outcome = risky()
    let seen = {call}
    "${{seen}}"
}}
"#
    );
    (messages(&source), only_help(&source))
}

#[test]
fn unwrap_or_on_an_optional_points_to_the_fallback_operator() {
    assert_eq!(
        method_on_an_optional("head.unwrap_or(0)"),
        (
            vec!["type `Int?` has no method `unwrap_or`".to_string()],
            "an optional has no methods: write the fallback as `head ?? 0`".to_string()
        )
    );
}

#[test]
fn is_some_on_an_optional_points_to_the_comparison_with_none() {
    assert_eq!(
        method_on_an_optional("head.is_some()"),
        (
            vec!["type `Int?` has no method `is_some`".to_string()],
            "an optional has no methods: test for a value with `head != None`".to_string()
        )
    );
}

#[test]
fn is_none_on_an_optional_points_to_the_comparison_with_none() {
    assert_eq!(
        method_on_an_optional("head.is_none()"),
        (
            vec!["type `Int?` has no method `is_none`".to_string()],
            "an optional has no methods: test for no value with `head == None`".to_string()
        )
    );
}

#[test]
fn ok_or_on_an_optional_points_to_let_else_and_match() {
    assert_eq!(
        method_on_an_optional(r#"head.ok_or("empty")"#),
        (
            vec!["type `Int?` has no method `ok_or`".to_string()],
            "an optional has no methods: turn `None` into an error with `let Some(x) = head else { return Err(...) }`, or with `match head { Some(x) => Ok(x), None => Err(...) }`".to_string()
        )
    );
}

#[test]
fn map_on_an_optional_points_to_the_forms_that_exist() {
    assert_eq!(
        method_on_an_optional("head.map(fn(n) { n + 1 })"),
        (
            vec!["type `Int?` has no method `map`".to_string()],
            "an optional has no methods: give a fallback with `head ?? fallback`, leave early with `let Some(x) = head else { return ... }`, pass `None` on with `head?` in a function that returns an optional, reach into the value with `head?.field`, or handle both cases with `match head { Some(x) => ..., None => ... }`".to_string()
        )
    );
}

#[test]
fn unwrap_or_on_a_result_points_to_match() {
    assert_eq!(
        method_on_a_result("outcome.unwrap_or(0)"),
        (
            vec!["type `Result<Int, String>` has no method `unwrap_or`".to_string()],
            "a `Result` has no methods: write the fallback as `match outcome { Ok(x) => x, Err(_) => 0 }`".to_string()
        )
    );
}

#[test]
fn is_ok_on_a_result_points_to_match() {
    assert_eq!(
        method_on_a_result("outcome.is_ok()"),
        (
            vec!["type `Result<Int, String>` has no method `is_ok`".to_string()],
            "a `Result` has no methods: test for success with `match outcome { Ok(_) => true, Err(_) => false }`".to_string()
        )
    );
}

#[test]
fn is_err_on_a_result_points_to_match() {
    assert_eq!(
        method_on_a_result("outcome.is_err()"),
        (
            vec!["type `Result<Int, String>` has no method `is_err`".to_string()],
            "a `Result` has no methods: test for failure with `match outcome { Ok(_) => false, Err(_) => true }`".to_string()
        )
    );
}

#[test]
fn map_err_on_a_result_points_to_the_forms_that_exist() {
    assert_eq!(
        method_on_a_result("outcome.map_err(fn(error) { 1 })"),
        (
            vec!["type `Result<Int, String>` has no method `map_err`".to_string()],
            "a `Result` has no methods: pass the error on with `outcome?` (in a function that returns a `Result`, or in a `test`), or handle both cases with `match outcome { Ok(x) => ..., Err(error) => ... }` or `let Ok(x) = outcome else { return ... }`".to_string()
        )
    );
}

#[test]
fn forms_named_in_the_optional_and_result_helps_compile() {
    let source = r#"
fn risky() -> Result<Int, String> { Err("boom") }

fn first(head: Int?) -> Result<Int, String> {
    let Some(x) = head else { return Err("empty") }
    Ok(x)
}

fn second(head: Int?) -> Result<Int, String> {
    match head { Some(x) => Ok(x), None => Err("empty") }
}

pub fn demo() -> String {
    let head: Int? = Some(1)
    let outcome = risky()
    let fallback = head ?? 0
    let present = head != None
    let absent = head == None
    let result_fallback = match outcome { Ok(x) => x, Err(_) => 0 }
    let succeeded = match outcome { Ok(_) => true, Err(_) => false }
    let failed = match outcome { Ok(_) => false, Err(_) => true }
    "${fallback} ${present} ${absent} ${result_fallback} ${succeeded} ${failed} ${first(head)} ${second(head)}"
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn for_over_a_string_points_to_chars() {
    let source = r#"
pub fn demo() -> Int {
    let text = "abc"
    var count = 0
    for c in text {
        count += 1
    }
    count
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["cannot iterate over `String` in `for` loop".to_string()],
            "a `String` is not a list: go through its characters with `for c in text.chars() { ... }`".to_string()
        )
    );
}

#[test]
fn for_over_a_list_of_characters_is_fine() {
    let source = r#"use std/text


pub fn demo() -> List<String> {
    for c in "abc".chars() { c.to_upper() }
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn split_with_a_separator_is_fine() {
    let source = r#"use std/text


pub fn demo() -> List<String> {
    "a,b".split(",")
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

fn conversion(result_type: &str, expression: &str) -> (Vec<String>, String) {
    let source = format!(
        "pub fn convert(price: Decimal, count: Int, ratio: Float) -> {result_type} {{\n    {expression}\n}}\n"
    );
    (messages(&source), only_help(&source))
}

#[test]
fn to_int_on_a_decimal_points_to_int_from_decimal() {
    assert_eq!(
        conversion("Int", "price.to_int()"),
        (
            vec!["type `Decimal` has no method `to_int`".to_string()],
            "`Int.from_decimal(price)` cuts off the fraction; for the nearest `Int` round first: `Int.from_decimal(price.round(0))`".to_string()
        )
    );
}

#[test]
fn to_float_on_an_int_points_to_float_from_int() {
    assert_eq!(
        conversion("Float", "count.to_float()"),
        (
            vec!["type `Int` has no method `to_float`".to_string()],
            "`count` is an `Int`, convert it with `Float.from_int(count)`".to_string()
        )
    );
}

#[test]
fn to_float_on_a_decimal_points_to_float_from_decimal() {
    assert_eq!(
        conversion("Float", "price.to_float()"),
        (
            vec!["type `Decimal` has no method `to_float`".to_string()],
            "`price` is a `Decimal`, convert it with `Float.from_decimal(price)`".to_string()
        )
    );
}

#[test]
fn to_int_on_a_float_points_to_int_from_float_and_round() {
    assert_eq!(
        conversion("Int", "ratio.to_int()"),
        (
            vec!["type `Float` has no method `to_int`".to_string()],
            "`Int.from_float(ratio)` cuts off the fraction; `ratio.round()` is the nearest `Int`"
                .to_string()
        )
    );
}

#[test]
fn to_decimal_on_a_float_points_to_decimal_parse_of_its_text() {
    assert_eq!(
        conversion("Decimal", "ratio.to_decimal()"),
        (
            vec!["type `Float` has no method `to_decimal`".to_string()],
            "not every `Float` is a decimal number (`NaN`, infinity), so the way goes through its text: `Decimal.parse(\"${ratio}\")` returns a `Decimal?`".to_string()
        )
    );
}

#[test]
fn decimal_from_float_points_to_decimal_parse_of_its_text() {
    assert_eq!(
        conversion("Decimal", "Decimal.from_float(ratio)"),
        (
            vec!["type `Decimal` has no static method `from_float`".to_string()],
            "not every `Float` is a decimal number (`NaN`, infinity), so the way goes through its text: `Decimal.parse(\"${value}\")` returns a `Decimal?`".to_string()
        )
    );
}

#[test]
fn to_fixed_on_a_decimal_points_to_round() {
    assert_eq!(
        conversion("String", "price.to_fixed(2)"),
        (
            vec!["type `Decimal` has no method `to_fixed`".to_string()],
            "`price.round(2)` rounds to 2 fractional digits and keeps them (`19.9d.round(2)` is `19.90`); put it into text with `\"${price.round(2)}\"`".to_string()
        )
    );
}

#[test]
fn round_on_a_decimal_without_an_argument_asks_for_the_digits() {
    assert_eq!(
        conversion("Decimal", "price.round()"),
        (
            vec!["`round` expects 1 argument, found 0".to_string()],
            "say how many fractional digits to keep: `price.round(2)`, or `price.round(0)` for none (`Int.from_decimal(price.round(0))` is the nearest `Int`)".to_string()
        )
    );
}

#[test]
fn round_on_a_decimal_to_a_negative_number_of_digits_is_an_error() {
    assert_eq!(
        conversion("Decimal", "price.round(-1)"),
        (
            vec![
                "`round` needs a number of fractional digits from 0 to 18, found `-1`".to_string()
            ],
            "`price.round(2)` keeps two fractional digits, `price.round(0)` none".to_string()
        )
    );
}

#[test]
fn rust_cast_to_float_is_one_error_pointing_to_float_from_int() {
    assert_eq!(
        conversion("Float", "count as Float"),
        (
            vec!["`as` casts are not used in RustScript".to_string()],
            "convert with a function of the target type: `Float.from_int(count)` for an `Int`, `Float.from_decimal(count)` for a `Decimal`".to_string()
        )
    );
}

#[test]
fn rust_cast_to_a_rust_integer_type_points_to_the_int_conversions() {
    assert_eq!(
        conversion("Int", "price as i64"),
        (
            vec!["`as` casts are not used in RustScript".to_string()],
            "convert with a function of the target type: `Int.from_decimal(price)` for a `Decimal`, `Int.from_float(price)` for a `Float` (both cut off the fraction)".to_string()
        )
    );
}

#[test]
fn rust_cast_to_decimal_points_to_decimal_from_int() {
    assert_eq!(
        conversion("Decimal", "(count + 1) as Decimal"),
        (
            vec!["`as` casts are not used in RustScript".to_string()],
            "convert with a function of the target type: `Decimal.from_int(value)` for an `Int`"
                .to_string()
        )
    );
}

#[test]
fn each_rust_cast_in_an_expression_is_reported_once() {
    let source = r#"
pub fn share(part: Int, whole: Int) -> Float {
    part as f64 / whole as f64
}
"#;

    assert_eq!(
        messages(source),
        vec!["`as` casts are not used in RustScript"; 2]
    );
}

#[test]
fn conversions_between_the_number_types_compile() {
    let source = r#"
pub fn demo() -> String {
    let price = 19.99d
    let count = 3
    let ratio = 2.5
    let whole: Int = Int.from_decimal(price)
    let nearest: Int = Int.from_decimal(price.round(0))
    let cut: Int = Int.from_float(ratio)
    let wide: Float = Float.from_int(count)
    let loose: Float = Float.from_decimal(price)
    let exact: Decimal = Decimal.from_int(count)
    let back: Decimal? = Decimal.parse("${ratio}")
    let money: Decimal = (price / 3d).round(2)
    "${whole} ${nearest} ${cut} ${wide} ${loose} ${exact} ${back} ${money} ${price.round(2)}"
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

fn binding_of_type(annotation: &str, value: &str) -> (Vec<String>, String) {
    let source = format!(
        "pub fn demo() -> Int {{\n    let value: {annotation} = {value}\n    let _ = value\n    1\n}}\n"
    );
    (messages(&source), only_help(&source))
}

#[test]
fn rust_hash_map_type_points_to_map() {
    assert_eq!(
        binding_of_type("HashMap<String, Int>", "{}"),
        (
            vec!["unknown type `HashMap`".to_string()],
            "the RustScript type is `Map<K, V>`: write `Map<String, Int>`".to_string()
        )
    );
}

#[test]
fn rust_vec_type_points_to_list() {
    assert_eq!(
        binding_of_type("Vec<String>", "[]"),
        (
            vec!["unknown type `Vec`".to_string()],
            "the RustScript type is `List<T>`: write `List<String>`".to_string()
        )
    );
}

#[test]
fn rust_number_and_text_types_point_to_the_rustscript_type() {
    let helps: Vec<String> = ["i64", "usize", "u8", "f64", "bool", "str", "string"]
        .into_iter()
        .map(|rust_type| binding_of_type(rust_type, "1").1)
        .collect();

    assert_eq!(
        helps,
        vec![
            "the RustScript type is `Int`",
            "the RustScript type is `Int`",
            "the RustScript type is `Int`",
            "the RustScript type is `Float`",
            "the RustScript type is `Bool`",
            "the RustScript type is `String`",
            "the RustScript type is `String`"
        ]
    );
}

#[test]
fn rust_type_inside_another_type_is_named_once() {
    let source = "pub fn demo() -> Int {\n    let value: List<VecDeque<i32>> = []\n    1\n}\n";

    assert_eq!(
        (messages(source), helps(source)),
        (
            vec![
                "unknown type `VecDeque`".to_string(),
                "unknown type `i32`".to_string()
            ],
            vec![
                "the RustScript type is `List<T>`".to_string(),
                "the RustScript type is `Int`".to_string()
            ]
        )
    );
}

#[test]
fn type_that_is_no_rust_name_keeps_the_general_help() {
    assert_eq!(
        binding_of_type("Invoice", "1").1,
        "check spelling or declare `struct` / `enum` before using it"
    );
}

#[test]
fn struct_named_like_a_rust_type_is_fine() {
    let source = r#"
pub struct Vec { pub x: Float, pub y: Float }

pub fn demo() -> Float {
    let point: Vec = Vec { x: 1.0, y: 2.0 }
    point.x
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

fn expression(expression: &str) -> (Vec<String>, String) {
    let source = format!("pub fn demo() -> Int {{\n    let value = {expression}\n    1\n}}\n");
    (messages(&source), only_help(&source))
}

#[test]
fn rust_vec_new_points_to_the_empty_list() {
    assert_eq!(
        expression("Vec::new()"),
        (
            vec!["`Vec::new()` is not used in RustScript".to_string()],
            "`Vec` is `List<T>` in RustScript: an empty list is written `[]`, with the type on the binding: `var items: List<String> = []`".to_string()
        )
    );
}

#[test]
fn rust_hash_map_new_points_to_the_empty_map() {
    assert_eq!(
        expression("HashMap::new()"),
        (
            vec!["`HashMap::new()` is not used in RustScript".to_string()],
            "`HashMap` is `Map<K, V>` in RustScript: an empty map is written `{}`, with the type on the binding: `var totals: Map<String, Int> = {}`".to_string()
        )
    );
}

#[test]
fn rust_constructors_written_with_a_dot_get_the_same_help() {
    assert_eq!(
        (
            expression("Vec.new()"),
            expression("BTreeMap.new()").1,
            expression("Vec::with_capacity(8)").1
        ),
        (
            (
                vec!["`Vec.new()` is not used in RustScript".to_string()],
                expression("Vec::new()").1
            ),
            expression("BTreeMap::new()").1,
            expression("Vec::new()").1
        )
    );
}

#[test]
fn rust_type_name_used_as_a_value_points_to_the_rustscript_type() {
    assert_eq!(
        expression("HashMap"),
        (
            vec!["unknown identifier `HashMap`".to_string()],
            "the RustScript type is `Map<K, V>`; a map is written `{key: value}`, an empty one `{}`".to_string()
        )
    );
}

#[test]
fn rust_static_call_on_a_number_type_points_to_the_rustscript_type() {
    assert_eq!(
        expression("i64::from(3)"),
        (
            vec!["`i64::from` is not an enum variant".to_string()],
            "the RustScript type is `Int`".to_string()
        )
    );
}

#[test]
fn rust_option_type_points_to_the_question_mark_type() {
    assert_eq!(
        binding_of_type("Option<Int>", "None"),
        (
            vec!["unknown type `Option`".to_string()],
            "an optional is written `T?`: write `Int?`".to_string()
        )
    );
}

#[test]
fn rust_option_type_in_a_signature_is_one_error() {
    let source = r#"
pub fn first(items: List<String>) -> Option<String> {
    items[0]
}
"#;

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["unknown type `Option`".to_string()],
            "an optional is written `T?`: write `String?`".to_string()
        )
    );
}

#[test]
fn rust_import_with_one_path_separator_is_one_error() {
    let source = program_with_import("use std::fmt;");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["this `use` line is not a RustScript import".to_string()],
            IMPORT_HELP.to_string()
        )
    );
}

#[test]
fn import_of_a_built_in_type_from_an_unknown_module_names_the_type() {
    let source = program_with_import("use decimal::Decimal");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["`Decimal` is a built-in type and needs no import".to_string()],
            IMPORT_HELP.to_string()
        )
    );
}

#[test]
fn import_of_an_unknown_standard_module_lists_the_standard_modules() {
    let source = program_with_import("use std/stats::{Stats}");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["`std/stats` is not a standard module".to_string()],
            "the standard modules are `std/sql`, `std/http`, `std/json`, `std/crypto`, `std/fs`, `std/env`, `std/clock`, `std/proc`, `std/log`, `std/list`, `std/map`, `std/text`, `std/url`, `std/encoding`, `std/math`, `std/random`, `std/path`, `std/regex`, `std/html`, `std/xml`, `std/net`, `std/mail`, `std/state`, `std/image`, `std/template` and `std/errors`; built-in types and functions need no import".to_string()
        )
    );
}

#[test]
fn import_of_the_former_std_archive_names_the_leaf() {
    let source = program_with_import("use std/archive::{Entry}");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["`std/archive` is not a standard module: it is the official leaf `archive`".to_string()],
            "add the leaf `archive` from `leafs/` of the RustScript repository to `[dependencies]` in `rsc.toml` and write `use archive::{Compression, Entry, Error}`".to_string()
        )
    );
}

#[test]
fn import_of_a_package_the_project_does_not_declare_is_one_error() {
    let source = program_with_import("use money_utils::{round_half_up}");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec![
                "`money_utils` is neither a module of this project, a package it declares nor a standard module"
                    .to_string()
            ],
            "a module is a folder with `.rsx` files in the source folder (there is none yet); a package is imported by the name it has under `[dependencies]` in `rsc.toml`; built-in types and functions need no import".to_string()
        )
    );
}

#[test]
fn import_of_a_folder_from_a_file_outside_a_project_is_an_error() {
    let source = program_with_import("use app/billing");

    assert_eq!(
        messages(&source),
        vec![
            "`app/billing` is neither a module of this project, a package it declares nor a standard module"
        ]
    );
}

#[test]
fn mistake_behind_a_rejected_import_is_still_reported() {
    let source = "use std::fmt;\n\npub fn price() -> Decimal {\n    19\n}\n";

    assert_eq!(messages(source).len(), 2);
}

#[test]
fn line_in_the_shape_of_rust_gets_its_semicolon_and_its_mistake_reported_together() {
    let source = "pub fn demo() -> Int {\n    var totals: Map<String, Int> = Map::new();\n    totals.len()\n}\n";

    assert_eq!(
        messages(source),
        vec![
            "`Map::new()` is not used in RustScript",
            "a line does not end with `;`"
        ]
    );
}

const EMPTY_MAP_HELP: &str = "an empty map is written `{}`, with the type on the binding: `var totals: Map<String, Int> = {}`";
const EMPTY_LIST_HELP: &str =
    "an empty list is written `[]`, with the type on the binding: `var items: List<String> = []`";
const EMPTY_STRING_HELP: &str = "an empty string is written `\"\"`: `var text = \"\"`";

fn constructor(annotation: &str, call: &str) -> (Vec<String>, String) {
    let source = format!(
        "pub fn demo() -> Int {{\n    var value: {annotation} = {call}\n    let _ = value\n    1\n}}\n"
    );
    (messages(&source), only_help(&source))
}

#[test]
fn map_new_points_to_the_empty_map_literal() {
    assert_eq!(
        constructor("Map<String, Int>", "Map::new()"),
        (
            vec!["`Map::new()` is not used in RustScript".to_string()],
            EMPTY_MAP_HELP.to_string()
        )
    );
}

#[test]
fn list_new_points_to_the_empty_list_literal() {
    assert_eq!(
        constructor("List<String>", "List::new()"),
        (
            vec!["`List::new()` is not used in RustScript".to_string()],
            EMPTY_LIST_HELP.to_string()
        )
    );
}

#[test]
fn string_new_points_to_the_empty_string_literal() {
    assert_eq!(
        constructor("String", "String::new()"),
        (
            vec!["`String::new()` is not used in RustScript".to_string()],
            EMPTY_STRING_HELP.to_string()
        )
    );
}

#[test]
fn constructors_of_built_in_types_written_with_a_dot_read_the_same() {
    assert_eq!(
        [
            constructor("Map<String, Int>", "Map.new()"),
            constructor("List<String>", "List.new()"),
            constructor("String", "String.new()"),
        ],
        [
            (
                vec!["`Map.new()` is not used in RustScript".to_string()],
                EMPTY_MAP_HELP.to_string()
            ),
            (
                vec!["`List.new()` is not used in RustScript".to_string()],
                EMPTY_LIST_HELP.to_string()
            ),
            (
                vec!["`String.new()` is not used in RustScript".to_string()],
                EMPTY_STRING_HELP.to_string()
            ),
        ]
    );
}

#[test]
fn rust_and_rustscript_collection_constructors_end_in_the_same_help() {
    assert_eq!(
        (
            expression("Vec::new()").1,
            expression("HashMap::new()").1,
            expression("List::with_capacity(8)").1,
            expression("Map::default()").1
        ),
        (
            format!("`Vec` is `List<T>` in RustScript: {EMPTY_LIST_HELP}"),
            format!("`HashMap` is `Map<K, V>` in RustScript: {EMPTY_MAP_HELP}"),
            EMPTY_LIST_HELP.to_string(),
            EMPTY_MAP_HELP.to_string()
        )
    );
}

#[test]
fn empty_literals_named_in_the_constructor_helps_compile() {
    let source = r#"
pub fn demo() -> Int {
    var totals: Map<String, Int> = {}
    var items: List<String> = []
    var text = ""
    totals["a"] = 1
    items.push("a")
    text = "b"
    totals.len() + items.len() + text.len()
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn static_method_new_of_a_struct_of_the_program_is_fine() {
    let source = r#"
pub struct Vec { pub size: Int }

impl Vec {
    pub fn new() -> Vec { Vec { size: 0 } }
}

pub fn demo() -> Int {
    Vec.new().size
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

const LIST_USED_DIRECTLY_HELP: &str = "a list is used directly, with no `.iter()` before and no `.collect()` after: `for entry in entries { ... }`";

fn loop_over(header: &str) -> (Vec<String>, String) {
    let source = format!(
        r#"
pub struct Entry {{ pub name: String, pub score: Int }}

pub fn demo() -> Int {{
    let entries: List<Entry> = []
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
    (messages(&source), only_help(&source))
}

#[test]
fn iter_on_a_list_in_a_for_header_says_the_list_is_used_directly() {
    assert_eq!(
        loop_over("for entry in entries.iter()"),
        (
            vec!["type `List<Entry>` has no method `iter`".to_string()],
            LIST_USED_DIRECTLY_HELP.to_string()
        )
    );
}

#[test]
fn into_iter_on_a_list_gets_the_same_help_as_iter() {
    assert_eq!(
        loop_over("for entry in entries.into_iter()").1,
        LIST_USED_DIRECTLY_HELP
    );
}

#[test]
fn iter_map_collect_on_a_list_is_one_error() {
    assert_eq!(
        loop_over("for name in entries.iter().map(fn(entry) { entry.name }).collect()"),
        (
            vec!["type `List<Entry>` has no method `iter`".to_string()],
            LIST_USED_DIRECTLY_HELP.to_string()
        )
    );
}

#[test]
fn collect_on_its_own_gets_the_same_explanation() {
    assert_eq!(
        loop_over("for name in entries.collect()"),
        (
            vec!["type `List<Entry>` has no method `collect`".to_string()],
            LIST_USED_DIRECTLY_HELP.to_string()
        )
    );
}

#[test]
fn enumerate_on_a_list_points_to_a_loop_over_its_positions() {
    assert_eq!(
        loop_over("for pair in entries.enumerate()"),
        (
            vec!["type `List<Entry>` has no method `enumerate`".to_string()],
            "a list has no `enumerate`: loop over its positions, `for i in 0..entries.len() { let Some(entry) = entries[i] else { continue } ... }`".to_string()
        )
    );
}

#[test]
fn iter_on_a_map_points_to_the_loop_over_keys_and_values() {
    assert_eq!(
        loop_over("for (name, total) in totals.iter()"),
        (
            vec!["type `Map<String, Int>` has no method `iter`".to_string()],
            "a map is used directly: `for (key, value) in totals { ... }` visits every key with its value, in insertion order (`totals.keys()` and `totals.values()` are lists)".to_string()
        )
    );
}

#[test]
fn entries_on_a_map_gets_the_same_help_as_iter() {
    assert_eq!(
        loop_over("for pair in totals.entries()").1,
        loop_over("for pair in totals.iter()").1
    );
}

#[test]
fn loops_named_in_the_iter_helps_compile() {
    let (list_loop, map_loop, positions) = (
        loop_over_is_fine("for _ in entries"),
        loop_over_is_fine("for (_, _) in totals"),
        loop_over_is_fine("for _ in 0..entries.len()"),
    );

    assert_eq!(
        (list_loop, map_loop, positions),
        (Vec::<String>::new(), Vec::new(), Vec::new())
    );
}

fn loop_over_is_fine(header: &str) -> Vec<String> {
    let source = format!(
        r#"
use std/map

pub struct Entry {{ pub name: String, pub score: Int }}

pub fn demo() -> Int {{
    let entries: List<Entry> = []
    var totals: Map<String, Int> = {{}}
    totals["a"] = 1
    var count = 0
    {header} {{
        count += 1
    }}
    let names = for entry in entries {{
        entry.name
    }}
    let high = for entry in entries {{
        if !(entry.score > 1) {{ continue }}
        entry
    }}
    count + names.len() + high.len() + totals.keys().len() + totals.values().len()
}}
"#
    );
    messages(&source)
}

#[test]
fn unknown_identifier_help_shows_what_an_import_looks_like() {
    let source =
        "pub fn demo() -> Int {\n    let value = Sql.execute(\"DELETE FROM nothing\")\n    1\n}\n";

    assert_eq!(
        (messages(source)[0].clone(), helps(source)[0].clone()),
        (
            "capability `Sql` is not imported in this file".to_string(),
            "a capability of a standard module is imported by name, like a type: `use std/sql::{Sql}`".to_string()
        )
    );
}

fn test_ending_in(last_line: &str) -> Vec<String> {
    let source = format!(
        "fn risky() -> Result<Int, String> {{ Err(\"boom\") }}\n\ntest \"t\" {{\n    assert(true)\n    {last_line}\n}}\n"
    );
    messages(&source)
}

#[test]
fn result_as_the_last_expression_of_a_test_is_an_error() {
    assert_eq!(
        test_ending_in("risky()"),
        vec!["the `Result<Int, String>` of this expression is ignored"]
    );
}

#[test]
fn result_of_a_mock_block_as_the_last_expression_of_a_test_is_an_error() {
    let source = r#"
use std/sql::{Sql, Error}

fn purge() -> Result<Int, Error> !Sql {
    Sql.execute("DELETE FROM a")
}

test "t" {
    mock Sql {
        execute(_sql, _params) => Err(Error { message: "refused" })
    } in {
        purge()
    }
}
"#;

    assert_eq!(
        messages(source),
        vec!["the `Result<Int, Error>` of this expression is ignored"]
    );
}

#[test]
fn handled_result_as_the_last_expression_of_a_test_is_fine() {
    let endings = [
        test_ending_in("risky()?"),
        test_ending_in("let _ = risky()"),
        test_ending_in("assert_eq(risky(), Err(\"boom\"))"),
    ];

    assert_eq!(endings, [Vec::<String>::new(), Vec::new(), Vec::new()]);
}

#[test]
fn import_of_a_name_the_standard_module_does_not_have_is_an_error() {
    let source = program_with_import("use std/sql::{Sql, Query}");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["`std/sql` has no item `Query`".to_string()],
            "`std/sql` has `Error`, `ErrorKind` and `Sql`: `use std/sql::{Error, ErrorKind, Sql}`"
                .to_string()
        )
    );
}

#[test]
fn every_unknown_name_of_an_import_is_reported() {
    let source = program_with_import("use std/http::{Http, Reply, Router}");

    assert_eq!(
        messages(&source),
        vec![
            "`std/http` has no item `Reply`",
            "`std/http` has no item `Router`"
        ]
    );
}

#[test]
fn built_in_type_in_a_standard_import_is_told_to_go() {
    let source = program_with_import("use std/clock::{Clock, DateTime}");

    assert_eq!(
        (messages(&source), only_help(&source)),
        (
            vec!["`DateTime` is a built-in type and needs no import".to_string()],
            "remove `DateTime` from the `use` line: built-in types are always available"
                .to_string()
        )
    );
}

#[test]
fn imports_of_what_the_standard_modules_have_are_fine() {
    let source = program_with_import(
        "use std/sql::{Sql, Error}\nuse std/http::{Http, Method, Request, Response, SseEvent, MultipartPart}\nuse std/json::{Json}\nuse std/crypto::{Crypto}\nuse std/fs::{Fs}\nuse std/env::{Env}\nuse std/clock::{Clock}\nuse std/proc::{Proc, ProcOutput}\nuse std/log::{Log}",
    );

    assert_eq!(messages(&source), Vec::<String>::new());
}
