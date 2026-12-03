//! Forms the compiler accepted without looking: a struct built by a call, a
//! variant pattern with the wrong number of parts, a compound assignment to
//! an element, a `mock` arm with other parameters than its method, and
//! `json::decode` without its type. Each is checked now, and each error is
//! one message whose help shows what to write.

use rsc_conformance::{check_source, run_source};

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

const POINT: &str = "struct Point {\n    x: Int,\n    y: Int,\n    label: String = \"p\",\n}\n\n";

fn with_point(body: &str) -> String {
    format!("{POINT}fn main() {{\n{body}\n}}\n")
}

#[test]
fn struct_built_by_a_call_with_every_required_field_is_fine() {
    let output = run_source(&format!(
        "{POINT}fn main() -> String {{\n    let a = Point(1, 2)\n    let b = Point(y: 2, x: 1)\n    let c = Point(1, 2, \"c\")\n    \"${{a.x}} ${{b.y}} ${{a.label}} ${{c.label}}\"\n}}\n"
    ));

    assert_eq!(output, Ok("1 2 p c".into()));
}

#[test]
fn struct_built_by_a_call_without_a_required_field_is_an_error() {
    assert_eq!(
        messages(&with_point("    let a = Point(1)\n    println(\"${a.x}\")")),
        vec!["missing required field(s) in `Point`: `y`".to_string()]
    );
}

#[test]
fn missing_field_of_a_struct_call_shows_the_call_to_write() {
    assert_eq!(
        only_help(&with_point("    let a = Point(1)\n    println(\"${a.x}\")")),
        "`Point` has the fields `x`, `y` and `label`: write `Point(1, y: ...)`, or `Point { x: ..., y: ... }`"
    );
}

#[test]
fn struct_built_by_a_call_with_too_many_arguments_is_an_error() {
    assert_eq!(
        messages(&with_point(
            "    let a = Point(1, 2, \"c\", 4)\n    println(\"${a.x}\")"
        )),
        vec!["`Point` has 3 fields, found 4 arguments".to_string()]
    );
}

#[test]
fn struct_built_by_a_call_with_an_unknown_name_is_an_error() {
    assert_eq!(
        messages(&with_point(
            "    let a = Point(q: 1, y: 2)\n    println(\"${a.y}\")"
        )),
        vec![
            "missing required field(s) in `Point`: `x`".to_string(),
            "struct `Point` has no field `q`".to_string()
        ]
    );
}

#[test]
fn struct_built_by_a_call_with_a_field_given_twice_is_an_error() {
    assert_eq!(
        messages(&with_point(
            "    let a = Point(1, 2, x: 3)\n    println(\"${a.y}\")"
        )),
        vec!["field `x` of `Point` is given twice".to_string()]
    );
}

#[test]
fn struct_built_by_a_call_with_a_value_of_the_wrong_type_is_an_error() {
    assert_eq!(
        messages(&with_point(
            "    let a = Point(1, \"two\")\n    println(\"${a.y}\")"
        ))
        .len(),
        1
    );
}

const SHAPE: &str = "enum Shape {\n    Dot,\n    Pair(Int, Int),\n    Three(Int, Int, Int),\n}\n\n";

fn matching(arm: &str) -> String {
    format!(
        "{SHAPE}fn first(shape: Shape) -> Int {{\n    match shape {{\n        {arm} => first,\n        _ => 0,\n    }}\n}}\n"
    )
}

#[test]
fn variant_pattern_with_every_part_is_fine() {
    assert_eq!(
        messages(&matching("Shape::Pair(first, _)")),
        Vec::<String>::new()
    );
}

#[test]
fn variant_pattern_with_too_few_parts_is_an_error() {
    assert_eq!(
        messages(&matching("Shape::Pair(first)")),
        vec!["`Shape::Pair` has 2 parts, the pattern names 1".to_string()]
    );
}

