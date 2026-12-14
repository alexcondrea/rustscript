//! `std/url`: a URL taken apart and put back together, query strings with
//! every value of a repeated key, and escapes for query values and path
//! segments.

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/url::{{Url, Error}}\nuse std/http::{{Request}}\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn url_is_taken_apart_with_every_query_value() {
    let output = printed(
        r#"    let u = url::parse("https://me@example.com:8443/a%20b?tag=a&tag=b#top")?
    println("${u.scheme} ${u.user} ${u.host} ${u.port} ${u.path} ${u.query} ${u.fragment}")"#,
    );

    assert_eq!(
        output,
        r#"https me example.com Some(8443) /a%20b {"tag": ["a", "b"]} top"#
    );
}

#[test]
fn parsed_url_is_built_back_as_it_was_written() {
    let output = printed(
        r#"    println(url::build(url::parse("https://me@example.com:8443/a%20b?tag=a&tag=b&q=x+y#top")?))"#,
    );

    assert_eq!(
        output,
        "https://me@example.com:8443/a%20b?tag=a&tag=b&q=x+y#top"
    );
}

#[test]
fn url_built_from_parts_escapes_what_it_cannot_hold() {
    let output = printed(
        r#"    println(url::build(Url { scheme: "https", host: "example.com", path: "/a b", query: { "q": ["1 2", "&"] } }))"#,
    );

    assert_eq!(output, "https://example.com/a%20b?q=1+2&q=%26");
}

#[test]
fn reference_without_a_scheme_has_only_a_path_and_a_query() {
    let output = printed(
        r#"    let u = url::parse("/items?page=2")?
    println("[${u.scheme}] [${u.host}] ${u.path} ${u.query}")"#,
    );

    assert_eq!(output, r#"[] [] /items {"page": ["2"]}"#);
}

#[test]
fn port_outside_the_range_is_an_invalid_url() {
    let output = printed(r#"    let _ = url::parse("http://example.com:99999/")?"#);

    assert_eq!(
        output,
        r#"error: "http://example.com:99999/" has the port `99999`; a port is a number from 0 to 65535 ErrorKind::Invalid"#
    );
}

#[test]
fn query_is_parsed_and_built_with_every_value() {
    let output = printed(
        r#"    let query = url::parse_query("tag=a&tag=b%20c&flag")
    println("${query} ${url::build_query(query)}")"#,
    );

    assert_eq!(
        output,
        r#"{"tag": ["a", "b c"], "flag": [""]} tag=a&tag=b+c&flag="#
    );
}

#[test]
fn query_value_and_path_segment_are_escaped_differently() {
    let output = printed(
        r#"    println("${url::escape("a b/&")} ${url::escape_path("a b/&")} ${url::unescape("a+b%2F")?} ${url::unescape_path("a+b%20")?}")"#,
    );

    assert_eq!(output, "a+b%2F%26 a%20b%2F& a b/ a+b ");
}

#[test]
fn malformed_escape_is_an_invalid_text() {
    let output = printed(r#"    let _ = url::unescape("100%")?"#);

    assert_eq!(
        output,
        "error: `%` is not an escape: `%` is followed by two hex digits, as in `%20` ErrorKind::Invalid"
    );
}

#[test]
fn test_request_keeps_every_value_of_a_repeated_query_key() {
    let output = printed(
        r#"    let req = Request.get("/items?tag=a&tag=b")
    println("${req.query} ${req.query_all}")"#,
    );

    assert_eq!(output, r#"{"tag": "b"} {"tag": ["a", "b"]}"#);
}

#[test]
fn url_with_an_empty_host_or_a_question_mark_in_its_fragment_is_built_back() {
    let output = printed(
        r#"    println("${url::build(url::parse("file:///etc/hosts")?)} ${url::build(url::parse("http://a/caf%E9#x?y")?)}")"#,
    );

    assert_eq!(output, "file:///etc/hosts http://a/caf%E9#x?y");
}

#[test]
fn parameter_named_url_is_a_text_next_to_the_module() {
    let output = printed(
        r#"    let url = "https://example.com/a"
    let parsed = url::parse(url)?
    println("${parsed.host} ${url.len()}")"#,
    );

    assert_eq!(output, "example.com 21");
}
