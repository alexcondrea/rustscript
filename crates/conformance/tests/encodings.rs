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
