//! `BigInt`: a whole number of any size, beside the 64-bit `Int`.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> Result<String, String> {
    run_source(&format!(
        "use std/math\nuse std/json\n\nfn main() {{\n{body}\n}}\n"
    ))
}

fn first_error(body: &str) -> (String, String) {
    let errors = check_source(&format!("fn main() {{\n{body}\n}}\n"));
    let error = errors.first().expect("an error");
    (
        error.message.clone(),
        error.help.clone().unwrap_or_default(),
    )
}

const BIG: &str = "let a = BigInt.parse(\"123456789012345678901234567890\") ?? BigInt.from_int(0)";

#[test]
fn arithmetic_goes_beyond_64_bits() {
    assert_eq!(
        printed(&format!(
            "    {BIG}\n    let b = BigInt.from_int(7)\n    println(\"${{a + b}} ${{a - b}} ${{a * b}} ${{a / b}} ${{-a}}\")"
        )),
        Ok("123456789012345678901234567897 123456789012345678901234567883 864197523086419752308641975230 17636684144620811271604938270 -123456789012345678901234567890".to_string())
    );
}

#[test]
fn division_and_remainder_cut_toward_zero_as_for_int() {
    assert_eq!(
        printed(
            "    let n = BigInt.from_int(-7)\n    let d = BigInt.from_int(2)\n    println(\"${n / d} ${n % d}\")"
        ),
        Ok("-3 -1".to_string())
    );
}

#[test]
fn division_by_zero_stops_the_program() {
    assert_eq!(
        printed("    let z = BigInt.from_int(0)\n    println(\"${BigInt.from_int(7) / z}\")"),
        Err("division by zero".to_string())
    );
}

#[test]
fn remainder_by_zero_stops_the_program() {
    assert_eq!(
        printed("    let z = BigInt.from_int(0)\n    println(\"${BigInt.from_int(7) % z}\")"),
        Err("remainder by zero".to_string())
    );
}

#[test]
fn parse_reads_a_base_and_one_form_only() {
    assert_eq!(
        printed(
            r#"    let texts = ["+5", " 7", "1_000", "", "-"]
    var read = []
    for text in texts {
        read.push(BigInt.parse(text))
    }
    let hex = BigInt.parse("-FF", 16)
    println("${hex} ${read}")"#
        ),
        Ok("Some(-255) [None, None, None, None, None]".to_string())
    );
}

#[test]
fn a_base_out_of_range_written_as_a_literal_is_an_error() {
    assert_eq!(
        first_error("    let n = BigInt.parse(\"1\", 40)"),
        (
            "`BigInt.parse` needs a base from 2 to 36, found `40`".to_string(),
            "16 is hexadecimal, 8 octal and 2 binary".to_string()
        )
    );
}

#[test]
fn to_int_is_none_when_the_number_does_not_fit() {
    assert_eq!(
        printed(&format!(
            "    {BIG}\n    println(\"${{a.to_int()}} ${{BigInt.from_int(-7).to_int()}}\")"
        )),
        Ok("None Some(-7)".to_string())
    );
}

#[test]
fn pow_and_to_base_write_big_powers() {
    assert_eq!(
        printed(
            "    println(\"${BigInt.from_int(2).pow(100)} ${BigInt.from_int(-255).to_base(16)}\")"
        ),
        Ok("1267650600228229401496703205376 -ff".to_string())
    );
}

#[test]
fn pow_with_a_negative_constant_exponent_is_an_error() {
    let errors = check_source(
        "use std/math\n\nfn main() {\n    println(\"${BigInt.from_int(2).pow(-1)}\")\n}\n",
    );
    assert_eq!(
        errors.first().map(|e| e.message.clone()),
        Some("`pow` requires `exponent >= 0`".to_string())
    );
}

#[test]
fn pow_beyond_the_size_limit_stops_the_program() {
    assert_eq!(
        printed("    let e = 1 << 27\n    println(\"${BigInt.from_int(2).pow(e)}\")"),
        Err("BigInt overflow in `pow`: the result would have more than 67108864 bits".to_string())
    );
}

