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
