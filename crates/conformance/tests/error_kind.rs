//! The standard `Error` has a kind: `Invalid`, `NotFound`, `Conflict` or
//! `Internal`. A literal without one is `Internal`; `json::decode` gives
//! `Invalid` and a unique violation of `Sql` gives `Conflict`.

use rsc_conformance::{ProjectFixture, check_source, run_source};

fn errors_of(source: &str) -> Vec<String> {
    check_source(source)
        .iter()
        .map(|error| {
            format!(
                "{} | {}",
                error.message,
                error.help.clone().unwrap_or_default()
            )
        })
        .collect()
}

#[test]
fn error_literal_without_a_kind_is_internal() {
    let source = r#"use std/json::{Error, ErrorKind}

pub fn main() {
    let error = Error { message: "boom" }
    println("${error.kind == ErrorKind::Internal}")
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn decode_error_is_invalid() {
    let source = r#"use std/json::{Error, ErrorKind}

pub struct In { pub a: Int }

fn kind_of(raw: String) -> String {
    match json::decode<In>(raw) {
        Ok(_) => "ok",
        Err(error) => match error.kind {
            ErrorKind::Invalid => "Invalid",
            ErrorKind::NotFound => "NotFound",
            ErrorKind::Conflict => "Conflict",
            ErrorKind::Internal => "Internal",
        },
    }
}

pub fn main() {
    println("${kind_of("{")} ${kind_of("{\"a\":\"x\"}")} ${kind_of("{}")}")
}
"#;

    assert_eq!(run_source(source), Ok("Invalid Invalid Invalid".into()));
}

#[test]
fn kind_set_in_a_literal_is_matched() {
    let source = r#"use std/http::{Error, ErrorKind}

fn find(id: String) -> Result<String, Error> {
    Err(Error { message: "degree ${id} not found", kind: ErrorKind::NotFound })
}

pub fn main() {
    let shown = match find("7") {
        Ok(name) => name,
        Err(error) => match error.kind {
            ErrorKind::NotFound => "404 ${error.message}",
            _ => error.message,
        },
    }
    println(shown)
}
"#;

    assert_eq!(run_source(source), Ok("404 degree 7 not found".into()));
}

#[test]
fn error_kind_without_its_import_is_an_error() {
    let source = r#"use std/json::{Error}

pub fn main() {
    let error = Error { message: "x", kind: ErrorKind::Invalid }
    println(error.message)
}
"#;

    assert_eq!(
        errors_of(source),
        vec![
            "`ErrorKind` is not imported in this file | a type of a standard module is imported by name: `use std/json::{Error, ErrorKind}`"
                .to_string()
        ]
    );
}

#[test]
fn error_kind_is_one_type_across_standard_modules() {
    let source = r#"use std/sql::{Sql, Error, ErrorKind}
use std/json

pub struct In { pub a: Int }

fn decoded() -> Result<In, Error> {
    json::decode<In>("[]")
}

pub fn main() {
    let invalid = match decoded() {
        Ok(_) => false,
        Err(error) => error.kind == ErrorKind::Invalid,
    }
    println("${invalid}")
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn encoded_error_has_its_kind_by_name() {
    let source = r#"use std/json::{Error, ErrorKind}

pub fn main() {
    println(json::encode(Error { message: "no", kind: ErrorKind::Conflict }))
    println(json::encode(Error { message: "x" }))
}
"#;

    assert_eq!(
        run_source(source),
        Ok(
            "{\"message\":\"no\",\"kind\":\"Conflict\",\"cause\":null}\n{\"message\":\"x\",\"kind\":\"Internal\",\"cause\":null}"
                .into()
        )
    );
}

#[test]
fn duplicate_unique_key_is_a_conflict() {
    let source = r#"use std/sql::{Sql, Error, ErrorKind}

fn insert(code: String) -> Result<Int, Error> !Sql {
    Sql.execute("INSERT INTO degree (code) VALUES (?)", [code])
}

pub fn main() -> Result<(), Error> !Sql {
    let _ = Sql.execute("CREATE TABLE degree (id INTEGER PRIMARY KEY, code TEXT UNIQUE)")?
    let _ = insert("BA")?
    let kind = match insert("BA") {
        Ok(_) => "inserted",
        Err(error) => "${error.kind == ErrorKind::Conflict}",
    }
    println(kind)
    Ok(())
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn unique_conflict_message_names_no_table_or_column() {
    let source = r#"use std/sql::{Sql, Error}

pub fn main() -> Result<(), Error> !Sql {
    let _ = Sql.execute("CREATE TABLE degree (code TEXT UNIQUE)")?
    let _ = Sql.execute("INSERT INTO degree (code) VALUES ('BA')")?
    let message = match Sql.execute("INSERT INTO degree (code) VALUES ('BA')") {
        Ok(_) => "inserted",
        Err(error) => error.message,
    }
    println(message)
    Ok(())
}
"#;

    assert_eq!(
        run_source(source),
        Ok("a row with the same unique key already exists".into())
    );
}

#[test]
fn duplicate_primary_key_is_a_conflict() {
    let source = r#"use std/sql::{Sql, Error, ErrorKind}

pub fn main() -> Result<(), Error> !Sql {
    let _ = Sql.execute("CREATE TABLE degree (id INTEGER PRIMARY KEY)")?
    let _ = Sql.execute("INSERT INTO degree (id) VALUES (1)")?
    let kind = match Sql.execute("INSERT INTO degree (id) VALUES (1)") {
        Ok(_) => "inserted",
        Err(error) => "${error.kind == ErrorKind::Conflict}",
    }
    println(kind)
    Ok(())
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn other_sql_error_stays_internal() {
    let source = r#"use std/sql::{Sql, Error, ErrorKind}

pub fn main() !Sql {
    let kind = match Sql.execute("INSERT INTO missing (id) VALUES (1)") {
        Ok(_) => "inserted",
        Err(error) => "${error.kind == ErrorKind::Internal}",
    }
    println(kind)
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn conflict_inside_a_transaction_keeps_its_kind() {
    let source = r#"use std/sql::{Sql, Error, ErrorKind}

fn insert_twice() -> Result<(), Error> !Sql {
    Sql.transaction(fn() {
        let _ = Sql.execute("INSERT INTO degree (code) VALUES ('BA')")?
        let _ = Sql.execute("INSERT INTO degree (code) VALUES ('BA')")?
        Ok(())
    })
}

pub fn main() -> Result<(), Error> !Sql {
    let _ = Sql.execute("CREATE TABLE degree (code TEXT UNIQUE)")?
    let kind = match insert_twice() {
        Ok(_) => "inserted",
        Err(error) => "${error.kind == ErrorKind::Conflict}",
    }
    println(kind)
    Ok(())
}
"#;

    assert_eq!(run_source(source), Ok("true".into()));
}

const HANDLER: &str = r#"use std/sql::{Error, ErrorKind}
use std/http::{Response, Error, ErrorKind}
use std/json

pub struct In { pub a: Int }

pub fn find(id: String) -> Result<Response, Error> {
    Err(Error { message: "degree ${id} not found", kind: ErrorKind::NotFound })
}

pub fn decoded(raw: String) -> Result<In, Error> {
    json::decode<In>(raw)
}
"#;

const PROJECT_MAIN: &str = r#"use degrees
use std/json::{Error, ErrorKind}

pub fn main() {
    let not_found = match degrees::find("7") {
        Ok(_) => false,
        Err(error) => error.kind == ErrorKind::NotFound,
    }
    let invalid = match degrees::decoded("{") {
        Ok(_) => false,
        Err(error) => error.kind == ErrorKind::Invalid,
    }
    println("${not_found} ${invalid}")
}
"#;

#[test]
fn kind_is_one_type_across_the_modules_of_a_project() {
    let project = ProjectFixture::new(&[
        ("app/src/main.rsx", PROJECT_MAIN),
        ("app/src/degrees/handler.rsx", HANDLER),
    ]);

    assert_eq!(project.run(), Ok("true true".into()));
}
