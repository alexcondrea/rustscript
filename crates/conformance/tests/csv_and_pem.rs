//! `std/encoding`: CSV tables and PEM blocks read from text and written
//! back.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/encoding::{{PemBlock, Error}}\nuse std/text\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn quoted_csv_field_holds_a_separator_a_quote_and_a_line_break() {
    let output = printed(
        r#"    let rows = encoding::parse_csv("name,note\r\nAda,\"says \"\"hi\"\", then\nleaves\"\n")?
    println("${rows}")"#,
    );

    assert_eq!(
        output,
        r#"[["name", "note"], ["Ada", "says \"hi\", then\nleaves"]]"#
    );
}

#[test]
fn csv_is_written_back_with_quotes_only_where_needed() {
    let output = printed(
        r#"    let text = encoding::build_csv([["name", "note"], ["Ada", "says \"hi\", then"]])
    println(text.quote())"#,
    );

    assert_eq!(output, r#""name,note\nAda,\"says \"\"hi\"\", then\"\n""#);
}

#[test]
fn csv_separator_is_a_parameter() {
    let output = printed(
        r#"    let rows = encoding::parse_csv("a;b,c\n1;2\n", ";")?
    println("${rows} ${encoding::build_csv(rows, ";").quote()}")"#,
    );

    assert_eq!(output, r#"[["a", "b,c"], ["1", "2"]] "a;b,c\n1;2\n""#);
}

#[test]
fn csv_row_with_another_number_of_fields_is_invalid() {
    let output = printed(r#"    let _ = encoding::parse_csv("a,b\nc\n")?"#);

    assert_eq!(
        output,
        "error: line 2 has 1 fields and the first row 2; every row has as many ErrorKind::Invalid"
    );
}

#[test]
fn csv_separator_of_two_characters_is_a_compile_error() {
    let errors = check_source(
        "use std/encoding\n\nfn main() {\n    let _ = encoding::build_csv([[\"a\"]], \"ab\")\n}\n",
    );

    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("requires `separator.len() == 1")),
        "{errors:#?}"
    );
}

#[test]
fn pem_block_is_written_and_read_back_from_text_around_it() {
    let output = printed(
        r#"    let pem = encoding::build_pem([PemBlock { label: "TEST", headers: { "Proc-Type": "4,ENCRYPTED" }, data: Bytes.from_utf8("hello world") }])
    let blocks = encoding::parse_pem("intro\n${pem}outro\n")?
    for block in blocks {
        println("${pem.quote()} ${block.label} ${block.headers} ${block.data.to_utf8()}")
    }"#,
    );

    assert_eq!(
        output,
        r#""-----BEGIN TEST-----\nProc-Type: 4,ENCRYPTED\n\naGVsbG8gd29ybGQ=\n-----END TEST-----\n" TEST {"Proc-Type": "4,ENCRYPTED"} hello world"#
    );
}

#[test]
fn pem_block_without_its_end_line_is_invalid() {
    let output = printed(r#"    let _ = encoding::parse_pem("-----BEGIN KEY-----\nAAAA\n")?"#);

    assert_eq!(
        output,
        "error: the block `KEY` has no `-----END KEY-----` line ErrorKind::Invalid"
    );
}

#[test]
fn a_table_is_written_in_aligned_columns() {
    let output = printed(
        r#"    let rows = [["name", "qty", "note"], ["Äpfel", "12", "fresh"], ["Kiwi", "3"]]
    println(encoding::build_table(rows).quote())
    println(encoding::build_table(rows, 1, [1]).quote())"#,
    );

    assert_eq!(
        output,
        "\"name   qty  note\\nÄpfel  12   fresh\\nKiwi   3\\n\"\n\"name  qty note\\nÄpfel  12 fresh\\nKiwi    3\\n\""
    );
}

#[test]
fn a_negative_gap_is_an_error() {
    let output = printed(r#"    println(encoding::build_table([["a"]], -1))"#);

    assert!(output.contains("requires `gap >= 0`"), "{output}");
}
