//! Bytes written as text and read back: base64, base32 and hexadecimal on
//! `Bytes`, and what reading a text that is not one gives.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&format!("fn main() {{\n{body}\n}}\n")).unwrap_or_else(|error| error)
}

#[test]
fn base64_is_padded_unless_asked_and_uses_the_url_alphabet_when_asked() {
    let output = printed(
        r#"    let data = Bytes.from_utf8("hi?>")
    println("${data.to_base64()} ${data.to_base64(false)} ${data.to_base64_url()} ${data.to_base64_url(false)}")"#,
    );

    assert_eq!(output, "aGk/Pg== aGk/Pg aGk_Pg== aGk_Pg");
}

#[test]
fn base64_is_read_back_padded_or_not() {
    let output = printed(
        r#"    let padded = Bytes.from_base64("aGk/Pg==") ?? Bytes.from_utf8("-")
    let unpadded = Bytes.from_base64_url("aGk_Pg") ?? Bytes.from_utf8("-")
    println("${padded.to_utf8()} ${unpadded.to_utf8()}")"#,
    );

    assert_eq!(output, "hi?> hi?>");
}

#[test]
fn text_base64_cannot_write_is_none() {
    let output = printed(
        r#"    println("${Bytes.from_base64("aGk_Pg") == None} ${Bytes.from_base64("a") == None} ${Bytes.from_base64("aGk=x") == None}")"#,
    );

    assert_eq!(output, "true true true");
}

#[test]
fn base32_in_both_alphabets_round_trips() {
    let output = printed(
        r#"    let data = Bytes.from_utf8("foobar")
    let std = data.to_base32()
    let hex = data.to_base32_hex(false)
    let back = Bytes.from_base32(std) ?? Bytes.from_utf8("-")
    let back_hex = Bytes.from_base32_hex(hex) ?? Bytes.from_utf8("-")
    println("${std} ${hex} ${back.to_utf8()} ${back_hex.to_utf8()} ${Bytes.from_base32("mzxw") == None}")"#,
    );

    assert_eq!(output, "MZXW6YTBOI====== CPNMUOJ1E8 foobar foobar true");
}

#[test]
fn hex_is_written_lowercase_and_read_in_either_case() {
    let output = printed(
        r#"    let back = Bytes.from_hex("C3A9") ?? Bytes.from_utf8("-")
    println("${Bytes.from_utf8("é").to_hex()} ${back.to_utf8()} ${Bytes.from_hex("abc") == None}")"#,
    );

    assert_eq!(output, "c3a9 é true");
}

#[test]
fn decoding_gives_an_optional_that_must_be_handled() {
    let errors = check_source("fn main() {\n    let data: Bytes = Bytes.from_hex(\"00\")\n}\n");

    assert!(!errors.is_empty());
}

#[test]
fn quoted_printable_escapes_what_is_not_printable_and_reads_it_back() {
    let output = printed(
        r#"    let body = Bytes.from_utf8("Grüße = hi ")
    let text = body.to_quoted_printable()
    let back = Bytes.from_quoted_printable(text) ?? Bytes.from_utf8("-")
    println("${text} ${back.to_utf8()}| ${Bytes.from_quoted_printable("a=4") == None}")"#,
    );

    assert_eq!(output, "Gr=C3=BC=C3=9Fe =3D hi=20 Grüße = hi | true");
}

#[test]
fn fixed_width_number_is_written_and_read_in_either_byte_order() {
    let output = printed(
        r#"    let big = Bytes.from_int(-2, 2)
    let little = Bytes.from_int(258, 4, true)
    println("${big.to_hex()} ${big.read_int(0, 2)} ${big.read_uint(0, 2)} ${little.to_hex()} ${little.read_uint(0, 4, true)} ${little.read_uint(2, 4)}")"#,
    );

    assert_eq!(output, "fffe Some(-2) Some(65534) 02010000 Some(258) None");
}

#[test]
fn varint_is_written_and_read_with_its_length() {
    let output = printed(
        r#"    println("${Bytes.from_uvarint(300).to_hex()} ${Bytes.from_uvarint(300).read_uvarint(0)} ${Bytes.from_varint(-3).read_varint(0)} ${(Bytes.from_hex("80") ?? Bytes.from_utf8("")).read_uvarint(0)}")"#,
    );

    assert_eq!(output, "ac02 Some((300, 2)) Some((-3, 1)) None");
}

#[test]
fn number_that_does_not_fit_its_size_is_a_runtime_error() {
    let output = printed("    println(Bytes.from_int(256, 1).to_hex())");

    assert!(
        output.contains("256 does not fit in 1 bytes; such a number is from -128 to 255"),
        "{output}"
    );
}

#[test]
fn size_other_than_1_2_4_or_8_is_a_compile_error() {
    let errors = check_source("fn main() {\n    let _ = Bytes.from_int(1, 3)\n}\n");

    assert!(
        errors.iter().any(|error| error
            .message
            .contains("takes a size of 1, 2, 4 or 8 bytes, found `3`")),
        "{errors:#?}"
    );
}

#[test]
fn bytes_are_joined_searched_and_cut_by_byte_positions() {
    let output = printed(
        r#"    let comma = Bytes.from_utf8(",")
    let data = Bytes.from_utf8("é,b") + comma + Bytes.from_utf8("c")
    let parts = data.split(comma)
    println("${data.index_of(comma)} ${data.last_index_of(comma)} ${data.slice(3).to_utf8()} ${parts.len()} ${data.starts_with(Bytes.from_utf8("é"))} ${data.ends_with(comma)} ${data.contains(Bytes.from_utf8("b,"))}")"#,
    );

    assert_eq!(output, "Some(2) Some(4) b,c 3 true false true");
}

#[test]
fn bytes_slice_ending_before_its_start_is_a_runtime_error() {
    let output = printed(
        r#"    let data = Bytes.from_utf8("abc")
    println("${data.slice(2, 1).len()}")"#,
    );

    assert!(
        output.contains("the end of a slice comes at or after its start"),
        "{output}"
    );
}
