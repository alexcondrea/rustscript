//! JSON keys are the field names as written, so a camelCase API needs no
//! renaming feature: name the field `isActive`.

use rsc_conformance::run_source;

const CAMEL_CASE: &str = r#"
use std/json::{Json}
use std/sql::{Sql, Error}
use std/list

pub struct Degree {
    pub id: Int,
    pub isActive: Bool,
}

fn load() -> Result<List<Degree>, Error> !Sql {
    let _ = Sql.execute("CREATE TABLE degree (id INTEGER, is_active INTEGER)")?
    let _ = Sql.execute("INSERT INTO degree VALUES (1, 1)")?
    Sql.query<Degree>("SELECT id, is_active AS isActive FROM degree")
}

pub fn main() -> Result<(), Error> !Sql {
    let encoded = json::encode(load()?)
    let decoded = match json::decode<List<Degree>>(encoded) {
        Ok(rows) => {
            let flags = for row in rows {
                "${row.isActive}"
            }
            flags.join(",")
        }
        Err(error) => error.message,
    }
    println("${encoded} ${decoded}")
    Ok(())
}
"#;

#[test]
fn camel_case_field_survives_sql_json_encode_and_decode() {
    assert_eq!(
        run_source(CAMEL_CASE),
        Ok(r#"[{"id":1,"isActive":true}] true"#.into())
    );
}

#[test]
fn control_characters_are_escaped_as_unicode() {
    let source = r#"
use std/json

pub fn main() {
    println(json::encode("a\u{0}b\u{1F}c\n"))
}
"#;

    assert_eq!(run_source(source), Ok(r#""a\u0000b\u001fc\n""#.into()));
}

#[test]
fn control_characters_in_an_http_json_body_are_escaped() {
    let source = r#"
use std/http

pub fn main() {
    println(http::json({ "k": "\u{7}" }).body)
}
"#;

    assert_eq!(run_source(source), Ok(r#"{"k":"\u0007"}"#.into()));
}

#[test]
fn encoding_nan_is_a_runtime_error() {
    let source = r#"
use std/json

pub struct Reading { pub x: Float }

pub fn main() {
    let zero = 0.0
    println(json::encode(Reading { x: zero / zero }))
}
"#;

    assert_eq!(run_source(source), Err("cannot encode NaN as JSON".into()));
}

#[test]
fn encoding_infinity_in_an_http_json_body_is_a_runtime_error() {
    let source = r#"
use std/http

pub fn main() {
    let zero = 0.0
    println(http::json([1.0 / zero]).body)
}
"#;

    assert_eq!(run_source(source), Err("cannot encode inf as JSON".into()));
}

#[test]
fn missing_field_takes_an_enum_default() {
    let source = r#"
use std/json

pub enum Status { Active, Archived }
pub struct Account { pub id: Int, pub status: Status = Status::Active }

pub fn main() {
    println("${json::decode<Account>("{\"id\":1}")}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("Ok(Account { id: 1, status: Status::Active })".into())
    );
}

#[test]
fn missing_field_takes_a_default_built_by_a_call() {
    let source = r#"
use std/json

pub struct Upload { pub name: String, pub raw: Bytes = Bytes.from_utf8("x") }

pub fn main() {
    match json::decode<Upload>("{\"name\":\"a\"}") {
        Ok(upload) => println(upload.raw.to_utf8()),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(run_source(source), Ok("x".into()));
}

#[test]
fn missing_field_of_a_struct_variant_takes_its_default() {
    let source = r#"
use std/json

pub enum Status { Active, Archived }
pub enum Event { Moved { to: String, status: Status = Status::Archived } }

pub fn main() {
    println("${json::decode<Event>("{\"type\":\"Moved\",\"to\":\"b\"}")}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("Ok(Event::Moved { to: \"b\", status: Status::Archived })".into())
    );
}

#[test]
fn parse_keeps_a_large_whole_number_exact() {
    let source = r#"
use std/json::{Json}

pub fn main() {
    println("${json::parse("[9007199254740993, 1.5]")}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("Ok(Json::Arr([Json::Number(9007199254740993), Json::Number(1.5)]))".into())
    );
}

#[test]
fn decode_error_passes_on_with_the_question_mark() {
    let source = r#"
use std/json::{Error}

pub fn load(raw: String) -> Result<Int, Error> {
    let n = json::decode<Int>(raw)?
    Ok(n + 1)
}

pub fn main() {
    let failed = match load("x") {
        Ok(_) => "no",
        Err(error) => error.message,
    }
    println("${load("41")} ${failed}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("Ok(42) invalid JSON: expected value at line 1 column 1".into())
    );
}

/// What `main()` prints, with `Status` (unit variants only) and `Shape`
/// (a variant with data) declared.
fn run_with_enums(body: &str) -> Result<String, String> {
    run_source(&format!(
        r#"use std/json
use std/list

pub enum Status {{ Draft, Active }}
pub enum Shape {{ Dot, Circle(Float) }}
pub struct Item {{ pub id: Int, pub status: Status }}
pub struct Tagged {{ pub status: Status? }}
pub struct Board {{ pub statuses: List<Status> }}
pub struct Drawing {{ pub shape: Shape }}

pub fn main() {{
{body}
}}
"#
    ))
}

#[test]
fn unit_enum_field_is_encoded_as_its_variant_name() {
    let printed =
        run_with_enums(r#"    println(json::encode(Item { id: 1, status: Status::Active }))"#);

    assert_eq!(printed, Ok(r#"{"id":1,"status":"Active"}"#.into()));
}

#[test]
fn unit_enum_is_decoded_from_its_variant_name() {
    let printed = run_with_enums(
        r#"    println("${json::decode<Item>("{\"id\":1,\"status\":\"Active\"}")}")"#,
    );

    assert_eq!(
        printed,
        Ok("Ok(Item { id: 1, status: Status::Active })".into())
    );
}

#[test]
fn unit_enum_from_an_unknown_string_is_an_err() {
    let printed =
        run_with_enums(r#"    println("${json::decode<Item>("{\"id\":1,\"status\":\"actv\"}")}")"#);

    assert_eq!(
        printed,
        Ok(
            "Err(Error { message: \"field `status`: `actv` is not a `Status` (Draft, Active)\", kind: ErrorKind::Invalid, cause: None })"
                .into()
        )
    );
}

#[test]
fn unit_enum_from_a_string_in_another_case_is_an_err() {
    let printed = run_with_enums(r#"    println("${json::decode<Status>("\"active\"")}")"#);

    assert_eq!(
        printed,
        Ok("Err(Error { message: \"`active` is not a `Status` (Draft, Active)\", kind: ErrorKind::Invalid, cause: None })".into())
    );
}

#[test]
fn unit_enum_from_a_number_is_an_err() {
    let printed =
        run_with_enums(r#"    println("${json::decode<Item>("{\"id\":1,\"status\":2}")}")"#);

    assert_eq!(
        printed,
        Ok(
            "Err(Error { message: \"field `status`: `2` is not a `Status` (Draft, Active)\", kind: ErrorKind::Invalid, cause: None })"
                .into()
        )
    );
}

#[test]
fn unit_enum_from_the_object_form_is_an_err() {
    let printed = run_with_enums(
        r#"    println("${json::decode<Item>("{\"id\":1,\"status\":{\"type\":\"Active\"}}")}")"#,
    );

    assert_eq!(
        printed,
        Ok("Err(Error { message: \"field `status`: `{\\\"type\\\":\\\"Active\\\"}` is not a `Status` (Draft, Active)\", kind: ErrorKind::Invalid, cause: None })".into())
    );
}

#[test]
fn null_into_an_optional_unit_enum_is_none() {
    let printed = run_with_enums(r#"    println("${json::decode<Tagged>("{\"status\":null}")}")"#);

    assert_eq!(printed, Ok("Ok(Tagged { status: None })".into()));
}

#[test]
fn list_of_unit_enums_is_encoded_and_decoded_as_names() {
    let printed = run_with_enums(
        r#"    let encoded = json::encode(Board { statuses: [Status::Draft, Status::Active] })
    println(encoded)
    println("${json::decode<Board>(encoded)}")"#,
    );

    assert_eq!(
        printed,
        Ok("{\"statuses\":[\"Draft\",\"Active\"]}\nOk(Board { statuses: [Status::Draft, Status::Active] })".into())
    );
}

#[test]
fn enum_with_a_data_variant_keeps_the_object_form() {
    let printed = run_with_enums(
        r#"    let encoded = json::encode([Drawing { shape: Shape::Dot }, Drawing { shape: Shape::Circle(1.5) }])
    println(encoded)
    println("${json::decode<List<Drawing>>(encoded)}")"#,
    );

    assert_eq!(
        printed,
        Ok("[{\"shape\":{\"type\":\"Dot\"}},{\"shape\":{\"type\":\"Circle\",\"value\":[1.5]}}]\nOk([Drawing { shape: Shape::Dot }, Drawing { shape: Shape::Circle(1.5) }])".into())
    );
}

#[test]
fn unit_enum_round_trips_through_encode_and_decode() {
    let printed = run_with_enums(
        r#"    let item = Item { id: 3, status: Status::Draft }
    match json::decode<Item>(json::encode(item)) {
        Ok(back) => println("${back == item}"),
        Err(error) => println(error.message),
    }"#,
    );

    assert_eq!(printed, Ok("true".into()));
}

#[test]
fn parse_keeps_a_variant_name_a_string() {
    let printed = run_with_enums(r#"    println("${json::parse("\"Active\"")}")"#);

    assert_eq!(printed, Ok("Ok(Json::Str(\"Active\"))".into()));
}

#[test]
fn unit_enum_in_an_http_json_body_is_its_variant_name() {
    let source = r#"
use std/http

pub enum Status { Draft, Active }

pub fn main() {
    println(http::json({ "status": Status::Draft }).body)
}
"#;

    assert_eq!(run_source(source), Ok(r#"{"status":"Draft"}"#.into()));
}

/// The message of the error `json::decode<T>(raw)` gives, for the types below.
fn decode_error(target: &str, raw: &str) -> Result<String, String> {
    run_source(&format!(
        r#"use std/json

pub enum Status {{ Draft, Active }}
pub struct Owner {{ pub name: String, pub status: Status? }}
pub struct Item {{ pub title: String, pub owner: Owner, pub tags: List<Int> }}
pub struct Order {{ pub items: List<Item>, pub prices: Map<String, Int>, pub note: Owner? }}

pub fn main() {{
    match json::decode<{target}>("{raw}") {{
        Ok(value) => println("Ok: ${{value}}"),
        Err(error) => println(error.message),
    }}
}}
"#
    ))
}

#[test]
fn wrong_type_in_a_nested_struct_names_the_field_path() {
    let message = decode_error(
        "Item",
        r#"{\"title\":\"a\",\"owner\":{\"name\":5},\"tags\":[]}"#,
    );

    assert_eq!(
        message,
        Ok("field `owner.name`: expected String, got 5".into())
    );
}

#[test]
fn wrong_type_in_a_list_names_the_index() {
    let message = decode_error(
        "Item",
        r#"{\"title\":\"a\",\"owner\":{\"name\":\"x\"},\"tags\":[1,\"b\"]}"#,
    );

    assert_eq!(
        message,
        Ok("field `tags[1]`: expected Int, got \"b\"".into())
    );
}

#[test]
fn wrong_type_in_a_list_inside_a_struct_inside_a_list_names_every_step() {
    let message = decode_error(
        "Order",
        r#"{\"items\":[{\"title\":\"a\",\"owner\":{\"name\":\"x\"},\"tags\":[1,2,\"c\"]}],\"prices\":{}}"#,
    );

    assert_eq!(
        message,
        Ok("field `items[0].tags[2]`: expected Int, got \"c\"".into())
    );
}

#[test]
fn wrong_type_in_a_map_value_names_the_key() {
    let message = decode_error("Order", r#"{\"items\":[],\"prices\":{\"eur\":\"x\"}}"#);

    assert_eq!(
        message,
        Ok("field `prices[\"eur\"]`: expected Int, got \"x\"".into())
    );
}

#[test]
fn wrong_type_in_an_optional_struct_names_the_field_path() {
    let message = decode_error(
        "Order",
        r#"{\"items\":[],\"prices\":{},\"note\":{\"name\":5}}"#,
    );

    assert_eq!(
        message,
        Ok("field `note.name`: expected String, got 5".into())
    );
}

#[test]
fn missing_nested_field_names_the_field_path() {
    let message = decode_error("Item", r#"{\"title\":\"a\",\"owner\":{},\"tags\":[]}"#);

    assert_eq!(message, Ok("field `owner.name` is missing".into()));
}

#[test]
fn unknown_unit_enum_variant_in_a_nested_struct_names_the_field_path() {
    let message = decode_error(
        "Item",
        r#"{\"title\":\"a\",\"owner\":{\"name\":\"x\",\"status\":\"actv\"},\"tags\":[]}"#,
    );

    assert_eq!(
        message,
        Ok("field `owner.status`: `actv` is not a `Status` (Draft, Active)".into())
    );
}

#[test]
fn wrong_type_in_a_top_level_list_starts_the_path_with_the_index() {
    let message = decode_error("List<Owner>", r#"[{\"name\":\"x\"},{\"name\":5}]"#);

    assert_eq!(
        message,
        Ok("field `[1].name`: expected String, got 5".into())
    );
}

#[test]
fn wrong_type_at_the_top_level_names_no_field() {
    let message = decode_error("Int", r#"\"b\""#);

    assert_eq!(message, Ok("expected Int, got \"b\"".into()));
}

#[test]
fn json_decode_converts_an_offset_to_utc() {
    let source = r#"use std/json::{Error}

pub struct Booking { pub at: DateTime }

pub fn main() -> Result<(), Error> {
    let booking: Booking = json::decode("{\"at\": \"2026-11-28T14:00:00+02:00\"}")?
    println("${booking.at}")
    Ok(())
}
"#;

    assert_eq!(run_source(source), Ok("2026-11-28T12:00:00Z".into()));
}

#[test]
fn key_that_comes_twice_in_a_json_object_keeps_its_last_value() {
    let source = r#"
use std/json::{Json}

pub struct Item { pub a: Int }

pub fn main() {
    let raw = "{\"a\":1,\"a\":2}"
    let map = match json::decode<Map<String, Int>>(raw) { Ok(m) => "${m}", Err(e) => e.message }
    let item = match json::decode<Item>(raw) { Ok(i) => "${i.a}", Err(e) => e.message }
    println("${map} ${item}")
}
"#;

    assert_eq!(run_source(source), Ok(r#"{"a": 2} 2"#.to_string()));
}

#[test]
fn encode_with_an_indent_puts_every_element_on_a_line_of_its_own() {
    let source = r#"
use std/json

pub struct Order { pub id: Int, pub note: String, pub lines: List<Int>, pub tags: List<String> }

pub fn main() {
    println(json::encode(Order { id: 7, note: "a,{b}:\"c\"", lines: [1, 2], tags: [] }, "  "))
}
"#;

    assert_eq!(
        run_source(source),
        Ok("{\n  \"id\": 7,\n  \"note\": \"a,{b}:\\\"c\\\"\",\n  \"lines\": [\n    1,\n    2\n  ],\n  \"tags\": []\n}".into())
    );
}

#[test]
fn encode_with_an_empty_indent_is_the_compact_form() {
    let source = r#"
use std/json

pub fn main() {
    println(json::encode({ "a": [1] }, ""))
}
"#;

    assert_eq!(run_source(source), Ok(r#"{"a":[1]}"#.into()));
}

#[test]
fn a_parsed_json_value_is_encoded_as_the_json_it_holds() {
    let source = r#"
use std/json::{Json, Error}

pub fn main() -> Result<(), Error> {
    let value = json::parse("{ \"z\": 0, \"a\" : [1, 2.5, \"x\", true, {\"b\": null}] }")?
    println(json::encode(value))
    Ok(())
}
"#;

    assert_eq!(
        run_source(source),
        Ok(r#"{"a":[1,2.5,"x",true,{"b":null}],"z":0}"#.into())
    );
}

#[test]
fn encode_with_a_third_argument_is_an_error() {
    let source = r#"
use std/json

pub fn main() {
    println(json::encode(1, "  ", 2))
}
"#;

    let error = run_source(source).unwrap_err();

    assert!(error.contains("expects 1 or 2 arguments"), "{error}");
}

#[test]
fn an_own_enum_named_json_is_encoded_as_an_enum() {
    let source = r#"
use std/json

enum Json { A(Int), B }

pub fn main() {
    println(json::encode([Json::A(1), Json::B]))
}
"#;

    assert_eq!(
        run_source(source),
        Ok(r#"[{"type":"A","value":[1]},{"type":"B"}]"#.into())
    );
}

#[test]
fn encode_with_an_indent_keeps_bytes_on_lines_without_extra_spaces() {
    let source = r#"
use std/json

pub fn main() {
    println(json::encode(Bytes.from_utf8("ab"), "  "))
}
"#;

    assert_eq!(run_source(source), Ok("[\n  97,\n  98\n]".into()));
}

#[test]
fn missing_optional_field_with_a_default_gets_the_default() {
    let source = r#"
use std/json

pub struct Person { pub name: String, pub age: Int? = Some(3) }

fn shown(raw: String) -> String {
    match json::decode<Person>(raw) {
        Ok(person) => match person.age {
            Some(age) => "Some(${age})",
            None => "None",
        },
        Err(error) => "error: ${error.message}",
    }
}

pub fn main() {
    let missing = shown("{\"name\": \"a\"}")
    let null = shown("{\"name\": \"a\", \"age\": null}")
    let set = shown("{\"name\": \"a\", \"age\": 7}")
    println("${missing} ${null} ${set}")
}
"#;

    assert_eq!(run_source(source), Ok("Some(3) None Some(7)".into()));
}
