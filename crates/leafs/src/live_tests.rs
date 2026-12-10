//! The HTTP client and server against a real socket on this machine: what a
//! request looks like inside `routes`, what goes out for what `routes`
//! answers, and how the client methods of `Http` meet a server.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;

use rsc_ir::lower_module;
use rsc_parser::parse_source;
use rsc_typeck::check_module;
use rsc_vm::{CompiledProgram, Vm, compile_program};

use crate::{
    SqlState, attach_std_leafs, parse_std_preamble, preamble_for_imports, resolve_std_calls,
    serve_http_on,
};

fn compile(src: &str) -> Arc<CompiledProgram> {
    let (mut user_mod, parse_errors) = parse_source(0, src);
    assert!(parse_errors.is_empty(), "{parse_errors:#?}");
    let call_errors = resolve_std_calls(&mut user_mod, &|_| false);
    assert!(call_errors.is_empty(), "{call_errors:#?}");
    let preamble = preamble_for_imports(&user_mod);
    let (mut module, preamble_errors) = parse_std_preamble(1, &preamble);
    assert!(preamble_errors.is_empty(), "{preamble_errors:#?}");
    module.items.extend(user_mod.items);
    let (env, type_errors) = check_module(&module);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    Arc::new(compile_program(&lower_module(&module, &env)))
}

fn new_vm(program: &Arc<CompiledProgram>) -> Result<Vm, String> {
    let mut vm = Vm::from_arc(Arc::clone(program));
    attach_std_leafs(&mut vm, SqlState::in_memory()?);
    Ok(vm)
}

/// Serves `routes` of `src` on a free port of this machine; the address.
async fn serve(src: &str) -> String {
    let program = compile(src);
    let make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync> =
        Arc::new(move || new_vm(&program));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { serve_http_on(listener, None, make_vm).await });
    addr
}

/// What `main()` of `src` prints, with `ADDR` in it replaced by `addr`.
async fn client(src: &str, addr: &str) -> String {
    let src = src.replace("ADDR", addr);
    tokio::task::spawn_blocking(move || {
        let mut vm = new_vm(&compile(&src)).unwrap();
        match vm.call_named("main", &[]) {
            Ok(_) => vm.stdout.join("\n"),
            Err(error) => format!("runtime error: {error}"),
        }
    })
    .await
    .unwrap()
}

/// The raw answer to `request`, written as it is to the server at `addr`.
async fn raw(addr: &str, request: &str) -> String {
    let addr = addr.to_string();
    let request = request.to_string();
    tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(&addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    })
    .await
    .unwrap()
}

async fn get(addr: &str, path: &str) -> String {
    raw(
        addr,
        &format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"),
    )
    .await
}

const ROUTES: &str = r#"
use std/http::{Method, Request, Response, SseEvent, Error, ErrorKind}
use std/json

pub struct In { pub a: String }

fn tick(t: Int) -> SseEvent? {
    if t >= 1 { return None }
    Some(SseEvent { event: "tick", data: "n${t}" })
}