#[test]
fn variant_pattern_with_too_few_parts_shows_the_pattern_to_write() {
    assert_eq!(
        only_help(&matching("Shape::Pair(first)")),
        "name every part, with `_` for one that is not used: `Shape::Pair(first, _)`"
    );
}

#[test]
fn variant_pattern_with_too_many_parts_is_an_error() {
    assert_eq!(
        messages(&matching("Shape::Pair(first, _, _)")),
        vec!["`Shape::Pair` has 2 parts, the pattern names 3".to_string()]
    );
}

#[test]
fn two_dots_in_a_variant_pattern_are_an_error() {
    assert_eq!(
        messages(&matching("Shape::Three(first, ..)")),
        vec!["`..` cannot stand for the other parts of a variant".to_string()]
    );
}

#[test]
fn two_dots_in_a_variant_pattern_say_to_write_an_underscore_per_part() {
    assert_eq!(
        only_help(&matching("Shape::Three(first, ..)")),
        "write one `_` for every part that is not used, as in `Three(first, _, _)`"
    );
}

fn counting(statement: &str) -> String {
    format!(
        "fn main() {{\n    var totals: Map<String, Int> = {{}}\n    var prices = [1.5]\n    let name = \"a\"\n    {statement}\n    println(\"${{totals.len()}} ${{prices.len()}} ${{name}}\")\n}}\n"
    )
}

#[test]
fn compound_assignment_to_an_element_of_a_map_is_an_error() {
    assert_eq!(
        messages(&counting("totals[\"a\"] += 1")),
        vec!["`+=` cannot change an element: `totals[\"a\"]` is an `Int?`, `None` when the key is missing".to_string()]
    );
}

#[test]
fn compound_assignment_to_an_element_shows_the_assignment_to_write() {
    assert_eq!(
        only_help(&counting("totals[name] += 1")),
        "give the missing element a start value: `totals[name] = (totals[name] ?? 0) + 1`"
    );
}

#[test]
fn compound_assignment_to_an_element_of_a_list_shows_its_own_operator_and_start_value() {
    assert_eq!(
        only_help(&counting("prices[0] *= 2.0")),
        "give the missing element a start value: `prices[0] = (prices[0] ?? 0.0) * 2.0`"
    );
}

#[test]
fn plain_assignment_to_an_element_is_fine() {
    assert_eq!(
        messages(&counting("totals[name] = (totals[name] ?? 0) + 1")),
        Vec::<String>::new()
    );
}

fn mocking(arm: &str) -> String {
    format!(
        "use std/sql::{{Sql, Error}}\n\nfn count() -> Result<Int, Error> !Sql {{\n    let found = Sql.query_optional<Int>(\"SELECT 1\", [])?\n    Ok(found ?? 0)\n}}\n\ntest \"count\" {{\n    let counted = mock Sql {{\n        {arm} => Ok(Some(7))\n    }} in {{\n        count()\n    }}\n    assert_eq(counted, Ok(7))\n}}\n"
    )
}

#[test]
fn mock_arm_with_the_parameters_of_its_method_is_fine() {
    assert_eq!(
        messages(&mocking("query_optional(sql, _)")),
        Vec::<String>::new()
    );
}

#[test]
fn mock_arm_with_fewer_parameters_than_its_method_is_an_error() {
    assert_eq!(
        messages(&mocking("query_optional(sql)")),
        vec!["`Sql.query_optional` has 2 parameters, the arm names 1".to_string()]
    );
}

#[test]
fn mock_arm_with_other_parameters_shows_the_arm_to_write() {
    assert_eq!(
        only_help(&mocking("query_optional(sql)")),
        "name every parameter, with `_` for one that is not used: `query_optional(sql, _) => ...` (the method has `sql` and `params`)"
    );
}

#[test]
fn mock_arm_with_more_parameters_than_its_method_is_an_error() {
    assert_eq!(
        messages(&mocking("query_optional(sql, params, more)")),
        vec!["`Sql.query_optional` has 2 parameters, the arm names 3".to_string()]
    );
}

