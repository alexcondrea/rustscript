//! `Patch<T>` of `std/json` tells the three states of a field of a JSON
//! Merge Patch body (RFC 7386) apart: absent, `null` and a value.

use rsc_conformance::{ProjectFixture, check_source, run_source};
use rsc_leafs::emit_typescript_dts;
use rsc_pkg::load_project;

/// What `main` prints for each body decoded into `DegreePatch`, one line each.
fn decoded(bodies: &[&str]) -> Result<String, String> {
    let calls: Vec<String> = bodies
        .iter()
        .map(|body| format!("    println(decoded({body:?}))\n"))
        .collect();
    run_source(&format!(
        r#"use std/json::{{Patch}}

pub struct DegreePatch {{ pub title: Patch<String>, pub note: Patch<String> }}

fn shown(patch: Patch<String>) -> String {{
    match patch {{
        Patch::Absent => "Absent",
        Patch::Null => "Null",
        Patch::Set(value) => "Set(${{value}})",
    }}
}}

fn decoded(raw: String) -> String {{
    match json::decode<DegreePatch>(raw) {{
        Ok(patch) => "${{shown(patch.title)}} ${{shown(patch.note)}}",
        Err(error) => error.message,
    }}
}}

pub fn main() {{
{}}}
"#,
        calls.concat()
    ))
}

#[test]
fn absent_field_is_absent() {
    assert_eq!(decoded(&["{}"]), Ok("Absent Absent".into()));
}

