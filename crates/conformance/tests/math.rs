//! `std/math`: constants, the functions of analysis and trigonometry on a
//! `Float`, and the bits of a number.

use rsc_conformance::{ProjectFixture, check_source, run_source};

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
fn a_constant_of_the_module_counts_as_a_constant_in_a_const_a_default_and_requires() {
    assert_eq!(
        run_source(
            "use std/math\n\nconst TAU: Float = math::PI * 2.0\n\nfn scale(x: Float = math::PI) -> Float {\n    x * 2.0\n}\n\nfn next(n: Int) -> Int\n    requires n < math::MAX_INT else \"the next number would not fit\"\n{\n    n + 1\n}\n\nfn main() {\n    println(\"${TAU == scale()} ${next(1)}\")\n}\n"
        ),
        Ok("true 2".to_string())
    );
}

#[test]
fn modules_of_a_project_read_the_constants_each_after_its_own_import() {
    let project = ProjectFixture::new(&[
        (
            "app/src/main.rsx",
            "use std/math\nuse circle\n\nfn main() {\n    println(\"${circle::area(1.0) == math::PI}\")\n}\n",
        ),
        (
            "app/src/circle/circle.rsx",
            "use std/math\n\npub fn area(r: Float) -> Float {\n    math::PI * r * r\n}\n",
        ),
    ]);

    assert_eq!(project.run(), Ok("true".to_string()));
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

#[test]
fn bitwise_operations_work_on_the_two_s_complement_bits() {
    assert_eq!(
        printed(
            "    println(\"${12.bit_and(10)} ${12.bit_or(3)} ${12.bit_xor(10)} ${0.bit_not()} ${(-8).bit_and(255)}\")"
        ),
        "8 15 6 -1 248"
    );
}

#[test]
fn bits_are_counted_on_all_64_bits() {
    assert_eq!(
        printed(
            "    println(\"${255.count_ones()} ${(-1).count_ones()} ${1.leading_zeros()} ${8.trailing_zeros()} ${0.trailing_zeros()} ${255.bit_length()} ${0.bit_length()} ${(-1).bit_length()}\")"
        ),
        "8 64 63 3 64 8 0 64"
    );
}

#[test]
fn a_shift_by_64_or_more_leaves_only_the_fill() {
    assert_eq!(
        printed(
            "    println(\"${1.shift_left(62)} ${1.shift_left(63)} ${1.shift_left(64)} ${(-1).shift_right(64)} ${(-1).shift_right(64, true)} ${5.shift_right(0)}\")"
        ),
        "4611686018427387904 -9223372036854775808 0 -1 0 5"
    );
}

#[test]
fn shift_right_keeps_the_sign_unless_unsigned() {
    assert_eq!(
        printed("    println(\"${(-16).shift_right(2)} ${(-16).shift_right(2, true)}\")"),
        "-4 4611686018427387900"
    );
}

#[test]
fn rotations_and_reversals_keep_every_bit() {
    assert_eq!(
        printed(
            "    println(\"${1.rotate_left(-1)} ${math::MIN_INT.rotate_left(1)} ${1.rotate_left(65)} ${1.reverse_bits()} ${1.reverse_bytes().to_base(16)} ${258.reverse_bytes().reverse_bytes()}\")"
        ),
        "-9223372036854775808 1 2 -9223372036854775808 100000000000000 258"
    );
}

#[test]
fn a_negative_shift_written_in_the_source_is_a_compile_error() {
    assert_eq!(
        first_error(&in_main("    println(\"${1.shift_left(-1)}\")")),
        (
            "`shift_left` requires `count >= 0`".to_string(),
            "a shift moves the bits by zero places or more; `rotate_left` takes a negative count"
                .to_string()
        )
    );
}

#[test]
fn a_negative_shift_known_when_it_runs_stops_the_program() {
    assert_eq!(
        run_source(&in_main(
            "    let count = Int.parse(\"-3\") ?? 0\n    println(\"${8.shift_right(count)}\")"
        )),
        Err("`shift_right` requires `count >= 0`: a shift moves the bits by zero places or more; `rotate_left` takes a negative count".to_string())
    );
}
