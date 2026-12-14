//! `mock` only in tests, `Json` as a standard type, the text of a composite
//! value, `requires` on constant `Decimal`s and a default, and `DateTime.parse`
//! with an offset.

use rsc_conformance::{check_source, run_source};

fn one_error(source: &str) -> (String, String) {
    let mut errors = check_source(source);
    assert_eq!(
        errors.len(),
        1,
        "{:#?}",
        errors.iter().map(|e| e.message.clone()).collect::<Vec<_>>()
    );
    let error = errors.remove(0);
    (error.message, error.help.unwrap_or_default())
}

fn pair(message: &str, help: &str) -> (String, String) {
    (message.to_string(), help.to_string())
}

fn printed(body: &str) -> String {
    run_source(&format!("fn main() {{\n{body}\n}}\n")).unwrap_or_else(|error| error)
}

#[test]
fn mock_in_a_function_is_an_error() {
    let source = "capability Store {\n    fn get() -> Int\n}\n\nfn main() {\n    mock Store {\n        get() => 1,\n    } in {\n        println(\"a\")\n    }\n}\n";

    assert_eq!(
        one_error(source),
        pair(
            "`mock` is only for tests",
            "move this into `test \"…\" { … }`"
        )
    );
}

#[test]
fn json_without_its_import_is_one_error() {
    let source = "fn f(j: Json) -> Int {\n    match j {\n        Json::Null => 1,\n        _ => 2,\n    }\n}\n";
    let (message, help) = {
        let errors = check_source(source);
        assert_eq!(
            errors.len(),
            1,
            "{:#?}",
            errors.iter().map(|e| &e.message).collect::<Vec<_>>()
        );
        (
            errors[0].message.clone(),
            errors[0].help.clone().unwrap_or_default(),
        )
    };

    assert_eq!(
        (message, help),
        pair(
            "`Json` is not imported in this file",
            "a type of a standard module is imported by name: `use std/json::{Json}`"
        )
    );
}

#[test]
fn tuple_is_written_as_a_tuple() {
    assert_eq!(printed("    println(\"${(1, \"a\")}\")"), "(1, \"a\")");
}

#[test]
fn list_map_option_are_written_as_literals() {
    assert_eq!(
        printed(
            "    let m: Map<String, Int> = {\"a\": 1}\n    let o: Int? = Some(1)\n    println(\"${[1, 2]} ${m} ${o}\")"
        ),
        "[1, 2] {\"a\": 1} Some(1)"
    );
}

#[test]
fn map_iteration_item_is_written_as_a_tuple() {
    assert_eq!(
        printed(
            "    let m: Map<String, Int> = {\"a\": 1}\n    for kv in m {\n        println(\"${kv}\")\n    }"
        ),
        "(\"a\", 1)"
    );
}

#[test]
fn struct_and_enum_are_written_as_literals() {
    let source = "struct Point {\n    x: Int,\n}\n\nenum Shape {\n    Circle(Float),\n}\n\nfn main() {\n    println(\"${Point { x: 1 }} ${Shape::Circle(1.5)}\")\n}\n";

    assert_eq!(
        run_source(source),
        Ok("Point { x: 1 } Shape::Circle(1.5)".to_string())
    );
}

#[test]
fn text_inside_a_composite_is_quoted_and_escaped() {
    assert_eq!(
        printed("    println(\"${[\"a\\\"b\", \"c\\nd\"]}\")"),
        "[\"a\\\"b\", \"c\\nd\"]"
    );
}

const POSITIVE: &str =
    "fn pay(d: Decimal) -> Decimal\nrequires d > 0d else \"an amount is positive\"\n{\n    d\n}\n";

#[test]
fn constant_negative_decimal_breaks_a_condition_at_compile_time() {
    let source = format!("{POSITIVE}\nfn main() {{\n    println(\"${{pay(-1d)}}\")\n}}\n");

    assert_eq!(
        one_error(&source),
        pair("`pay` requires `d > 0d`", "an amount is positive")
    );
}

#[test]
fn constant_decimal_sum_is_folded() {
    let source =
        format!("{POSITIVE}\nfn main() {{\n    println(\"${{pay(0.50d - 1.25d)}}\")\n}}\n");

    assert_eq!(one_error(&source).0, "`pay` requires `d > 0d`");
}