#[test]
fn the_methods_of_std_math_need_the_import() {
    assert_eq!(
        first_error("    let n = BigInt.from_int(1).to_int()"),
        (
            "type `BigInt` has no method `to_int`".to_string(),
            "`to_int` comes from `std/math`: add `use std/math`".to_string()
        )
    );
}

#[test]
fn big_int_and_int_do_not_mix() {
    assert_eq!(
        first_error("    let b = BigInt.from_int(7)\n    let c = b + 1"),
        (
            "type mismatch: expected `BigInt`, found `Int`".to_string(),
            "`Int` and `BigInt` do not mix: convert the `Int` with `BigInt.from_int(1)`"
                .to_string()
        )
    );
}

#[test]
fn a_big_int_is_not_an_int() {
    assert_eq!(
        first_error("    let n: Int = BigInt.from_int(7)").1,
        "a `BigInt` becomes an `Int` only when it fits: `b.to_int()` (after `use std/math`) returns an `Int?`, or make the target a `BigInt`"
    );
}

#[test]
fn a_big_int_is_ordered() {
    assert_eq!(
        run_source(
            "use std/list\n\nfn biggest<T: Ordered>(a: T, b: T) -> T {\n    if a < b { b } else { a }\n}\n\nfn main() {\n    let one = BigInt.from_int(1)\n    let two = BigInt.from_int(2)\n    println(\"${biggest(one, two)} ${[two, one].min()} ${one.compare(two)} ${one == BigInt.from_int(1)}\")\n}\n"
        ),
        Ok("2 Some(1) -1 true".to_string())
    );
}

#[test]
fn json_writes_a_string_and_reads_a_string_or_a_small_number() {
    assert_eq!(
        run_source(
            r#"use std/json

pub struct Account { pub balance: BigInt }

fn main() {
    let a = Account { balance: BigInt.parse("99999999999999999999999") ?? BigInt.from_int(0) }
    let text = json::encode(a)
    let small = "{\"balance\":5}"
    println("${text} ${json::decode<Account>(text)} ${json::decode<Account>(small)}")
}
"#
        ),
        Ok("{\"balance\":\"99999999999999999999999\"} Ok(Account { balance: 99999999999999999999999 }) Ok(Account { balance: 5 })".to_string())
    );
}

#[test]
fn json_refuses_a_number_beyond_64_bits() {
    assert_eq!(
        run_source(
            "use std/json\n\npub struct Account { pub balance: BigInt }\n\nfn main() {\n    match json::decode<Account>(\"{\\\"balance\\\":1.5}\") {\n        Ok(_) => println(\"ok\"),\n        Err(error) => println(error.message),\n    }\n}\n"
        ),
        Ok("field `balance`: expected a whole number for BigInt, got 1.5; a number beyond 64 bits is written as a JSON string".to_string())
    );
}

#[test]
fn sql_stores_a_big_int_as_text() {
    assert_eq!(
        run_source(
            "use std/sql::{Sql, Error}\n\npub struct Row { pub n: BigInt }\n\nfn body() -> Result<(), Error> !Sql {\n    Sql.execute(\"CREATE TABLE t (n TEXT)\")?\n    let n = BigInt.parse(\"123456789012345678901234567890\") ?? BigInt.from_int(0)\n    Sql.execute(\"INSERT INTO t (n) VALUES (?)\", [n])?\n    for row in Sql.query<Row>(\"SELECT n FROM t\")? {\n        println(\"${row.n + BigInt.from_int(1)}\")\n    }\n    Ok(())\n}\n\npub fn main() !Sql {\n    match body() {\n        Ok(_) => {}\n        Err(error) => println(\"Err: ${error.message}\"),\n    }\n}\n"
        ),
        Ok("123456789012345678901234567891".to_string())
    );
}

#[test]
fn xml_writes_and_reads_the_digits() {
    assert_eq!(
        run_source(
            r#"use std/xml

pub struct Account { pub balance: BigInt }

fn main() {
    let a = Account { balance: BigInt.parse("99999999999999999999999") ?? BigInt.from_int(0) }
    let text = xml::encode(a, "account")
    println("${text} ${xml::decode<Account>(text)}")
}
"#
        ),
        Ok("<account><balance>99999999999999999999999</balance></account> Ok(Account { balance: 99999999999999999999999 })".to_string())
    );
}
