//! A function without a body is what the contract of a native leaf declares.
//! In a program it is an error, and a body that lost its `{` is still
//! reported as that.

use rsc_conformance::check_source;

fn messages_and_helps(source: &str) -> Vec<(String, String)> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

#[test]
fn function_without_a_body_in_a_program_is_an_error() {
    let source = r#"
pub fn slugify(title: String) -> String

pub fn main() -> String {
    slugify("A b")
}
"#;

    assert_eq!(
        messages_and_helps(source),
        vec![(
            "function `slugify` has no body".to_string(),
            "write the body in `{ ... }` after the signature; only the contract of a native leaf declares a function without one".to_string()
        )]
    );
}

#[test]
fn function_without_a_body_at_the_end_of_a_program_is_an_error() {
    let source = "pub fn main() -> Int {\n    1\n}\n\nfn late(n: Int) -> Int\n";

    assert_eq!(
        messages_and_helps(source)
            .into_iter()
            .map(|(message, _)| message)
            .collect::<Vec<_>>(),
        vec!["function `late` has no body".to_string()]
    );
}

#[test]
fn body_that_lost_its_opening_brace_is_reported_as_a_missing_brace() {
    let source = "pub fn main() -> Int\n    let n = 1\n    n\n}\n";

    let messages: Vec<String> = messages_and_helps(source)
        .into_iter()
        .map(|(message, _)| message)
        .collect();

    assert!(
        messages[0].contains("expected `{`"),
        "unexpected first message: {messages:?}"
    );
}