pub fn routes(req: Request) -> Result<Response, Error> {
    match (req.method, req.segments) {
        (Method::Post, ["echo"]) => match json::decode<In>(req.body) {
            Ok(input) => Ok(http::json({ "got": input.a, "token": req.headers["x-token"] ?? "-" }, 201)),
            Err(error) => Ok(http::bad_request(error.message)),
        },
        (Method::Post, ["refuse"]) => Ok(http::json({ "error": "invalid" }, 422)),
        (Method::Put, ["seen"]) => Ok(http::json({ "method": "PUT", "body": req.body })),
        (Method::Patch, ["seen"]) => Ok(http::json({ "method": "PATCH", "body": req.body })),
        (Method::Put, ["refuse"]) => Ok(http::json({ "error": "invalid" }, 422)),
        (Method::Patch, ["refuse"]) => Ok(http::json({ "error": "invalid" }, 409)),
        (Method::Put, ["empty"]) => Ok(http::text("", 204)),
        (Method::Patch, ["empty"]) => Ok(http::text("", 204)),
        (Method::Post, ["empty"]) => Ok(http::text("", 204)),
        (Method::Post, ["degree"]) => Ok(http::text("{\"id\":1,\"status\":\"Active\"}", 201)),
        (Method::Delete, ["items", "gone"]) => Ok(http::not_found()),
        (Method::Delete, ["items", name]) => Ok(http::text("deleted ${name}")),
        (Method::Get, ["status42"]) => Ok(http::text("x", 42)),
        (Method::Get, ["status-literal"]) => Ok(Response { status: 1000 }),
        (Method::Get, ["bad-header"]) => Ok(http::text("x").with_header("bad header", "v")),
        (Method::Get, ["err"]) => Err(Error { message: "db password=secret failed" }),
        (Method::Post, ["degrees"]) => {
            let input = json::decode<In>(req.body)?
            Ok(http::json({ "got": input.a }, 201))
        }
        (Method::Get, ["degrees", id]) => Err(Error { message: "degree ${id} not found", kind: ErrorKind::NotFound }),
        (Method::Put, ["degrees", id]) => Err(Error { message: "degree ${id} exists", kind: ErrorKind::Conflict }),
        (Method::Get, ["crash"]) => {
            let zero = req.segments.len() - 1
            Ok(http::text("${10 / zero}"))
        }
        (Method::Get, ["headers"]) => Ok(http::text("${req.headers["x-a"] ?? "-"} ${req.headers["cookie"] ?? "-"}")),
        (Method::Get, ["items", name]) => Ok(http::text("[${name}]")),
        (Method::Get, ["tags"]) => Ok(http::text("${req.query["tag"] ?? "-"} ${req.query_all["tag"] ?? []}")),
        (Method::Get, ["login"]) => Ok(http::text("in").with_header("Set-Cookie", "a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT").with_header("set-cookie", "b=2").with_header("vary", "accept")),
        (Method::Get, ["stream"]) => Ok(http::sse_stream(tick).with_header("x-a", "1")),
        (Method::Get, ["stream-copy"]) => {
            let res = http::sse_stream(tick)
            Ok(Response { ...res, status: 201 })
        }
        (Method::Get, ["forged"]) => Ok(http::sse([SseEvent { event: "a\ndata: forged", data: "real" }])),
        (Method::Get, _) => Ok(http::text("GET ran for ${req.path}")),
        _ => Ok(http::not_found()),
    }
}
"#;

const POST_JSON: &str = r#"
use std/http::{Http, Error}

pub struct In { pub a: String }
pub struct Got { pub got: String, pub token: String }

pub fn main() !Http {
    println("${Http.post_json<In, Got>("http://ADDR/echo", In { a: "b" }, { "x-token": "t1" })}")
}
"#;

#[tokio::test]
async fn post_json_decodes_the_answer_into_its_second_type_argument() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(POST_JSON, &addr).await,
        r#"Ok(Got { got: "b", token: "t1" })"#
    );
}

#[tokio::test]
async fn post_json_error_for_a_status_outside_2xx_has_the_status_and_the_body() {
    let addr = serve(ROUTES).await;
    let src = r#"
use std/http::{Http, Error}
pub struct In { pub a: String }
pub struct Got { pub got: String }
pub fn main() !Http {
    match Http.post_json<In, Got>("http://ADDR/refuse", In { a: "b" }) {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(client(src, &addr).await, r#"HTTP 422: {"error":"invalid"}"#);
}

#[tokio::test]
async fn post_json_error_for_an_answer_of_another_shape_names_the_field() {
    let addr = serve(ROUTES).await;
    let src = r#"
use std/http::{Http, Error}
pub struct In { pub a: String }
pub struct Got { pub got: String, pub token: Int }
pub fn main() !Http {
    match Http.post_json<In, Got>("http://ADDR/echo", In { a: "b" }, { "x-token": "t1" }) {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(
        client(src, &addr).await,
        r#"field `token`: expected Int, got "t1""#
    );
}

/// What `main` prints for a `put_json` or `patch_json` of `In { a: "b" }`
/// to `path`, decoded into `Seen`.
fn sent_json(method: &str, path: &str) -> String {
    format!(
        r#"
use std/http::{{Http, Error}}
pub struct In {{ pub a: String }}
pub struct Seen {{ pub method: String, pub body: String }}
pub fn main() !Http {{
    match Http.{method}<In, Seen>("http://ADDR{path}", In {{ a: "b" }}) {{
        Ok(seen) => println("${{seen.method}} ${{seen.body}}"),
        Err(error) => println(error.message),
    }}
}}
"#
    )
}

#[tokio::test]
async fn put_json_sends_a_put_with_the_json_body_and_decodes_the_answer() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(&sent_json("put_json", "/seen"), &addr).await,
        r#"PUT {"a":"b"}"#
    );
}

#[tokio::test]
async fn patch_json_sends_a_patch_with_the_json_body_and_decodes_the_answer() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(&sent_json("patch_json", "/seen"), &addr).await,
        r#"PATCH {"a":"b"}"#
    );
}

#[tokio::test]
async fn put_json_error_for_a_status_outside_2xx_has_the_status_and_the_body() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(&sent_json("put_json", "/refuse"), &addr).await,
        r#"HTTP 422: {"error":"invalid"}"#
    );
}

