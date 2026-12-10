//! `std/math`: constants, the functions of analysis and trigonometry on a
//! `Float`, and the bits of a number.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&in_main(body)).unwrap_or_else(|error| error)
}

fn in_main(body: &str) -> String {
    format!("use std/math\n\nfn main() {{\n{body}\n}}\n")
}

fn first_error(source: &str) -> (String, String) {
    let errors = check_source(source);
    let error = errors.first().expect("an error");
    (
        error.message.clone(),
        error.help.clone().unwrap_or_default(),
    )
}

#[test]
fn constants_are_read_through_the_module() {
    assert_eq!(
        printed(
            "    println(\"${math::PI} ${math::E} ${math::MAX_INT} ${math::MIN_INT} ${math::EPSILON}\")"
        ),
        "3.141592653589793 2.718281828459045 9223372036854775807 -9223372036854775808 0.0000000000000002220446049250313"
    );
}

#[test]
fn float_limits_and_the_values_that_are_not_numbers_are_constants() {
    assert_eq!(
        printed(
            "    println(\"${math::MAX_FLOAT > 1.0} ${(math::MAX_FLOAT * 2.0).is_infinite()} ${math::SMALLEST_FLOAT / 2.0} ${math::SMALLEST_FLOAT > 0.0} ${math::INFINITY} ${-math::INFINITY} ${math::NAN.is_nan()}\")"
        ),
        "true true 0 true inf -inf true"
    );
}

#[test]
fn a_constant_of_the_module_needs_the_import() {
    assert_eq!(
        first_error("fn main() {\n    println(\"${math::PI}\")\n}\n"),
        (
            "module `std/math` is not imported in this file".to_string(),
            "add `use std/math` at the top of the file; `math::PI` then names the constant"
                .to_string()
        )
    );
}

#[test]
fn a_constant_of_the_module_is_not_a_name_of_the_file() {
    assert_eq!(
        first_error(&in_main("    println(\"${PI}\")")).0,
        "unknown identifier `PI`"
    );
}

#[test]
fn a_file_keeps_its_own_constant_of_the_same_name() {
    assert_eq!(
        run_source(
            "use std/math\n\nconst PI: Float = 3.0\n\nfn main() {\n    println(\"${PI} ${math::PI}\")\n}\n"
        ),
        Ok("3 3.141592653589793".to_string())
    );
}

#[test]
fn roots_powers_and_logarithms() {
    assert_eq!(
        printed(
            "    println(\"${16.0.sqrt()} ${27.0.cbrt()} ${2.0.pow(10.0)} ${2.0.pow(-1.0)} ${math::E.log()} ${1000.0.log(10.0)} ${1024.0.log(2.0)} ${81.0.log(3.0).to_fixed(6)} ${0.0.exp()}\")"
        ),
        "4 3 1024 0.5 1 3 10 4.000000 1"
    );
}

#[test]
fn small_arguments_keep_their_digits_in_log_1p_and_exp_m1() {
    assert_eq!(
        printed(
            "    let tiny = 0.000000000000001\n    println(\"${tiny.log_1p().to_exponential(6)} ${tiny.exp_m1().to_exponential(6)}\")"
        ),
        "1.000000e-15 1.000000e-15"
    );
}

#[test]
fn trigonometric_and_hyperbolic_functions_work_in_radians() {
    assert_eq!(
        printed(
            "    let quarter = math::PI / 2.0\n    println(\"${quarter.sin()} ${0.0.cos()} ${(math::PI / 4.0).tan().to_fixed(6)} ${1.0.asin().to_fixed(6)} ${(1.0.atan() * 4.0).to_fixed(6)} ${1.0.atan2(-1.0).to_fixed(6)} ${0.0.sinh()} ${0.0.cosh()} ${0.5.tanh().atanh().to_fixed(6)} ${1.0.acosh()} ${0.0.asinh()} ${1.0.acos()}\")"
        ),
        "1 1 1.000000 1.570796 3.141593 2.356194 0 1 0.500000 0 0 0"
    );
}

#[test]
fn hypot_is_the_length_of_the_diagonal() {
    assert_eq!(printed("    println(\"${3.0.hypot(4.0)}\")"), "5");
}

#[test]
fn an_argument_outside_the_domain_gives_nan_or_an_infinity() {
    assert_eq!(
        printed(
            "    println(\"${(-1.0).sqrt()} ${(-1.0).log()} ${0.0.log()} ${2.0.asin()} ${(1.0 / 0.0).is_finite()} ${1.0.is_finite()} ${(0.0 / 0.0).is_infinite()}\")"
        ),
        "NaN NaN -inf NaN false true false"
    );
}

#[test]
fn the_bits_of_a_float_go_and_come_back() {
    assert_eq!(
        printed(
            "    println(\"${1.0.to_bits()} ${(-2.5).to_bits().to_base(16)} ${math::float_from_bits(4609434218613702656)} ${math::float_from_bits(0.1.to_bits()) == 0.1}\")"
        ),
        "4607182418800017408 -3ffc000000000000 1.5 true"
    );
}

#[test]
fn a_method_of_the_module_needs_the_import() {
    assert_eq!(
        first_error("fn main() {\n    println(\"${2.0.sqrt()}\")\n}\n"),
        (
            "type `Float` has no method `sqrt`".to_string(),
            "`sqrt` comes from `std/math`: add `use std/math`".to_string()
        )
    );
}

#[test]
fn pow_takes_a_float_exponent() {
    assert_eq!(
        first_error(&in_main("    println(\"${2.0.pow(3)}\")")).0,
        "type mismatch: expected `Float`, found `Int`"
    );
}