#[test]
fn positive_constant_decimal_is_accepted() {
    let source =
        format!("{POSITIVE}\nfn main() {{\n    println(\"${{pay(0.10d + 0.20d)}}\")\n}}\n");

    assert_eq!(run_source(&source), Ok("0.30".to_string()));
}

#[test]
fn condition_that_divides_by_a_constant_zero_is_an_error() {
    let source = "fn share(total: Int, parts: Int) -> Int\nrequires total / parts > 1 else \"a share is more than one\"\n{\n    total / parts\n}\n\nfn main() {\n    println(\"${share(10, 0)}\")\n}\n";

    assert_eq!(one_error(source).0, "division by zero in `requires`");
}

#[test]
fn default_that_breaks_its_own_requires_is_reported_once_at_the_declaration() {
    let source = "fn page(size: Int = 0) -> Int\nrequires size > 0 else \"a page holds at least one item\"\n{\n    size\n}\n\nfn main() {\n    println(\"${page()}\")\n    println(\"${page()}\")\n}\n";
    let errors = check_source(source);

    assert_eq!(
        errors
            .iter()
            .map(|error| (error.message.as_str(), error.span.start))
            .collect::<Vec<_>>(),
        [(
            "the default of `size` breaks `size > 0`",
            source.find("= 0").unwrap() as u32 + 2
        )]
    );
}

#[test]
fn explicit_argument_still_checked_at_the_call() {
    let source = "fn page(size: Int = 5) -> Int\nrequires size > 0 else \"a page holds at least one item\"\n{\n    size\n}\n\nfn main() {\n    println(\"${page(0)}\")\n}\n";

    assert_eq!(one_error(source).0, "`page` requires `size > 0`");
}

#[test]
fn date_time_parse_accepts_an_offset_and_converts_to_utc() {
    assert_eq!(
        printed(
            "    let t = DateTime.parse(\"2026-01-02T03:04:05+02:00\") ?? DateTime.from_unix(0)\n    println(t.to_iso())"
        ),
        "2026-01-02T01:04:05Z"
    );
}

#[test]
fn date_time_parse_accepts_a_negative_offset() {
    assert_eq!(
        printed(
            "    let t = DateTime.parse(\"2026-01-02T03:04:05-05:30\") ?? DateTime.from_unix(0)\n    println(t.to_iso())"
        ),
        "2026-01-02T08:34:05Z"
    );
}

#[test]
fn date_time_parse_rejects_a_bad_offset() {
    assert_eq!(
        printed(
            "    let t = DateTime.parse(\"2026-01-02T03:04:05+25:00\")\n    println(\"${t == None}\")"
        ),
        "true"
    );
}

#[test]
fn sort_by_key_puts_a_nan_key_after_every_number() {
    let source = "use std/list\n\npub fn main() {\n    let keys = [3.0, 0.0 / 0.0, 1.0, -1.0]\n    println(\"${keys.sort_by_key(fn(x: Float) -> Float { x })}\")\n}\n";

    assert_eq!(run_source(source), Ok("[-1, 1, 3, NaN]".to_string()));
}

#[test]
fn skip_outside_a_test_is_a_compile_error() {
    let errors = rsc_conformance::check_source("fn f() {\n    skip(\"later\")\n}\n");

    assert_eq!(
        errors.first().map(|error| error.message.as_str()),
        Some("`skip` is written inside a `test`")
    );
}

#[test]
fn fuzz_outside_a_test_is_a_compile_error() {
    let errors = rsc_conformance::check_source(
        "fn f() {\n    fuzz([\"a\"], fn(text) { assert(text != \"\") })\n}\n",
    );

    assert_eq!(
        errors.first().map(|error| error.message.as_str()),
        Some("`fuzz` is written inside a `test`")
    );
}

#[test]
fn fuzz_with_int_inputs_names_the_two_input_types() {
    let errors = rsc_conformance::check_source(
        "test \"ints\" {\n    fuzz([1, 2], fn(n) { assert(n > 0) })\n}\n",
    );

    assert_eq!(
        errors.first().map(|error| error.message.as_str()),
        Some("`fuzz` tries inputs of type `Bytes` or `String`, found `Int`")
    );
}
