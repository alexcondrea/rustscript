//! A generic std call learns its type arguments from where its result goes
//! as well as from the call: `let d: Degree = json::decode(raw)?` decodes
//! into `Degree` like `json::decode<Degree>(raw)?` does. A type the call
//! decodes into that nothing fixes is an error.

use rsc_conformance::{check_source, run_source, run_test_source};

/// What `main()` prints, with `Degree` (a unit enum field) declared.
fn run(body: &str) -> Result<String, String> {
    run_source(&format!(
        r#"use std/json::{{Error}}

pub enum Status {{ Draft, Active }}
pub struct Degree {{ pub id: Int, pub status: Status }}
pub struct Holder {{ pub degree: Degree }}

fn shown(degree: Degree) -> String {{
    "${{degree.id}} ${{degree.status}}"
}}

{body}

pub fn main() {{
    match read("{{\"id\":1,\"status\":\"Active\"}}") {{
        Ok(text) => println(text),
        Err(error) => println("Err: ${{error.message}}"),
    }}
    match read("{{\"id\":1,\"status\":\"actv\"}}") {{
        Ok(text) => println(text),
        Err(error) => println("Err: ${{error.message}}"),
    }}
}}
"#
    ))
}

const DECODED: &str =
    "1 Status::Active\nErr: field `status`: `actv` is not a `Status` (Draft, Active)";

#[test]
fn decode_takes_its_type_from_a_let_annotation() {
    let printed = run(r#"fn read(raw: String) -> Result<String, Error> {
    let degree: Degree = json::decode(raw)?
    Ok(shown(degree))
}"#);

    assert_eq!(printed, Ok(DECODED.into()));
}

#[test]
fn decode_takes_its_type_from_the_return_type_of_the_function() {
    let printed = run(r#"fn decoded(raw: String) -> Result<Degree, Error> {
    json::decode(raw)
}

fn read(raw: String) -> Result<String, Error> {
    Ok(shown(decoded(raw)?))
}"#);

    assert_eq!(printed, Ok(DECODED.into()));
}

#[test]
fn decode_takes_its_type_from_a_struct_field() {
    let printed = run(r#"fn read(raw: String) -> Result<String, Error> {
    let holder = Holder { degree: json::decode(raw)? }
    Ok(shown(holder.degree))
}"#);

    assert_eq!(printed, Ok(DECODED.into()));
}

#[test]
fn decode_takes_its_type_from_a_function_argument() {
    let printed = run(r#"fn read(raw: String) -> Result<String, Error> {
    Ok(shown(json::decode(raw)?))
}"#);

    assert_eq!(printed, Ok(DECODED.into()));
}

#[test]
fn decode_takes_its_type_from_a_later_use() {
    let printed = run(r#"fn read(raw: String) -> Result<String, Error> {
    let degree = json::decode(raw)?
    Ok(shown(degree))
}"#);

    assert_eq!(printed, Ok(DECODED.into()));
}

#[test]
fn decode_into_an_inferred_unit_enum_reads_its_variant_name() {
    let printed = run(r#"fn read(raw: String) -> Result<String, Error> {
    let status: Status = json::decode("\"Active\"")?
    Ok("${status}")
}"#);

    assert_eq!(printed, Ok("Status::Active\nStatus::Active".into()));
}

#[test]
fn decode_with_and_without_its_type_answer_alike() {
    let written = run(r#"fn read(raw: String) -> Result<String, Error> {
    Ok("${json::decode<List<Degree>>("[${raw}]")}")
}"#);
    let inferred = run(r#"fn read(raw: String) -> Result<String, Error> {
    let found: Result<List<Degree>, Error> = json::decode("[${raw}]")
    Ok("${found}")
}"#);

    assert_eq!(inferred, written);
}

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn helps(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.help.unwrap_or_default())
        .collect()
}

const UNFIXED_DECODE: &str = r#"use std/json::{Error}

fn read(raw: String) -> Result<Int, Error> {
    let _ = json::decode(raw)?
    Ok(1)
}
"#;

#[test]
fn decode_whose_type_nothing_fixes_is_an_error() {
    assert_eq!(
        messages(UNFIXED_DECODE),
        vec!["`json::decode` needs the type it reads the text into".to_string()]
    );
}

#[test]
fn decode_whose_type_nothing_fixes_shows_where_the_type_goes() {
    assert_eq!(
        helps(UNFIXED_DECODE),
        vec!["name the type in the call, as in `json::decode<Degree>(raw)` for a struct `Degree`; for a value of unknown shape use `json::parse(raw)`, which returns a `Json`".to_string()]
    );
}

#[test]
fn decode_into_a_type_parameter_of_the_function_is_an_error() {
    let source = r#"use std/json::{Error}

fn load<T>(raw: String) -> Result<T, Error> {
    json::decode(raw)
}
"#;

    assert_eq!(
        messages(source),
        vec!["`json::decode` needs the type it reads the text into".to_string()]
    );
}

const UNFIXED_POST: &str = r#"use std/http::{Http, Error}