#[tokio::test]
async fn patch_json_error_for_a_status_outside_2xx_has_the_status_and_the_body() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(&sent_json("patch_json", "/refuse"), &addr).await,
        r#"HTTP 409: {"error":"invalid"}"#
    );
}

#[tokio::test]
async fn patch_json_leaves_an_absent_patch_field_out_of_the_body() {
    let addr = serve(ROUTES).await;
    let src = r#"
use std/http::{Http, Error}
use std/json::{Patch}
pub struct Change { pub title: Patch<String>, pub note: Patch<String>, pub code: Patch<String> }
pub struct Seen { pub method: String, pub body: String }
pub fn main() !Http {
    let change = Change { title: Patch::Set("x"), note: Patch::Absent, code: Patch::Null }
    match Http.patch_json<Change, Seen>("http://ADDR/seen", change) {
        Ok(seen) => println("${seen.method} ${seen.body}"),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(
        client(src, &addr).await,
        r#"PATCH {"title":"x","code":null}"#
    );
}

/// What `main` prints for a `method` to `/empty`, a `204` without a body,
/// whose answer is decoded into `R`.
fn empty_answer(method: &str, answer_type: &str) -> String {
    format!(
        r#"
use std/http::{{Http, Error}}
pub struct In {{ pub a: String }}
pub struct Seen {{ pub method: String }}
pub fn main() !Http {{
    match Http.{method}<In, {answer_type}>("http://ADDR/empty", In {{ a: "b" }}) {{
        Ok(answer) => println("Ok(${{answer}})"),
        Err(error) => println(error.message),
    }}
}}
"#
    )
}

#[tokio::test]
async fn put_json_with_an_empty_answer_decodes_into_unit() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(&empty_answer("put_json", "()"), &addr).await,
        "Ok(())"
    );
}

#[tokio::test]
async fn patch_json_with_an_empty_answer_decodes_into_unit() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(&empty_answer("patch_json", "()"), &addr).await,
        "Ok(())"
    );
}

#[tokio::test]
async fn post_json_with_an_empty_answer_decodes_into_unit() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        client(&empty_answer("post_json", "()"), &addr).await,
        "Ok(())"
    );
}

#[tokio::test]
async fn put_json_with_an_answer_type_inferred_as_unit_reads_an_empty_answer() {
    let addr = serve(ROUTES).await;
    let src = r#"
use std/http::{Http, Error}
pub struct In { pub a: String }
fn save(body: In) -> Result<(), Error> !Http {
    Http.put_json("http://ADDR/empty", body)
}
pub fn main() !Http {
    println("${save(In { a: "b" })}")
}
"#;

    assert_eq!(client(src, &addr).await, "Ok(())");
}

