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
        get(_url, _headers, _timeout_ms) => Ok(http::text("mocked"))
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

#[test]
fn header_set_on_a_request_is_read_by_its_lowercase_name() {
    let source = r#"
use std/http::{Request}

pub fn main() {
    let req = Request.get("/x").with_header("Authorization", "Bearer t")
    println(req.headers["authorization"] ?? "<missing>")
}
"#;

    assert_eq!(run_source(source), Ok("Bearer t".into()));
}

#[test]
fn path_segment_of_a_test_request_is_percent_decoded() {
    let source = r#"
use std/http::{Request}

pub fn main() {
    println("${Request.get("/items/a%20b+c%2Fd%26e?x=1").segments}")
}
"#;

    assert_eq!(run_source(source), Ok(r#"["items", "a b+c/d&e"]"#.into()));
}

#[test]
fn response_literal_with_a_status_outside_the_http_range_is_a_runtime_error() {
    let source = r#"
use std/http::{Response}

pub fn main() {
    let r = Response { status: 999, body: "x" }
    println("${r.status}")
}
"#;

    assert_eq!(
        run_source(source),
        Err("999 is not an HTTP status; use one from 100 to 599, such as 200, 404 or 500".into())
    );
}

#[test]
fn response_rebuilt_with_a_status_outside_the_http_range_is_a_runtime_error() {
    let source = r#"
use std/http::{Response}

fn with_status(code: Int) -> Response {
    let base = Response { body: "x" }
    Response { ...base, status: code }
}

pub fn main() {
    println("${with_status(1000).status}")
}
"#;

    assert_eq!(
        run_source(source),
        Err("1000 is not an HTTP status; use one from 100 to 599, such as 200, 404 or 500".into())
    );
}

#[test]
fn status_outside_the_http_range_is_a_runtime_error() {
    let source = r#"
use std/http

pub fn main() {
    println("${http::text("x", 42).status}")
}
"#;

    assert_eq!(
        run_source(source),
        Err("`http::text`: 42 is not an HTTP status; use one from 100 to 599, such as 200, 404 or 500".into())
    );
}

#[test]
fn timeout_that_is_not_positive_is_refused() {
    let source = r#"
use std/http::{Http, Response, Error}

fn fetch() -> Result<Response, Error> !Http {
    Http.get("http://127.0.0.1:9/", {}, 0)
}

test "refused" {
    let answer = mock Http { get(_u, _h, _t) => Ok(http::text("x")) } in { fetch() }
    println("${answer}")
}
"#;

    assert_eq!(
        run_test_source(source),
        Err("`Http.get` requires `timeout_ms > 0`".into())
    );
}

/// What a test prints that calls `call` inside `mock Http { arms }`.
fn under_mock(arms: &str, call: &str) -> Result<String, String> {
    run_test_source(&format!(
        r#"
use std/http::{{Http, ClientRequest, Method, Response, Error}}
use std/json::{{Patch}}

pub struct Change {{ pub title: Patch<String> }}
pub struct Saved {{ pub id: Int }}

test "mocked" {{
    let answer = mock Http {{ {arms} }} in {{ {call} }}
    println("${{answer}}")
}}
"#
    ))
}

#[test]
fn put_json_timeout_that_is_not_positive_is_refused() {
    assert_eq!(
        under_mock(
            "put_json(_u, _b, _h, _t) => Ok(Saved { id: 1 })",
            r#"Http.put_json<Change, Saved>("http://x/", Change { title: Patch::Absent }, {}, 0)"#
        ),
        Err("`Http.put_json` requires `timeout_ms > 0`".into())
    );
}

#[test]
fn patch_json_timeout_that_is_not_positive_is_refused() {
    assert_eq!(
        under_mock(
            "patch_json(_u, _b, _h, _t) => Ok(Saved { id: 1 })",
            r#"Http.patch_json<Change, Saved>("http://x/", Change { title: Patch::Absent }, {}, -1)"#
        ),
        Err("`Http.patch_json` requires `timeout_ms > 0`".into())
    );
}

#[test]
fn delete_timeout_that_is_not_positive_is_refused() {
    assert_eq!(
        under_mock(
            r#"delete(_u, _h, _t) => Ok(http::text("x"))"#,
            r#"Http.delete("http://x/", {}, 0)"#
        ),
        Err("`Http.delete` requires `timeout_ms > 0`".into())
    );
}

#[test]
fn put_json_is_answered_by_its_mock_arm() {
    assert_eq!(
        under_mock(
            r#"put_json(url, _b, _h, _t) => Ok(Saved { id: url.len() })"#,
            r#"Http.put_json<Change, Saved>("http://x/", Change { title: Patch::Set("t") })"#
        ),
        Ok("Ok(Saved { id: 9 })".into())
    );
}

#[test]
fn patch_json_is_answered_by_its_mock_arm() {
    assert_eq!(
        under_mock(
            "patch_json(_u, _b, _h, _t) => Ok(Saved { id: 2 })",
            r#"Http.patch_json<Change, Saved>("http://x/", Change { title: Patch::Null })"#
        ),
        Ok("Ok(Saved { id: 2 })".into())
    );
}

#[test]
fn delete_is_answered_by_its_mock_arm() {
    assert_eq!(
        under_mock(
            r#"delete(_u, _h, _t) => Ok(http::text("", 204))"#,
            r#"match Http.delete("http://x/items/1") { Ok(res) => res.status, Err(_) => 0 }"#
        ),
        Ok("204".into())
    );
}

#[test]
fn put_json_left_out_of_a_mock_of_http_fails_the_test() {
    assert_eq!(
        under_mock(
            r#"get(_u, _h, _t) => Ok(http::text("x"))"#,
            r#"Http.put_json<Change, Saved>("http://x/", Change { title: Patch::Absent })"#
        ),
        Err("`Http.put_json` is not mocked in this `mock Http`; add an arm `put_json(...) => ...` to it".into())
    );
}

#[test]
fn delete_left_out_of_a_mock_of_http_fails_the_test() {
    assert_eq!(
        under_mock(
            r#"get(_u, _h, _t) => Ok(http::text("x"))"#,
            r#"Http.delete("http://x/")"#
        ),
        Err("`Http.delete` is not mocked in this `mock Http`; add an arm `delete(...) => ...` to it".into())
    );
}

#[test]
fn send_is_answered_by_its_mock_arm() {
    assert_eq!(
        under_mock(
            r#"send(request) => Ok(http::text("${request.method} ${request.url} ${request.body.len()}"))"#,
            r#"match Http.send(ClientRequest { method: Method::Options, url: "http://x/", body: Bytes.from_utf8("abc") }) { Ok(res) => res.body, Err(e) => e.message }"#
        ),
        Ok("Method::Options http://x/ 3".into())
    );
}

#[test]
fn send_with_trace_under_a_mock_has_the_timings_the_mock_gives() {
    let source = r#"
use std/http::{Http, ClientRequest, Response, Timings}

fn timed(url: String) -> String !Http {
    match Http.send(ClientRequest { url: url, trace: true }) {
        Ok(res) => match res.timings {
            Some(t) => "${t.total_ms} ${t.tls_ms ?? -1.0}",
            None => "untimed",
        },
        Err(e) => e.message,
    }
}

test "a mock answers with or without timings" {
    let plain = mock Http { send(_request) => Ok(Response {}) } in { timed("http://x/") }
    let given = mock Http {
        send(request) => Ok(Response { timings: if request.trace { Some(Timings { dns_ms: 1.0, connect_ms: None, tls_ms: None, headers_ms: 2.0, total_ms: 3.5 }) } else { None } })
    } in { timed("http://x/") }
    println("${plain} | ${given}")
}
"#;

    assert_eq!(run_test_source(source), Ok("untimed | 3.5 -1".into()));
}

#[test]
fn send_with_redirects_below_zero_is_refused() {
    assert_eq!(
        under_mock(
            r#"send(_request) => Ok(http::text("x"))"#,
            r#"Http.send(ClientRequest { url: "http://x/", redirects: -1 })"#
        ),
        Err("`Http.send` requires `request.redirects >= 0`".into())
    );
}

#[test]
fn send_with_a_root_certificate_that_is_no_pem_is_invalid() {
    let source = r#"
use std/http::{Http, ClientRequest, Tls, Error, ErrorKind}

fn main() !Http {
    match Http.send(ClientRequest { url: "https://127.0.0.1:9/", tls: Tls { root_certificates: "not a certificate" } }) {
        Ok(_) => println("sent"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }
}
"#;

    assert_eq!(
        rsc_conformance::run_source(source),
        Ok(
            "true `root_certificates` holds no PEM certificate (`-----BEGIN CERTIFICATE-----`)"
                .into()
        )
    );
}

#[test]
fn send_with_a_client_certificate_but_no_key_is_invalid() {
    let source = r#"
use std/http::{Http, ClientRequest, Tls, Error, ErrorKind}

fn main() !Http {
    match Http.send(ClientRequest { url: "https://127.0.0.1:9/", tls: Tls { client_certificate: "x" } }) {
        Ok(_) => println("sent"),
        Err(e) => println("${e.kind == ErrorKind::Invalid} ${e.message}"),
    }
}
"#;

    assert_eq!(
        rsc_conformance::run_source(source),
        Ok("true `client_certificate` and `client_key` are given together or not at all".into())
    );
}

#[test]
fn forward_puts_the_path_below_the_base_url_and_keeps_end_to_end_headers() {
    assert_eq!(
        run_source(
            r#"
use std/http::{Request, Method}

pub fn main() {
    let req = Request.post("/items?q=a+b&q=c", "hi").with_header("host", "proxy.test").with_header("x-a", "1").with_header("connection", "keep-alive")
    let sent = http::forward(req, "http://api:8080/v1/")
    println("${sent.method == Method::Post} ${sent.url} ${sent.headers} ${sent.body.to_utf8()} ${sent.redirects}")
}
"#
        ),
        Ok(r#"true http://api:8080/v1/items?q=a+b&q=c {"x-a": "1", "x-forwarded-host": "proxy.test", "x-forwarded-proto": "http"} hi 0"#.into())
    );
}

#[test]
fn forward_tells_the_next_server_who_asked() {
    assert_eq!(
        run_source(
            r#"
use std/http::{Request}

pub fn main() {
    let req = Request { ...Request.get("/a").with_header("host", "shop.test").with_header("x-forwarded-for", "203.0.113.9"), remote_addr: "10.0.0.7:51000", secure: true }
    let sent = http::forward(req, "http://api:8080")
    println("${sent.headers["x-forwarded-for"] ?? "-"} | ${sent.headers["x-forwarded-host"] ?? "-"} | ${sent.headers["x-forwarded-proto"] ?? "-"}")
}
"#
        ),
        Ok("203.0.113.9, 10.0.0.7 | shop.test | https".into())
    );
}

#[test]
fn dump_request_writes_the_wire_text_with_the_host_first() {
    assert_eq!(
        run_source(
            r#"
use std/http::{Request}
use std/text

pub fn main() {
    let req = Request.post("/items?q=a+b", "hi").with_header("x-a", "1").with_header("host", "shop.test")
    print(http::dump_request(req).replace("\r\n", "|"))
}
"#
        ),
        Ok("POST /items?q=a+b HTTP/1.1|host: shop.test|x-a: 1||hi".into())
    );
}

#[test]
fn dump_client_request_writes_the_headers_the_client_adds() {
    assert_eq!(
        run_source(
            r#"
use std/http::{ClientRequest, Method}
use std/text

pub fn main() {
    let req = ClientRequest { method: Method::Post, url: "http://api.test:8080/items?q=1", body: Bytes.from_utf8("hi"), headers: { "x-a": "1" } }
    print(http::dump_client_request(req).replace("\r\n", "|"))
}
"#
        ),
        Ok(format!(
            "POST /items?q=1 HTTP/1.1|content-length: 2|user-agent: rsc/{}|accept: */*|host: api.test:8080|x-a: 1|accept-encoding: gzip||hi",
            env!("CARGO_PKG_VERSION")
        ))
    );
}

#[test]
fn dump_client_request_keeps_the_headers_the_request_sets() {
    assert_eq!(
        run_source(
            r#"
use std/http::{ClientRequest}
use std/text

pub fn main() {
    let req = ClientRequest { url: "https://api.test/", headers: { "host": "other.test", "user-agent": "me", "accept": "text/plain", "accept-encoding": "identity" } }
    print(http::dump_client_request(req).replace("\r\n", "|"))
}
"#
        ),
        Ok("GET / HTTP/1.1|host: other.test|user-agent: me|accept: text/plain|accept-encoding: identity||".into())
    );
}

#[test]
fn dump_response_writes_one_line_per_cookie_and_the_length() {
    assert_eq!(
        run_source(
            r#"
use std/http::{Response}
use std/text

pub fn main() {
    let res = http::text("ok", 404).with_header("set-cookie", "a=1").with_header("set-cookie", "b=2")
    print(http::dump_response(res).replace("\r\n", "|"))
}
"#
        ),
        Ok("HTTP/1.1 404 Not Found|content-type: text/plain; charset=utf-8|set-cookie: a=1|set-cookie: b=2|content-length: 2||ok".into())
    );
}

#[test]
fn proxy_under_a_mock_answers_with_the_whole_body_the_mock_gives() {
    assert_eq!(
        run_test_source(
            r#"
use std/http::{Http, Request, Response}

test "proxied" {
    let answer = mock Http {
        proxy(req, base_url) => http::text("${base_url}${req.path}", 201)
    } in {
        Http.proxy(Request.get("/items"), "http://api")
    }
    println("${answer.status} ${answer.body}")
}
"#
        ),
        Ok("201 http://api/items".into())
    );
}

#[test]
fn mocked_http_server_hands_the_mock_the_handler_and_the_server() {
    let source = r#"
use std/http::{Http, HttpServer, Method, Request, Response, Error}

fn routes(req: Request) -> Result<Response, Error> {
    match (req.method, req.segments) {
        (Method::Get, ["hi"]) => Ok(http::text("hello")),
        _ => Ok(http::not_found()),
    }
}

pub fn main() -> Result<(), Error> !Http {
    Http.serve(routes, HttpServer { address: "0.0.0.0:8080" })
}

test "serves" {
    let got = mock Http {
        serve(handle, server) => match handle(Request.get("/hi")) {
            Ok(res) => Err(Error { message: "${server.address} ${res.status} ${res.body}" }),
            Err(e) => Err(e),
        },
    } in {
        main()
    }
    println("${got}")
}
"#;

    assert_eq!(
        run_test_source(source),
        Ok("Err(Error { message: \"0.0.0.0:8080 200 hello\", kind: ErrorKind::Internal, cause: None })".into())
    );
}

#[test]
fn routes_stays_a_function_a_test_calls() {
    let source = r#"
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> {
    Ok(http::text(req.path))
}

pub fn main() -> Result<(), Error> !Http {
    Http.serve(routes)
}

test "routes" {
    match routes(Request.get("/a")) {
        Ok(res) => println(res.body),
        Err(e) => println(e.message),
    }
}
"#;

    assert_eq!(run_test_source(source), Ok("/a".into()));
}