pub struct NewDegree { pub title: String }

fn save(url: String, body: NewDegree) -> Result<Int, Error> !Http {
    let _ = Http.post_json(url, body)?
    Ok(1)
}
"#;

#[test]
fn post_json_whose_answer_type_nothing_fixes_is_an_error() {
    assert_eq!(
        messages(UNFIXED_POST),
        vec!["`Http.post_json` needs the type it decodes into".to_string()]
    );
}

#[test]
fn post_json_whose_answer_type_nothing_fixes_shows_where_the_type_goes() {
    assert_eq!(
        helps(UNFIXED_POST),
        vec!["name the type in the call, as in `Http.post_json<NewDegree, Degree>(url, body)` for a struct `Degree`".to_string()]
    );
}

/// What `main()` prints when its body runs inside a function with `!Sql`.
fn run_sql(body: &str) -> Result<String, String> {
    run_source(&format!(
        r#"use std/sql::{{Sql, Error}}
use std/list

pub enum Status {{ Draft, Active }}
pub struct Item {{ pub id: Int, pub status: Status }}

fn items() -> Result<List<Item>, Error> !Sql {{
    Sql.query("SELECT id, status FROM items ORDER BY id")
}}

fn body() -> Result<(), Error> !Sql {{
    Sql.execute_batch("CREATE TABLE items (id INTEGER, status TEXT); INSERT INTO items VALUES (1, 'Active'); INSERT INTO items VALUES (2, 'Draft');")?
{body}
    Ok(())
}}

pub fn main() !Sql {{
    match body() {{
        Ok(_) => {{}}
        Err(error) => println("Err: ${{error.message}}"),
    }}
}}
"#
    ))
}

#[test]
fn sql_query_takes_its_row_type_from_the_return_type_of_the_function() {
    let printed = run_sql(
        r#"    for item in items()? {
        println("${item.id} ${item.status}")
    }"#,
    );

    assert_eq!(printed, Ok("1 Status::Active\n2 Status::Draft".into()));
}

#[test]
fn sql_query_optional_takes_its_row_type_from_a_let_annotation() {
    let printed = run_sql(
        r#"    let found: Item? = Sql.query_optional("SELECT id, status FROM items WHERE id = 2")?
    println("${found}")"#,
    );

    assert_eq!(
        printed,
        Ok("Some(Item { id: 2, status: Status::Draft })".into())
    );
}

#[test]
fn sql_query_whose_row_type_nothing_fixes_is_an_error() {
    let source = r#"use std/sql::{Sql, Error}

fn count() -> Result<Int, Error> !Sql {
    let rows = Sql.query("SELECT 1")?
    Ok(rows.len())
}
"#;

    assert_eq!(
        messages(source),
        vec!["`Sql.query` needs the type it decodes into".to_string()]
    );
}

#[test]
fn sql_transaction_takes_its_type_from_its_closure_even_in_a_generic_function() {
    let source = r#"use std/sql::{Sql, Error}

fn atomically<T>(work: fn() -> Result<T, Error>) -> Result<T, Error> !Sql {
    Sql.transaction(work)
}

fn run() -> Result<Int, Error> !Sql {
    let _ = Sql.transaction(fn() {
        Sql.execute("CREATE TABLE t (id INTEGER)")?
        Ok(None)
    })?
    atomically(fn() { Ok(3) })
}

pub fn main() !Sql {
    println("${run()}")
}
"#;

    assert_eq!(run_source(source), Ok("Ok(3)".into()));
}

#[test]
fn mock_arm_answers_a_call_whose_type_is_inferred() {
    let source = r#"use std/http::{Http, Error}

pub struct NewDegree { pub title: String }
pub struct Degree { pub id: Int, pub title: String }

fn create(title: String) -> Result<Degree, Error> !Http {
    Http.post_json("http://example.invalid/degrees", NewDegree { title: title })
}

test "created" {
    let made = mock Http {
        post_json(_u, _b, _h, _t) => Ok(Degree { id: 7, title: "Law" }),
    } in { create("Law") }
    println("${made}")
}
"#;

    assert_eq!(
        run_test_source(source),
        Ok("Ok(Degree { id: 7, title: \"Law\" })".into())
    );
}

#[test]
fn mock_arm_answer_of_the_wrong_type_for_an_inferred_call_fails_at_the_call() {
    let source = r#"use std/http::{Http, Error}

pub struct NewDegree { pub title: String }
pub struct Degree { pub id: Int, pub title: String }

fn create(title: String) -> Result<Degree, Error> !Http {
    Http.post_json("http://example.invalid/degrees", NewDegree { title: title })
}

test "created" {
    let made = mock Http { post_json(_u, _b, _h, _t) => Ok(1) } in { create("Law") }
    println("${made}")
}
"#;

    assert_eq!(
        run_test_source(source),
        Err("the `mock Http` arm `post_json` answered `Ok(1)`, but this call expects `Result<Degree, Error>`; answer with a value of that type".into())
    );
}