#[tokio::test]
async fn post_json_with_an_answer_type_inferred_from_a_let_decodes_an_enum_field() {
    let addr = serve(ROUTES).await;
    let src = r#"
use std/http::{Http, Error}
pub struct In { pub a: String }
pub enum Status { Draft, Active }
pub struct Degree { pub id: Int, pub status: Status }
fn create() -> Result<String, Error> !Http {
    let degree: Degree = Http.post_json("http://ADDR/degree", In { a: "b" })?
    Ok("${degree.id} ${degree.status}")
}
pub fn main() !Http {
    println("${create()}")
}
"#;

    assert_eq!(client(src, &addr).await, r#"Ok("1 Status::Active")"#);
}

#[tokio::test]
async fn put_json_with_an_empty_answer_is_an_error_for_a_struct() {
    let addr = serve(ROUTES).await;

    assert!(
        client(&empty_answer("put_json", "Seen"), &addr)
            .await
            .starts_with("invalid JSON response: ")
    );
}

#[tokio::test]
async fn delete_answers_with_the_response_whatever_its_status() {
    let addr = serve(ROUTES).await;
    let src = r#"
use std/http::{Http, Error}
pub fn main() !Http {
    for name in ["gone", "a"] {
        match Http.delete("http://ADDR/items/${name}", { "x-token": "t1" }) {
            Ok(res) => println("${res.status} ${res.body}"),
            Err(error) => println(error.message),
        }
    }
}
"#;

    assert_eq!(
        client(src, &addr).await,
        "404 {\"error\":\"Not found\"}\n200 deleted a"
    );
}

/// A server that takes the connection and never answers.
fn silent_server() -> (String, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    (listener.local_addr().unwrap().to_string(), listener)
}

#[tokio::test]
async fn get_gives_up_after_its_timeout() {
    let (addr, _listener) = silent_server();
    let src = r#"
use std/http::{Http, Error}
pub fn main() !Http {
    match Http.get("http://ADDR/", {}, 150) {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "timeout after 150 ms");
}

#[tokio::test]
async fn post_json_gives_up_after_its_timeout() {
    let (addr, _listener) = silent_server();
    let src = r#"
use std/http::{Http, Error}
pub struct In { pub a: String }
pub struct Got { pub got: String }
pub fn main() !Http {
    match Http.post_json<In, Got>("http://ADDR/", In { a: "b" }, {}, 150) {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "timeout after 150 ms");
}

#[tokio::test]
async fn delete_gives_up_after_its_timeout() {
    let (addr, _listener) = silent_server();
    let src = r#"
use std/http::{Http, Error}
pub fn main() !Http {
    match Http.delete("http://ADDR/", {}, 150) {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "timeout after 150 ms");
}

#[tokio::test]
async fn put_json_gives_up_after_its_timeout() {
    let (addr, _listener) = silent_server();
    let src = r#"
use std/http::{Http, Error}
pub struct In { pub a: String }
pub struct Got { pub got: String }
pub fn main() !Http {
    match Http.put_json<In, Got>("http://ADDR/", In { a: "b" }, {}, 150) {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "timeout after 150 ms");
}

#[tokio::test]
async fn get_reports_a_body_that_ends_too_early() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhello");
        }
    });
    let src = r#"
use std/http::{Http, Error}
pub fn main() !Http {
    match Http.get("http://ADDR/") {
        Ok(res) => println("ok ${res.body}"),
        Err(_) => println("err"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "err");
}

#[tokio::test]
async fn status_outside_the_http_range_from_a_builder_is_a_500() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/status42").await;

    assert!(
        answer.starts_with("HTTP/1.1 500") && answer.ends_with(r#"{"error":"internal error"}"#),
        "{answer}"
    );
}

#[tokio::test]
async fn status_outside_the_http_range_in_a_response_literal_is_a_500() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/status-literal").await;

    assert!(answer.starts_with("HTTP/1.1 500"), "{answer}");
}

#[tokio::test]
async fn invalid_header_name_is_a_500() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/bad-header").await;

    assert!(answer.starts_with("HTTP/1.1 500"), "{answer}");
}

#[tokio::test]
async fn unknown_method_is_a_405_that_does_not_reach_routes() {
    let addr = serve(ROUTES).await;

    let answer = raw(
        &addr,
        "PROPFIND /x HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    )
    .await;

    assert!(
        answer.starts_with("HTTP/1.1 405") && !answer.contains("GET ran"),
        "{answer}"
    );
}

#[tokio::test]
async fn err_from_routes_is_a_500_without_its_message() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/err").await;

    assert!(
        answer.starts_with("HTTP/1.1 500")
            && answer.ends_with(r#"{"error":"internal error"}"#)
            && !answer.contains("secret"),
        "{answer}"
    );
}

#[tokio::test]
async fn repeated_header_is_one_entry_with_the_values_joined() {
    let addr = serve(ROUTES).await;

    let answer = raw(
        &addr,
        "GET /headers HTTP/1.1\r\nHost: x\r\nX-A: 1\r\nx-a: 2\r\nCookie: a=1\r\nCookie: b=2\r\nConnection: close\r\n\r\n",
    )
    .await;

    assert!(answer.ends_with("1, 2 a=1; b=2"), "{answer}");
}

#[tokio::test]
async fn every_cookie_of_set_cookies_is_its_own_header() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/login").await;

    assert!(
        answer.contains(
            "set-cookie: a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT\r\nset-cookie: b=2\r\n"
        ),
        "{answer}"
    );
}

#[tokio::test]
async fn client_reads_every_cookie_into_set_cookies() {
    let addr = serve(ROUTES).await;

    let printed = client(
        r#"
use std/http::{Http}

pub fn main() !Http {
    match Http.get("http://ADDR/login") {
        Ok(res) => println("${res.set_cookies} ${res.headers["set-cookie"] ?? "-"} ${res.headers["vary"] ?? "-"}"),
        Err(e) => println(e.message),
    }
}
"#,
        &addr,
    )
    .await;

    assert_eq!(
        printed,
        r#"["a=1; Expires=Wed, 21 Oct 2026 07:28:00 GMT", "b=2"] - accept"#
    );
}

#[tokio::test]
async fn repeated_query_key_keeps_every_value_in_query_all() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/tags?tag=a&tag=b+c").await;

    assert!(answer.ends_with(r#"b c ["a", "b c"]"#), "{answer}");
}

#[tokio::test]
async fn path_segment_is_percent_decoded() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/items/a%20b+c%2Fd").await;

    assert!(answer.ends_with("[a b+c/d]"), "{answer}");
}

#[tokio::test]
async fn sse_stream_with_a_header_keeps_streaming() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/stream").await;

    assert!(
        answer.contains("x-a: 1") && answer.contains("event: tick\ndata: n0\n\n"),
        "{answer}"
    );
}