#[test]
fn mock_arm_with_a_type_parameter_is_an_error() {
    assert_eq!(
        messages(&mocking("query_optional<Int>(sql, params)")),
        vec!["an arm of `mock` has no type parameter".to_string()]
    );
}

#[test]
fn mock_arm_with_a_type_parameter_shows_the_arm_without_it() {
    assert_eq!(
        only_help(&mocking("query_optional<Int>(sql, params)")),
        "write `query_optional(sql, params) => ...`: the arm answers the call whatever type it asks for"
    );
}

fn decoding(statement: &str) -> String {
    format!(
        "use std/json\n\nstruct Degree {{\n    id: Int,\n}}\n\nfn read(raw: String) -> Int {{\n    {statement}\n    match found {{\n        Ok(_) => 1,\n        Err(_) => 0,\n    }}\n}}\n"
    )
}

#[test]
fn decode_with_its_type_is_fine() {
    assert_eq!(
        messages(&decoding("let found = json::decode<Degree>(raw)")),
        Vec::<String>::new()
    );
}

#[test]
fn decode_without_its_type_is_an_error() {
    assert_eq!(
        messages(&decoding("let found = json::decode(raw)")),
        vec!["`json::decode` needs the type it reads the text into".to_string()]
    );
}

#[test]
fn decode_without_its_type_shows_where_the_type_goes() {
    assert_eq!(
        only_help(&decoding("let found = json::decode(raw)")),
        "name the type in the call, as in `json::decode<Degree>(raw)` for a struct `Degree`; for a value of unknown shape use `json::parse(raw)`, which returns a `Json`"
    );
}

#[test]
fn decode_without_its_type_takes_the_type_from_the_binding() {
    assert_eq!(
        only_help(&decoding(
            "let found: Result<Degree, String> = json::decode(raw)"
        )),
        "name the type in the call: `json::decode<Degree>(raw)`; for a value of unknown shape use `json::parse(raw)`, which returns a `Json`"
    );
}

#[test]
fn struct_variant_built_by_a_call_shows_the_braces() {
    let source = "enum Shape {\n    Circle { r: Int },\n}\n\nfn main() {\n    let shape = Shape::Circle(r: 3)\n    println(\"${shape == shape}\")\n}\n";

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["`Shape::Circle` has named fields and is built with braces".to_string()],
            "write `Shape::Circle { r: 3 }`".to_string()
        )
    );
}

#[test]
fn one_element_tuple_type_is_one_error_with_the_plain_type() {
    let source =
        "fn first(pair: (Int,)) -> Int {\n    1\n}\n\nfn main() {\n    println(\"x\")\n}\n";

    assert_eq!(only_help(source), "write `Int`");
}

#[test]
fn one_element_tuple_value_is_one_error_with_the_plain_value() {
    let source = "fn main() {\n    let single = (1,)\n    println(\"${single}\")\n}\n";

    assert_eq!(
        (messages(source), only_help(source)),
        (
            vec!["a tuple has two or more elements".to_string()],
            "write the value without the parentheses and the comma".to_string()
        )
    );
}

#[test]
fn one_element_tuple_pattern_is_one_error_with_the_plain_pattern() {
    let source = "fn main() {\n    let (single,) = (1, 2)\n    println(\"${single}\")\n}\n";

    assert_eq!(
        only_help(source),
        "write the pattern without the parentheses and the comma"
    );
}

#[test]
fn built_in_constructor_with_the_wrong_number_of_arguments_names_the_expected_count() {
    let source = "fn main() {\n    let a = Some(1, 2)\n    let b: Result<Int, String> = Ok()\n    let c: Result<Int, String> = Err(1, 2)\n    println(\"${a} ${b} ${c}\")\n}\n";

    assert_eq!(
        messages(source),
        vec![
            "`Some(v)` expects 1 argument".to_string(),
            "`Ok(v)` expects 1 argument".to_string(),
            "`Err(e)` expects 1 argument".to_string()
        ]
    );
}
