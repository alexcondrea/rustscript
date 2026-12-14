//! Content types by file extension and back, and a `multipart/form-data`
//! body built from parts and read back as `rsc dev` reads an upload.

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/http::{{Request, Method, MultipartPart, Error}}\nuse std/text\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn content_type_is_found_by_the_extension_of_a_file_name() {
    let output = printed(
        r#"    println("${http::content_type_of("Report.PDF")} ${http::content_type_of("notes.unknown")}")"#,
    );

    assert_eq!(output, r#"Some("application/pdf") None"#);
}

#[test]
fn extension_is_found_by_a_content_type_with_its_parameters() {
    let output = printed(
        r#"    println("${http::extension_of("image/jpeg")} ${http::extension_of("text/html; charset=utf-8")} ${http::extension_of("x/y")}")"#,
    );

    assert_eq!(output, r#"Some("jpg") Some("html") None"#);
}

#[test]
fn built_multipart_body_is_read_back_part_by_part() {
    let output = printed(
        r#"    let (content_type, body) = http::build_multipart([
        MultipartPart { name: "title", data: Bytes.from_utf8("Hello") },
        MultipartPart { name: "file", filename: Some("a \"b\".txt"), data: Bytes.from_utf8("one\r\ntwo") },
    ])
    let req = Request { ...Request.get("/upload"), method: Method::Post, raw_body: body, headers: { "content-type": content_type } }
    for part in http::parse_multipart(req)? {
        println("${part.name} ${part.filename} ${part.data.to_utf8().quote()}")
    }"#,
    );

    assert_eq!(
        output,
        "title None \"Hello\"\nfile Some(\"a \\\"b\\\".txt\") \"one\\r\\ntwo\""
    );
}

#[test]
fn same_parts_give_the_same_multipart_body() {
    let output = printed(
        r#"    let parts = [MultipartPart { name: "a", data: Bytes.from_utf8("1") }]
    let (first, _) = http::build_multipart(parts)
    let (second, _) = http::build_multipart(parts)
    println("${first == second} ${first.starts_with("multipart/form-data; boundary=")}")"#,
    );

    assert_eq!(output, "true true");
}
