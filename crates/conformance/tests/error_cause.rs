//! The standard `Error` has a `cause`: an error wraps the one it was caused
//! by with `cause: Some(error)`, which is `None` when a literal leaves it
//! out. `errors::has_kind` and `errors::root` walk the chain, and
//! interpolating an error writes its messages from the outside in.

use rsc_conformance::{ProjectFixture, check_source, run_source};

const DECODED: &str = r#"use std/json::{Error, ErrorKind}
use std/errors

pub struct Config { pub port: Int }

fn load(raw: String) -> Result<Config, Error> {
    match json::decode<Config>(raw) {
        Ok(config) => Ok(config),
        Err(error) => Err(Error { message: "load config", kind: ErrorKind::Internal, cause: Some(error) }),
    }
}

fn start(raw: String) -> Result<Config, Error> {
    match load(raw) {
        Ok(config) => Ok(config),
        Err(error) => Err(Error { message: "start", kind: error.kind, cause: Some(error) }),
    }
}
"#;

fn with_main(body: &str) -> String {
    format!("{DECODED}\npub fn main() {{\n{body}\n}}\n")
}

#[test]
fn literal_without_a_cause_has_none() {
    let source = r#"use std/json::{Error}

pub fn main() {
    let error = Error { message: "boom" }
    match error.cause {
        Some(_) => println("some"),
        None => println("none"),
    }
}
"#;

    assert_eq!(run_source(source), Ok("none".into()));
}

#[test]
fn wrapped_error_keeps_its_cause_as_a_field() {
    let source = with_main(
        r#"    match start("{") {
        Ok(_) => println("ok"),
        Err(error) => println(error.cause?.message ?? "-"),
    }"#,
    );

    assert_eq!(run_source(&source), Ok("load config".into()));
}

#[test]
fn interpolated_error_writes_every_message_of_its_chain() {
    let source = with_main(
        r#"    match start("{\"port\":\"x\"}") {
        Ok(_) => println("ok"),
        Err(error) => println("${error}"),
    }"#,
    );

    assert_eq!(
        run_source(&source),
        Ok("start: load config: field `port`: expected Int, got \"x\"".into())
    );
}

#[test]
fn error_in_a_list_is_shown_with_its_fields() {
    let source = r#"use std/json::{Error, ErrorKind}

pub fn main() {
    let inner = Error { message: "inner", kind: ErrorKind::NotFound }
    println("${[Error { message: "outer", cause: Some(inner) }]}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("[Error { message: \"outer\", kind: ErrorKind::Internal, cause: Some(Error { message: \"inner\", kind: ErrorKind::NotFound, cause: None }) }]".into())
    );
}

#[test]
fn has_kind_finds_a_kind_anywhere_in_the_chain() {
    let source = with_main(
        r#"    match start("{") {
        Ok(_) => println("ok"),
        Err(error) => println("${errors::has_kind(error, ErrorKind::Invalid)} ${errors::has_kind(error, ErrorKind::NotFound)}"),
    }"#,
    );

    assert_eq!(run_source(&source), Ok("true false".into()));
}

#[test]
fn has_kind_of_an_error_without_a_cause_is_its_own_kind() {
    let source = r#"use std/json::{Error, ErrorKind}
use std/errors

pub fn main() {
    let error = Error { message: "gone", kind: ErrorKind::NotFound }
    println("${errors::has_kind(error, ErrorKind::NotFound)} ${errors::has_kind(error, ErrorKind::Internal)}")
}
"#;

    assert_eq!(run_source(source), Ok("true false".into()));
}

#[test]
fn root_is_the_error_without_a_cause() {
    let source = with_main(
        r#"    match start("{\"port\":\"x\"}") {
        Ok(_) => println("ok"),
        Err(error) => {
            let root = errors::root(error)
            println("${root.message} ${root.kind}")
        }
    }"#,
    );

    assert_eq!(
        run_source(&source),
        Ok("field `port`: expected Int, got \"x\" ErrorKind::Invalid".into())
    );
}

#[test]
fn root_of_an_error_without_a_cause_is_the_error() {
    let source = r#"use std/json::{Error}
use std/errors

pub fn main() {
    let error = Error { message: "alone" }
    println("${errors::root(error) == error}")
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn error_a_standard_module_made_equals_the_same_literal() {
    let source = r#"use std/json::{Error, ErrorKind}

pub struct In { pub a: Int }

pub fn main() {
    match json::decode<In>("{") {
        Ok(_) => println("ok"),
        Err(error) => println("${error == Error { message: error.message, kind: ErrorKind::Invalid }}"),
    }
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn encoded_error_holds_its_cause() {
    let source = r#"use std/json::{Error, ErrorKind}

pub fn main() {
    let inner = Error { message: "gone", kind: ErrorKind::NotFound }
    println(json::encode(Error { message: "load", kind: inner.kind, cause: Some(inner) }))
}
"#;

    assert_eq!(
        run_source(source),
        Ok(r#"{"message":"load","kind":"NotFound","cause":{"message":"gone","kind":"NotFound","cause":null}}"#.into())
    );
}

#[test]
fn decoded_error_without_a_cause_field_has_none() {
    let source = r#"use std/json::{Error}

pub fn main() {
    match json::decode<Error>("{\"message\":\"m\",\"kind\":\"Conflict\"}") {
        Ok(error) => println("${error.kind} ${error.cause == None}"),
        Err(error) => println("${error}"),
    }
}
"#;

    assert_eq!(run_source(source), Ok("ErrorKind::Conflict true".into()));
}

#[test]
fn root_of_a_text_is_a_type_error() {
    let source = r#"use std/json::{Error}
use std/errors

pub fn main() {
    println(errors::root("boom").message)
}
"#;

    let errors = check_source(source);

    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("expected `Error`")),
        "{errors:#?}"
    );
}

const HANDLER: &str = r#"use std/http::{Response, Error, ErrorKind}

pub fn find(id: String) -> Result<Response, Error> {
    let missing = Error { message: "row ${id}", kind: ErrorKind::NotFound }
    Err(Error { message: "degree ${id}", kind: ErrorKind::Internal, cause: Some(missing) })
}
"#;

const PROJECT_MAIN: &str = r#"use degrees
use std/json::{Error, ErrorKind}
use std/errors

pub fn main() {
    match degrees::find("7") {
        Ok(_) => println("ok"),
        Err(error) => println("${errors::has_kind(error, ErrorKind::NotFound)} ${error}"),
    }
}
"#;

#[test]
fn chain_is_walked_across_the_modules_of_a_project() {
    let project = ProjectFixture::new(&[
        ("app/src/main.rsx", PROJECT_MAIN),
        ("app/src/degrees/handler.rsx", HANDLER),
    ]);

    assert_eq!(project.run(), Ok("true degree 7: row 7".into()));
}