#[test]
fn null_field_is_null() {
    assert_eq!(decoded(&[r#"{"note":null}"#]), Ok("Absent Null".into()));
}

#[test]
fn field_with_a_value_is_set() {
    assert_eq!(decoded(&[r#"{"note":"x"}"#]), Ok("Absent Set(x)".into()));
}

#[test]
fn field_with_a_wrong_type_names_the_field_path() {
    assert_eq!(
        decoded(&[r#"{"note":5}"#]),
        Ok("field `note`: expected String, got 5".into())
    );
}

const NESTED: &str = r#"use std/json::{Patch}

pub struct Address { pub city: Patch<String>, pub zip: String }
pub struct Person { pub name: Patch<String>, pub address: Address }

pub fn main() {
    let raw = RAW
    let text = match json::decode<Person>(raw) {
        Ok(person) => json::encode(person),
        Err(error) => error.message,
    }
    println(text)
}
"#;

#[test]
fn wrong_type_in_a_nested_patch_field_names_the_field_path() {
    let source = NESTED.replace("RAW", r#""{\"address\":{\"zip\":\"1\",\"city\":3}}""#);

    assert_eq!(
        run_source(&source),
        Ok("field `address.city`: expected String, got 3".into())
    );
}

#[test]
fn encode_round_trip_leaves_absent_fields_out() {
    let source = NESTED.replace("RAW", r#""{\"name\":null,\"address\":{\"zip\":\"1\"}}""#);

    assert_eq!(
        run_source(&source),
        Ok(r#"{"name":null,"address":{"zip":"1"}}"#.into())
    );
}

#[test]
fn absent_field_of_a_struct_variant_is_left_out() {
    let source = r#"use std/json::{Patch}

pub enum Change { Rename { title: Patch<String>, note: Patch<String> }, Drop }

pub fn main() {
    println(json::encode(Change::Rename { title: Patch::Absent, note: Patch::Set("n") }))
}
"#;

    assert_eq!(
        run_source(source),
        Ok(r#"{"type":"Rename","note":"n"}"#.into())
    );
}

#[test]
fn outside_a_field_null_is_null_and_a_value_is_set() {
    let source = r#"use std/json::{Patch}
use std/list

fn shown(patch: Patch<Int>) -> String {
    match patch {
        Patch::Absent => "Absent",
        Patch::Null => "Null",
        Patch::Set(value) => "Set(${value})",
    }
}

pub fn main() {
    let top = match json::decode<Patch<Int>>("null") {
        Ok(patch) => shown(patch),
        Err(error) => error.message,
    }
    let items = match json::decode<List<Patch<Int>>>("[1, null]") {
        Ok(items) => for item in items { shown(item) },
        Err(error) => [error.message],
    }
    let values = match json::decode<Map<String, Patch<Int>>>("{\"a\": 2}") {
        Ok(values) => shown(values["a"] ?? Patch::Absent),
        Err(error) => error.message,
    }
    println("${top} ${items.join(" ")} ${values}")
}
"#;

    assert_eq!(run_source(source), Ok("Null Set(1) Null Set(2)".into()));
}

#[test]
fn absent_outside_a_field_is_encoded_as_null() {
    let source = r#"use std/json::{Patch}

pub fn main() {
    println(json::encode([Patch::Absent, Patch::Null, Patch::Set(3)]))
}
"#;

    assert_eq!(run_source(source), Ok("[null,null,3]".into()));
}

/// The messages and helps of the errors `source` has, one per line.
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
fn patch_of_an_optional_type_is_an_error() {
    let source = r#"use std/json::{Patch}

pub struct DegreePatch { pub note: Patch<String?> }

pub fn main() {
    println(json::encode(DegreePatch { note: Patch::Absent }))
}
"#;

    assert_eq!(
        errors_of(source),
        vec![
            "`Patch<String?>` holds an optional type | write `Patch<String>`: a `null` in the JSON is already `Patch::Null`"
                .to_string()
        ]
    );
}

#[test]
fn match_without_null_is_not_exhaustive() {
    let source = r#"use std/json::{Patch}

fn shown(patch: Patch<Int>) -> String {
    match patch {
        Patch::Absent => "Absent",
        Patch::Set(value) => "${value}",
    }
}

pub fn main() {
    println(shown(Patch::Null))
}
"#;

    assert_eq!(
        errors_of(source),
        vec![
            "non-exhaustive `match` on `Patch`: missing variant(s) `Null` | add match arm `Patch::Null => ...`"
                .to_string()
        ]
    );
}

#[test]
fn patch_is_not_an_sql_param() {
    let source = r#"use std/json::{Patch}
use std/sql::{Sql, Error}

fn save(note: Patch<String>) -> Result<(), Error> !Sql {
    let _ = Sql.execute("UPDATE degree SET note = ?", [note])?
    Ok(())
}

pub fn main() {}
"#;

    assert_eq!(
        check_source(source)
            .iter()
            .map(|error| error.message.clone())
            .collect::<Vec<_>>(),
        vec!["`Patch` is not a `SqlParam`: its variant `Set` carries data".to_string()]
    );
}

#[test]
fn patch_without_its_import_is_an_error() {
    let source = r#"use std/json

pub struct DegreePatch { pub note: Patch<String> }

pub fn main() {}
"#;

    assert_eq!(
        errors_of(source),
        vec![
            "`Patch` is not imported in this file | a type of a standard module is imported by name: `use std/json::{Patch}`"
                .to_string()
        ]
    );
}

#[test]
fn types_of_a_patch_field_may_be_left_out_or_null() {
    let fixture = ProjectFixture::new(&[(
        "app/src/main.rsx",
        r#"use std/json::{Patch}

pub struct DegreePatch { pub title: Patch<String>, pub tags: Patch<List<Int>> }

pub fn main() {}
"#,
    )]);
    let project = load_project(&fixture.app_dir()).expect("project loads");

    let dts = emit_typescript_dts(&project.user_module, &project.env);

    assert!(
        dts.contains(
            "export interface DegreePatch {\n  title?: string | null;\n  tags?: Array<number> | null;\n}"
        ) && !dts.contains("Patch<"),
        "{dts}"
    );
}

#[test]
fn types_of_an_optional_field_are_null_as_encode_writes_none() {
    let fixture = ProjectFixture::new(&[(
        "app/src/main.rsx",
        r#"pub struct Degree { pub title: String, pub note: String? }

pub enum Change { Renamed { note: String? } }

pub fn main() {}
"#,
    )]);
    let project = load_project(&fixture.app_dir()).expect("project loads");

    let dts = emit_typescript_dts(&project.user_module, &project.env);

    assert!(
        dts.contains("export interface Degree {\n  title: string;\n  note: string | null;\n}")
            && dts.contains("{ type: \"Renamed\"; note: string | null }"),
        "{dts}"
    );
}

#[test]
fn encode_writes_an_optional_field_that_is_none_as_null() {
    let output = run_source(
        "use std/json\n\npub struct Degree { pub title: String, pub note: String? }\n\nfn main() {\n    println(json::encode(Degree { title: \"Law\", note: None }))\n}\n",
    );

    assert_eq!(output, Ok("{\"title\":\"Law\",\"note\":null}".into()));
}
