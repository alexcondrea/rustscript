//! A `Decimal` literal that does not fit the 128-bit digits or the 255
//! fractional digits is an error, never a silent zero.

use rsc_conformance::check_source;

fn error_of(literal: &str) -> Vec<(String, String)> {
    let source = format!("pub fn demo() -> Decimal {{\n    {literal}\n}}\n");
    check_source(&source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

#[test]
fn whole_part_with_too_many_digits_is_an_error() {
    assert_eq!(
        error_of("9999999999999999999999999999999999999999999d"),
        vec![(
            "decimal literal `9999999999999999999999999999999999999999999d` does not fit in a `Decimal`: the digits without the point are at most 170141183460469231731687303715884105727 and there are at most 255 fractional digits".to_string(),
            "the digits of a `Decimal` without the point are at most `170141183460469231731687303715884105727` (39 digits) and it has at most 255 fractional digits; a whole part this large does not fit".to_string(),
        )]
    );
}

#[test]
fn fraction_with_too_many_digits_names_the_nearest_literal() {
    assert_eq!(
        error_of("1.00000000000000000000000000000000000000001d"),
        vec![(
            "decimal literal `1.00000000000000000000000000000000000000001d` does not fit in a `Decimal`: the digits without the point are at most 170141183460469231731687303715884105727 and there are at most 255 fractional digits".to_string(),
            "the digits of a `Decimal` without the point are at most `170141183460469231731687303715884105727` (39 digits) and it has at most 255 fractional digits; the nearest literal that fits is `1.00000000000000000000000000000000000000d`".to_string(),
        )]
    );
}

#[test]
fn nearest_literal_given_in_the_help_checks() {
    assert_eq!(
        error_of("1.00000000000000000000000000000000000000d"),
        Vec::new()
    );
}

#[test]
fn literal_of_38_digits_is_fine() {
    assert_eq!(
        error_of("99999999999999999999999999999999999999d"),
        Vec::new()
    );
}

#[test]
fn tiny_literal_with_many_fractional_digits_is_fine() {
    let zeros = "0".repeat(199);
    assert_eq!(error_of(&format!("0.{zeros}1d")), Vec::new());
}

#[test]
fn literal_with_more_than_255_fractional_digits_is_an_error() {
    let zeros = "0".repeat(255);
    assert_eq!(error_of(&format!("0.{zeros}1d")).len(), 1);
}

#[test]
fn literal_of_39_digits_below_the_limit_is_fine() {
    assert_eq!(
        error_of("170141183460469231731687303715884105727d"),
        Vec::new()
    );
}

#[test]
fn literal_of_39_digits_above_the_limit_is_an_error() {
    assert_eq!(
        error_of("170141183460469231731687303715884105728d"),
        vec![(
            "decimal literal `170141183460469231731687303715884105728d` does not fit in a `Decimal`: the digits without the point are at most 170141183460469231731687303715884105727 and there are at most 255 fractional digits".to_string(),
            "the digits of a `Decimal` without the point are at most `170141183460469231731687303715884105727` (39 digits) and it has at most 255 fractional digits; a whole part this large does not fit".to_string(),
        )]
    );
}
