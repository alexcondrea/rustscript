//! The operators on the bits of an `Int`: `&`, `|`, `^`, `<<`, `>>`, `!`
//! and their compound assignments, with Rust's precedence, and the wrapping
//! arithmetic of `Int`.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&in_main(body)).unwrap_or_else(|error| error)
}

fn in_main(body: &str) -> String {
    format!("fn main() {{\n{body}\n}}\n")
}

fn first_error(source: &str) -> (String, String) {
    let errors = check_source(source);
    let error = errors.first().expect("an error");
    (
        error.message.clone(),
        error.help.clone().unwrap_or_default(),
    )
}

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn and_or_and_exclusive_or_work_on_the_two_s_complement_bits() {
    assert_eq!(
        printed("    println(\"${12 & 10} ${12 | 3} ${12 ^ 10} ${-8 & 255}\")"),
        "8 15 6 248"
    );
}

#[test]
fn not_flips_every_bit_of_an_int_and_negates_a_bool() {
    assert_eq!(
        printed("    let n = 0\n    let done = false\n    println(\"${!n} ${!5} ${!done}\")"),
        "-1 -6 true"
    );
}

#[test]
fn shifts_move_the_bits_and_right_keeps_the_sign() {
    assert_eq!(
        printed("    println(\"${1 << 10} ${-16 >> 2} ${1 << 62} ${1 << 63} ${5 >> 0}\")"),
        "1024 -4 4611686018427387904 -9223372036854775808 5"
    );
}

#[test]
fn a_shift_by_64_or_more_leaves_only_the_fill() {
    assert_eq!(
        printed("    println(\"${1 << 64} ${1 << 100} ${-1 >> 64} ${7 >> 64}\")"),
        "0 0 -1 0"
    );
}

#[test]
fn precedence_follows_rust() {
    assert_eq!(
        printed(
            "    println(\"${1 + 2 << 3} ${1 | 2 ^ 3 & 4} ${6 & 3 == 2} ${2 * 3 & 4} ${-1 >> 1 + 1}\")"
        ),
        "24 3 true 4 -1"
    );
}

#[test]
fn a_range_end_takes_a_bit_operation_without_parentheses() {
    assert_eq!(
        printed(
            "    var count = 0\n    for i in 0..1 << 3 {\n        count += i & 1\n    }\n    println(\"${count}\")"
        ),
        "4"
    );
}

#[test]
fn compound_assignments_change_the_bits_of_a_variable() {
    assert_eq!(
        printed(
            "    var bits = 12\n    bits |= 1\n    bits ^= 4\n    bits <<= 2\n    bits >>= 1\n    bits &= 255\n    println(\"${bits}\")"
        ),
        "18"
    );
}

#[test]
fn a_constant_is_built_with_bit_operators() {
    assert_eq!(
        run_source(
            "const READ: Int = 1 << 0\nconst WRITE: Int = 1 << 1\nconst ALL: Int = READ | WRITE\n\nfn main() {\n    println(\"${ALL} ${ALL & !WRITE}\")\n}\n"
        ),
        Ok("3 1".to_string())
    );
}

#[test]
fn a_constant_that_shifts_by_a_negative_count_is_an_error_at_the_constant() {
    assert_eq!(
        messages(
            "const BACK: Int = -1\nconst BAD: Int = 1 << BACK\n\nfn main() {\n    println(\"${BAD}\")\n}\n"
        ),
        vec!["the value of `BAD` shifts by a negative count"]
    );
}

#[test]
fn a_requires_condition_reads_bits() {
    assert_eq!(
        first_error(
            "fn even(n: Int) -> Int\n    requires n & 1 == 0 else \"an even number\"\n{\n    n\n}\n\nfn main() {\n    println(\"${even(3)}\")\n}\n"
        ),
        (
            "`even` requires `n & 1 == 0`".to_string(),
            "an even number".to_string()
        )
    );
}

#[test]
fn nested_generic_types_still_close_with_two_angle_brackets() {
    assert_eq!(
        run_source(
            "fn count(rows: List<List<Int>>, index: Map<String, List<Int>>) -> Int {\n    rows.len() + index.len()\n}\n\nfn main() {\n    let rows: List<List<Int>> = [[1], [2]]\n    println(\"${count(rows, {\"a\": [1]})}\")\n}\n"
        ),
        Ok("3".to_string())
    );
}

#[test]
fn two_separate_greater_than_signs_are_not_a_shift() {
    assert!(!check_source(&in_main("    let wrong = 4 > > 1")).is_empty());
}

#[test]
fn a_bit_operator_on_truth_values_points_to_the_logical_one() {
    assert_eq!(
        first_error(&in_main(
            "    let ready = true\n    let both = ready & false"
        )),
        (
            "`&` works on the bits of an `Int`, found `Bool`".to_string(),
            "both of two truth values is `a && b`".to_string()
        )
    );
}

#[test]
fn a_caret_on_floats_is_not_a_power() {
    assert_eq!(
        first_error(&in_main("    let square = 2.0 ^ 2.0")),
        (
            "`^` works on the bits of an `Int`, found `Float`".to_string(),
            "`^` is the exclusive or of bits, not a power: write `x.pow(y)` after `use std/math`"
                .to_string()
        )
    );
}

