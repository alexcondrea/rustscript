//! What a route sees of a request.

use rsc_conformance::{run_source, run_test_source};

fn query_of(url: &str, key: &str) -> Result<String, String> {
    run_source(&format!(
        r#"
use std/http::{{Request}}

pub fn main() {{
    let req = Request.get("{url}")
    println(req.query["{key}"] ?? "<missing>")
}}
"#
    ))
}

#[test]
fn percent_encoded_query_value_is_decoded() {
    assert_eq!(
        query_of("/x?filter[label]=Sci%20ence", "filter[label]"),
        Ok("Sci ence".into())
    );
}

#[test]
fn plus_in_a_query_value_is_a_space() {
    assert_eq!(query_of("/x?q=a+b", "q"), Ok("a b".into()));
}

#[test]
fn percent_encoded_query_key_is_decoded() {
    assert_eq!(
        query_of("/x?filter%5Blabel%5D=x", "filter[label]"),
        Ok("x".into())
    );
}

#[test]
fn percent_encoded_utf8_is_decoded() {
    assert_eq!(query_of("/x?name=caf%C3%A9", "name"), Ok("café".into()));
}

#[test]
fn malformed_percent_escape_is_kept_as_written() {
    assert_eq!(query_of("/x?q=100%zz%", "q"), Ok("100%zz%".into()));
}

#[test]
fn equals_sign_inside_a_query_value_is_kept() {
    assert_eq!(query_of("/x?expr=a=b", "expr"), Ok("a=b".into()));
}

#[test]
fn decoded_query_works_inside_a_mock_of_http() {
    let output = run_test_source(
        r#"
use std/http::{Http, Request, Response, Error}

test "decoded query" {
    let found = mock Http {
        get(_url, _headers) => Ok(http::text("mocked"))
    } in {
        Request.get("/x?q=a+b").query["q"] ?? "<missing>"
    }
    println(found)
}
"#,
    );

    assert_eq!(output, Ok("a b".into()));
}

#[test]
fn percent_followed_by_a_sign_is_kept_as_written() {
    assert_eq!(query_of("/x?q=%+1", "q"), Ok("% 1".into()));
}

#[test]
fn rendered_html_can_be_searched_as_text() {
    let output = run_source(
        r#"use std/text


pub fn Credits(n: Int) -> Html {
    <p>"${n} credits"</p>
}

pub fn main() {
    println("${Credits(6).render().contains("6 credits")}")
}
"#,
    );

    assert_eq!(output, Ok("true".into()));
}