#[tokio::test]
async fn sse_stream_copied_with_a_spread_keeps_streaming() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/stream-copy").await;

    assert!(
        answer.starts_with("HTTP/1.1 201") && answer.contains("data: n0"),
        "{answer}"
    );
}

#[tokio::test]
async fn sse_event_name_with_a_line_break_is_a_500() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/forged").await;

    assert!(
        answer.starts_with("HTTP/1.1 500") && !answer.contains("forged"),
        "{answer}"
    );
}

async fn send(addr: &str, method: &str, path: &str, body: &str) -> String {
    raw(
        addr,
        &format!(
            "{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        ),
    )
    .await
}

#[tokio::test]
async fn invalid_body_decoded_with_a_question_mark_is_a_400_with_its_message() {
    let addr = serve(ROUTES).await;

    let answer = send(&addr, "POST", "/degrees", r#"{"a":1}"#).await;

    assert!(
        answer.starts_with("HTTP/1.1 400")
            && answer.ends_with(r#"{"error":"field `a`: expected String, got 1"}"#),
        "{answer}"
    );
}

#[tokio::test]
async fn body_that_is_not_json_is_a_400() {
    let addr = serve(ROUTES).await;

    let answer = send(&addr, "POST", "/degrees", "{").await;

    assert!(
        answer.starts_with("HTTP/1.1 400") && answer.contains(r#"{"error":"invalid JSON: "#),
        "{answer}"
    );
}

#[tokio::test]
async fn not_found_err_from_routes_is_a_404_with_its_message() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/degrees/7").await;

    assert!(
        answer.starts_with("HTTP/1.1 404") && answer.ends_with(r#"{"error":"degree 7 not found"}"#),
        "{answer}"
    );
}

#[tokio::test]
async fn conflict_err_from_routes_is_a_409_with_its_message() {
    let addr = serve(ROUTES).await;

    let answer = send(&addr, "PUT", "/degrees/7", "").await;

    assert!(
        answer.starts_with("HTTP/1.1 409") && answer.ends_with(r#"{"error":"degree 7 exists"}"#),
        "{answer}"
    );
}

#[tokio::test]
async fn runtime_error_in_routes_is_a_500_without_its_message() {
    let addr = serve(ROUTES).await;

    let answer = get(&addr, "/crash").await;

    assert!(
        answer.starts_with("HTTP/1.1 500") && answer.ends_with(r#"{"error":"internal error"}"#),
        "{answer}"
    );
}

const HOST_ERRORS: &str = r#"
use std/http::{Request, Response, Error}
use std/fs::{Fs}
use std/proc::{Proc}

fn load(name: String) -> Result<String, Error> !Fs {
    let text = Fs.read_text("/rsc-no-such-folder/reports/${name}.json")?
    Ok(text)
}

fn loaded_in_parallel(names: List<String>) -> Result<String, Error> !Fs {
    let found = concurrent_each(names, 2, load)
    var text = ""
    for result in found {
        text = "${text}${result?}"
    }
    Ok(text)
}

pub fn routes(req: Request) -> Result<Response, Error> !Fs, !Proc {
    match req.segments {
        ["file", name] => Ok(http::text(load(name)?)),
        ["parallel", name] => Ok(http::text(loaded_in_parallel([name])?)),
        ["copied", name] => match load(name) {
            Ok(text) => Ok(http::text(text)),
            Err(error) => Err(Error { ...error }),
        },
        ["reworded", name] => match load(name) {
            Ok(text) => Ok(http::text(text)),
            Err(error) => Err(Error { ...error, message: "report ${name} not found" }),
        },
        ["program"] => {
            let out = Proc.run("rsc-no-such-program", [], "", "/rsc-no-such-folder")?
            Ok(http::text(out.stdout))
        }
        _ => Ok(http::not_found()),
    }
}
"#;

#[tokio::test]
async fn missing_file_passed_on_from_routes_is_a_404_without_its_path() {
    let addr = serve(HOST_ERRORS).await;

    let answer = get(&addr, "/file/q1").await;

    assert!(
        answer.starts_with("HTTP/1.1 404") && answer.ends_with(r#"{"error":"not found"}"#),
        "{answer}"
    );
}

#[tokio::test]
async fn missing_file_from_a_concurrent_each_is_a_404_without_its_path() {
    let addr = serve(HOST_ERRORS).await;

    let answer = get(&addr, "/parallel/q1").await;

    assert!(
        answer.starts_with("HTTP/1.1 404") && !answer.contains("rsc-no-such-folder"),
        "{answer}"
    );
}

#[tokio::test]
async fn copied_file_error_from_routes_keeps_its_path_out() {
    let addr = serve(HOST_ERRORS).await;

    let answer = get(&addr, "/copied/q1").await;

    assert!(
        answer.starts_with("HTTP/1.1 404") && !answer.contains("rsc-no-such-folder"),
        "{answer}"
    );
}

#[tokio::test]
async fn file_error_reworded_by_the_program_is_sent_with_its_message() {
    let addr = serve(HOST_ERRORS).await;

    let answer = get(&addr, "/reworded/q1").await;

    assert!(
        answer.starts_with("HTTP/1.1 404")
            && answer.ends_with(r#"{"error":"report q1 not found"}"#),
        "{answer}"
    );
}

#[tokio::test]
async fn failed_program_passed_on_from_routes_names_no_program_or_folder() {
    let addr = serve(HOST_ERRORS).await;

    let answer = get(&addr, "/program").await;

    assert!(
        answer.starts_with("HTTP/1.1 404") && answer.ends_with(r#"{"error":"not found"}"#),
        "{answer}"
    );
}