#[test]
fn a_bit_operator_on_texts_is_one_error() {
    assert_eq!(
        messages(&in_main("    let joined = \"a\" | \"b\"")),
        vec!["`|` works on the bits of an `Int`, found `String`"]
    );
}

#[test]
fn a_bit_assignment_on_a_float_is_an_error() {
    assert_eq!(
        messages(&in_main("    var x = 1.5\n    x |= 2.0")),
        vec!["`|` works on the bits of an `Int`, found `Float`"]
    );
}

#[test]
fn not_on_a_text_names_both_meanings() {
    assert_eq!(
        messages(&in_main("    let empty = !\"text\"")),
        vec!["`!` negates a `Bool` or flips the bits of an `Int`, found `String`"]
    );
}

#[test]
fn a_negative_shift_written_in_the_source_is_a_compile_error() {
    assert_eq!(
        first_error(&in_main("    let n = 8\n    println(\"${n << -1}\")")),
        (
            "`<<` moves the bits by zero places or more, found -1".to_string(),
            "shift the other way: `n >> 1`".to_string()
        )
    );
}

#[test]
fn a_negative_shift_assignment_written_in_the_source_is_a_compile_error() {
    assert_eq!(
        first_error(&in_main("    var n = 8\n    n >>= -2")),
        (
            "`>>=` moves the bits by zero places or more, found -2".to_string(),
            "shift the other way: `<<= 2`".to_string()
        )
    );
}

#[test]
fn a_negative_shift_known_when_it_runs_stops_the_program() {
    assert!(
        printed("    let count = Int.parse(\"-3\") ?? 0\n    println(\"${8 >> count}\")")
            .contains("`>>` needs a count of zero or more, found -3")
    );
}

#[test]
fn a_prefix_ampersand_is_still_a_borrow() {
    assert_eq!(
        messages(
            "fn total(items: List<Int>) -> Int {\n    items.len()\n}\n\nfn main() {\n    let items = [1]\n    println(\"${total(&items)}\")\n}\n"
        ),
        vec!["`&` borrows are not used in RustScript"]
    );
}

#[test]
fn a_rust_closure_is_still_one_error() {
    assert_eq!(
        messages(&in_main(
            "    let items = [1, 2]\n    let more = items.map(|x| x + 1)"
        )),
        vec!["Rust-style `|x| ...` closures are not used in RustScript"]
    );
}

#[test]
fn a_rust_closure_without_parameters_is_still_one_error() {
    assert_eq!(
        messages(&in_main("    let later = || 1")),
        vec!["Rust-style `|x| ...` closures are not used in RustScript"]
    );
}

#[test]
fn wrapping_arithmetic_takes_an_int() {
    assert_eq!(
        messages(&in_main("    let sum = 1.wrapping_add(1.5)")),
        vec!["type mismatch: expected `Int`, found `Float`"]
    );
}

#[test]
fn wrapping_arithmetic_wraps_around_on_the_64_bits() {
    assert_eq!(
        printed(
            "    let max = 9223372036854775807\n    let min = -max - 1\n    println(\"${max.wrapping_add(1) == min} ${min.wrapping_sub(1) == max} ${max.wrapping_mul(2)} ${3.wrapping_mul(4)}\")"
        ),
        "true true -2 12"
    );
}

#[test]
fn plain_arithmetic_still_stops_on_overflow() {
    assert!(
        printed("    let max = 9223372036854775807\n    println(\"${max + 1}\")")
            .contains("Int overflow in `+`")
    );
}

/// FNV-1a over the UTF-8 bytes of a text, 64 bits. The offset basis
/// 0xcbf29ce484222325 does not fit a positive `Int`, so it is written as
/// the negative number with the same bits.
const FNV_1A: &str = r#"
fn fnv_1a(text: String) -> Int {
    let data = Bytes.from_utf8(text)
    var hash = -3750763034362895579
    for i in 0..data.len() {
        hash ^= data.read_uint(i, 1) ?? 0
        hash = hash.wrapping_mul(1099511628211)
    }
    hash
}

fn main() {
    println("${fnv_1a("hello")} ${fnv_1a("Grüße")} ${fnv_1a("")}")
}
"#;

#[test]
fn a_64_bit_fnv_1a_hash_matches_the_reference() {
    assert_eq!(
        run_source(FNV_1A),
        Ok("-6615550055289275125 2370914383194009784 -3750763034362895579".to_string())
    );
}

#[test]
fn the_formatter_writes_bit_operators_like_other_binary_operators() {
    let source = "fn main() {\n    var bits = (1<<4)|(2&3)^!0\n    bits<<=1\n    bits>>=1\n    bits &= 7\n    bits |= 8\n    bits ^= 1\n    let range = 0..(1 << 2)\n    println(\"${bits} ${range.len()} ${(1 | 2) & 3}\")\n}\n";
    assert_eq!(
        rsc_fmt::format_source(source).expect("formats"),
        "fn main() {\n    var bits = 1 << 4 | 2 & 3 ^ !0\n    bits <<= 1\n    bits >>= 1\n    bits &= 7\n    bits |= 8\n    bits ^= 1\n    let range = 0..1 << 2\n    println(\"${bits} ${range.len()} ${(1 | 2) & 3}\")\n}\n"
    );
}
