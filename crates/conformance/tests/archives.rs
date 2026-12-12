//! `std/archive`: bytes compressed and unpacked, files packed into zip and
//! tar archives and read back, and what is refused.

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/archive::{{Compression, Entry, Error, ErrorKind}}\n\nfn main() -> Result<(), Error> {{\n    let text = Bytes.from_utf8(\"hello hello hello hello\")\n    let entries = [Entry {{ name: \"a.txt\", data: text }}, Entry {{ name: \"docs/b.bin\", data: Bytes.from_int(7, 1) }}]\n{body}\n    Ok(())\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn each_compression_unpacks_to_what_it_packed() {
    let output = printed(
        r#"    let gz = archive::compress(text)
    let zlib = archive::compress(text, Compression::Zlib, 9)
    let raw = archive::compress(text, Compression::Deflate, 0)
    let back = archive::decompress(gz)? == text && archive::decompress(zlib, Compression::Zlib)? == text && archive::decompress(raw, Compression::Deflate)? == text
    println("${back} ${gz.slice(0, 2).to_hex()} ${raw.len() > text.len()}")"#,
    );

    assert_eq!(output, "true 1f8b true");
}

#[test]
fn bytes_of_another_format_are_invalid() {
    let output = printed(
        r#"    match archive::decompress(text) {
        Ok(_) => println("unpacked"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }"#,
    );

    assert_eq!(output, "true the bytes are not gzip data");
}

#[test]
fn unpacking_more_than_the_limit_is_invalid() {
    let output = printed(
        r#"    match archive::decompress(archive::compress(text), Compression::Gzip, 10) {
        Ok(_) => println("unpacked"),
        Err(e) => println(e.message),
    }"#,
    );

    assert_eq!(output, "the bytes unpack to more than 10 bytes");
}

#[test]
fn a_zip_archive_is_read_back_with_its_entries_in_order() {
    let output = printed(
        r#"    let zipped = archive::write_zip(entries)?
    let back = archive::read_zip(zipped)?
    println("${back.len()} ${back[0]?.name} ${back[1]?.name} ${back == entries} ${zipped == archive::write_zip(entries)?}")"#,
    );

    assert_eq!(output, r#"2 Some("a.txt") Some("docs/b.bin") true true"#);
}

#[test]
fn a_gzipped_tar_archive_is_read_back() {
    let output = printed(
        r#"    let packed = archive::compress(archive::write_tar(entries)?)
    let back = archive::read_tar(archive::decompress(packed)?)?
    println("${back == entries}")"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn an_entry_that_climbs_out_of_its_folder_is_refused() {
    let output = printed(
        r#"    match archive::write_zip([Entry { name: "../etc/passwd", data: text }]) {
        Ok(_) => println("written"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn bytes_that_are_no_archive_are_invalid() {
    let output = printed(
        r#"    match archive::read_zip(text) {
        Ok(_) => println("read"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn a_level_outside_zero_to_nine_is_a_compile_error() {
    let errors = rsc_conformance::check_source(
        "use std/archive::{Compression}\n\nfn main() {\n    println(\"${archive::compress(Bytes.from_utf8(\"a\"), Compression::Gzip, 10).len()}\")\n}\n",
    );

    assert!(
        errors
            .iter()
            .any(|e| e.message.contains("level")
                || e.help.as_deref().unwrap_or("").contains("level")),
        "{errors:?}"
    );
}

#[test]
fn a_cut_off_tar_archive_is_invalid() {
    let output = printed(
        r#"    let tarred = archive::write_tar(entries)?
    match archive::read_tar(tarred.slice(0, 600)) {
        Ok(_) => println("read"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#,
    );

    assert_eq!(output, "true");
}
