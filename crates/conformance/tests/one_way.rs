//! A thing is written one way. A second spelling that another language has is
//! one error whose help shows the one way, and a method of the same name on a
//! type the program declares stays legal.

use rsc_conformance::check_source;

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

fn message_and_help(source: &str) -> (Vec<String>, String) {
    (messages(source), only_help(source))
}

const NO_VALUE_HELP: &str = "the type of \"no value\" is written `()`: `-> Result<(), Error>`; a function that returns nothing needs no `->` at all";

#[test]
fn unit_as_a_type_name_points_to_the_empty_parentheses() {
    let source = r#"
pub fn save(name: String) -> Result<Unit, String> {
    Ok(())
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["unknown type `Unit`".to_string()],
            NO_VALUE_HELP.to_string()
        )
    );
}

#[test]
fn void_gets_the_same_help_as_unit() {
    let source = "pub fn log_it(line: String) -> void {\n}\n";

    assert_eq!(only_help(source), NO_VALUE_HELP);
}

#[test]
fn empty_parentheses_and_no_return_type_compile() {
    let source = r#"
pub fn save(name: String) -> Result<(), String> {
    Ok(())
}

pub fn log_it(line: String) {
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn struct_called_unit_is_still_a_type() {
    let source = r#"
pub struct Unit { pub label: String }

pub fn label(unit: Unit) -> String {
    unit.label
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn mismatch_with_no_value_prints_the_empty_parentheses() {
    let source = r#"
pub fn log_it(line: String) {
}

pub fn main() -> Int {
    log_it("a")
}
"#;

    assert_eq!(
        messages(source),
        vec!["type mismatch: expected `Int`, found `()`"]
    );
}
