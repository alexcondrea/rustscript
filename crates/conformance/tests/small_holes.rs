//! A minus in front of a method call on a number, `abs` on a `Float` and a
//! `Decimal`, and the `\u{...}` escape.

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

fn printed(body: &str) -> Result<String, String> {
    run_source(&format!("fn main() {{\n{body}\n}}\n"))
}

#[test]
fn minus_before_a_method_call_on_a_literal_is_an_error() {
    let source = "fn main() {\n    println(\"${-5.abs()}\")\n}\n";

    assert_eq!(
        one_error(source),
        (
            "a minus in front of a method call applies to the result of the call".to_string(),
            "write `(-5).abs()` or `-(5.abs())`".to_string()
        )
    );
}

#[test]
fn minus_before_a_method_call_on_a_float_literal_is_an_error() {
    let source = "fn main() {\n    println(\"${-2.5.floor()}\")\n}\n";

    assert_eq!(
        one_error(source).1,
        "write `(-2.5).floor()` or `-(2.5.floor())`"
    );
}

#[test]
fn parenthesised_forms_are_accepted() {
    assert_eq!(
        printed("    println(\"${(-5).abs()} ${-(5.abs())} ${(-2.5).floor()}\")"),
        Ok("5 -5 -3".to_string())
    );
}

#[test]
fn abs_of_a_float_is_a_float() {
    assert_eq!(
        printed("    let f = -2.5\n    println(\"${f.abs()}\")"),
        Ok("2.5".to_string())
    );
}

#[test]
fn abs_of_a_decimal_is_a_decimal() {
    assert_eq!(
        printed("    let d = -19.90d\n    println(\"${d.abs()}\")"),
        Ok("19.90".to_string())
    );
}

#[test]
fn abs_of_a_decimal_that_cannot_be_negated_is_a_runtime_error() {
    let source = "fn main() {\n    let d = -170141183460469231731687303715884105727d - 1d\n    println(\"${d.abs()}\")\n}\n";

    assert_eq!(
        run_source(source),
        Err("Decimal overflow in `abs`".to_string())
    );
}

#[test]
fn unicode_escape_writes_the_character() {
    assert_eq!(
        printed("    println(\"\\u{e9}\\u{1F600}\")"),
        Ok("\u{e9}\u{1F600}".to_string())
    );
}

#[test]
fn unicode_escape_with_an_invalid_scalar_is_one_error() {
    let source = "fn main() {\n    println(\"\\u{D800}\")\n}\n";

    assert_eq!(
        one_error(source),
        (
            "`\\u{D800}` is not a Unicode character".to_string(),
            "write 1 to 6 hex digits of a Unicode scalar value, as in `\\u{e9}`; `D800` to `DFFF` and values above `10FFFF` are not characters".to_string()
        )
    );
}

#[test]
fn unicode_escape_without_digits_is_one_error() {
    let source = "fn main() {\n    println(\"\\u{}\")\n}\n";

    assert_eq!(one_error(source).0, "`\\u{}` is not a Unicode character");
}
