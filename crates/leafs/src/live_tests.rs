//! The HTTP client and server against a real socket on this machine: what a
//! request looks like inside the handler of the server (`routes` of each
//! program here), what goes out for what it answers, and how the client
//! methods of `Http` meet a server.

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

/// Serves `src` with its `routes` as the handler on a free port of this
/// machine; the address.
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
        ["wrapped", name] => match load(name) {
            Ok(text) => Ok(http::text(text)),
            Err(error) => Err(Error { message: "report ${name}", kind: error.kind, cause: Some(error) }),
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
async fn file_error_wrapped_by_the_program_is_sent_with_the_outer_kind_and_message_only() {
    let addr = serve(HOST_ERRORS).await;

    let answer = get(&addr, "/wrapped/q1").await;

    assert!(
        answer.starts_with("HTTP/1.1 404") && answer.ends_with(r#"{"error":"report q1"}"#),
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

const SEND_ROUTES: &str = r#"
use std/http::{Method, Request, Response, Error}
use std/list

pub fn routes(req: Request) -> Result<Response, Error> {
    match (req.method, req.segments) {
        (Method::Post, ["upload"]) => {
            var names: List<String> = []
            for part in http::parse_multipart(req)? {
                names.push("${part.name}=${part.filename ?? "-"}:${part.data.len()}")
            }
            Ok(http::text(names.join(",")))
        }
        (Method::Options, ["items"]) => Ok(http::text("options ${req.headers["x-a"] ?? "-"}")),
        (Method::Get, ["moved"]) => Ok(http::redirect("/landing")),
        (Method::Get, ["landing"]) => Ok(http::text("landed")),
        (Method::Get, ["binary"]) => Ok(http::bytes(Bytes.from_hex("ff00fe") ?? Bytes.from_utf8(""))),
        _ => Ok(http::not_found()),
    }
}
"#;

#[tokio::test]
async fn send_posts_the_body_build_multipart_built() {
    let addr = serve(SEND_ROUTES).await;
    let src = r#"
use std/http::{Http, ClientRequest, Method, MultipartPart}

pub fn main() !Http {
    let (content_type, body) = http::build_multipart([
        MultipartPart { name: "title", data: Bytes.from_utf8("Q1") },
        MultipartPart { name: "file", filename: Some("q1.bin"), content_type: "application/octet-stream", data: Bytes.from_hex("0102") ?? Bytes.from_utf8("") },
    ])
    match Http.send(ClientRequest { method: Method::Post, url: "http://ADDR/upload", body: body, headers: { "content-type": content_type } }) {
        Ok(res) => println("${res.status} ${res.body}"),
        Err(e) => println("error ${e.message}"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "200 title=-:2,file=q1.bin:2");
}

#[tokio::test]
async fn send_uses_any_method_with_its_headers() {
    let addr = serve(SEND_ROUTES).await;
    let src = r#"
use std/http::{Http, ClientRequest, Method}

pub fn main() !Http {
    match Http.send(ClientRequest { method: Method::Options, url: "http://ADDR/items", headers: { "x-a": "1" } }) {
        Ok(res) => println("${res.status} ${res.body}"),
        Err(e) => println("error ${e.message}"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "200 options 1");
}

#[tokio::test]
async fn send_follows_a_redirect_unless_told_not_to() {
    let addr = serve(SEND_ROUTES).await;
    let src = r#"
use std/http::{Http, ClientRequest}

pub fn main() !Http {
    let followed = Http.send(ClientRequest { url: "http://ADDR/moved" })
    let kept = Http.send(ClientRequest { url: "http://ADDR/moved", redirects: 0 })
    match (followed, kept) {
        (Ok(a), Ok(b)) => println("${a.status} ${a.body} ${b.status} ${b.headers["location"] ?? "-"}"),
        _ => println("error"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "200 landed 302 /landing");
}

#[tokio::test]
async fn send_answers_a_body_that_is_not_utf8_in_raw_body() {
    let addr = serve(SEND_ROUTES).await;
    let src = r#"
use std/http::{Http, ClientRequest}

pub fn main() !Http {
    match Http.send(ClientRequest { url: "http://ADDR/binary" }) {
        Ok(res) => println("${(res.raw_body ?? Bytes.from_utf8("")).to_hex()}"),
        Err(e) => println("error ${e.message}"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "ff00fe");
}

fn testdata(name: &str) -> String {
    format!("{}/testdata/tls/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn certificates(name: &str) -> Vec<rustls::pki_types::CertificateDer<'static>> {
    use rustls::pki_types::pem::PemObject;
    rustls::pki_types::CertificateDer::pem_file_iter(testdata(name))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// A TLS server on a free port that answers every request with `ok`,
/// asking for a client certificate of the test root when `client_auth`.
fn tls_server(client_auth: bool) -> String {
    tls_server_of(test_server_config(client_auth, rustls::DEFAULT_VERSIONS))
}

/// A TLS server on a free port that speaks TLS 1.2 and no later version.
fn tls12_server() -> String {
    tls_server_of(test_server_config(false, &[&rustls::version::TLS12]))
}

/// The configuration of a test server with the test certificate, which
/// speaks `versions`.
fn test_server_config(
    client_auth: bool,
    versions: &[&'static rustls::SupportedProtocolVersion],
) -> Arc<rustls::ServerConfig> {
    use rustls::pki_types::PrivateKeyDer;
    use rustls::pki_types::pem::PemObject;

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ServerConfig::builder_with_provider(Arc::clone(&provider))
        .with_protocol_versions(versions)
        .unwrap();
    let builder = if client_auth {
        let mut roots = rustls::RootCertStore::empty();
        for root in certificates("ca.pem") {
            roots.add(root).unwrap();
        }
        builder.with_client_cert_verifier(
            rustls::server::WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider)
                .build()
                .unwrap(),
        )
    } else {
        builder.with_no_client_auth()
    };
    let key = PrivateKeyDer::from_pem_file(testdata("server.key")).unwrap();
    Arc::new(
        builder
            .with_single_cert(certificates("server.pem"), key)
            .unwrap(),
    )
}

fn tls_server_of(config: Arc<rustls::ServerConfig>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let config = Arc::clone(&config);
            std::thread::spawn(move || {
                let Ok(connection) = rustls::ServerConnection::new(config) else {
                    return;
                };
                let mut tls = rustls::StreamOwned::new(connection, stream);
                let mut seen = Vec::new();
                let mut buf = [0u8; 1024];
                while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                    match tls.read(&mut buf) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => seen.extend_from_slice(&buf[..n]),
                    }
                }
                let _ = tls.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
                tls.conn.send_close_notify();
                let _ = tls.flush();
            });
        }
    });
    addr
}

/// What `Http.send` to the TLS server at `addr` prints with `tls`.
async fn send_over_tls(addr: &str, tls: &str) -> String {
    let src = format!(
        r#"
use std/http::{{Http, ClientRequest, Tls, TlsVersion, Error}}
use std/fs::{{Fs}}

fn chosen(root: String, certificate: String, key: String) -> Tls {{
    {tls}
}}

pub fn main() -> Result<(), Error> !Http, !Fs {{
    let tls = chosen(Fs.read_text("{ca}")?, Fs.read_text("{client}")?, Fs.read_text("{client_key}")?)
    match Http.send(ClientRequest {{ url: "https://localhost:{port}/", tls: tls, timeout_ms: 5000 }}) {{
        Ok(res) => println("${{res.status}} ${{res.body}}"),
        Err(_) => println("error"),
    }}
    Ok(())
}}
"#,
        ca = testdata("ca.pem"),
        client = testdata("client.pem"),
        client_key = testdata("client.key"),
        port = addr.rsplit(':').next().unwrap(),
    );
    client(&src, addr).await
}

/// What `main()` prints of the `timings` of a traced `Http.send` to `url`:
/// whether the optional moments are there, whether every moment comes no
/// earlier than the one before it, and whether the connection was reused.
async fn traced(url: &str, addr: &str) -> String {
    let src = format!(
        r#"
use std/http::{{Http, ClientRequest, Tls, Error}}
use std/fs::{{Fs}}

pub fn main() -> Result<(), Error> !Http, !Fs {{
    let tls = Tls {{ root_certificates: Fs.read_text("{ca}")? }}
    let res = Http.send(ClientRequest {{ url: "{url}", tls: tls, timeout_ms: 5000, trace: true }})?
    match res.timings {{
        Some(t) => {{
            let connect = t.connect_ms ?? t.dns_ms
            let tls_done = t.tls_ms ?? connect
            let ordered = 0.0 <= t.dns_ms && t.dns_ms <= connect && connect <= tls_done && tls_done <= t.first_byte_ms && t.first_byte_ms <= t.headers_ms && t.headers_ms <= t.total_ms
            println("${{res.status}} connect=${{t.connect_ms != None}} tls=${{t.tls_ms != None}} ordered=${{ordered}} reused=${{t.reused}}")
        }}
        None => println("untimed"),
    }}
    let plain = Http.send(ClientRequest {{ url: "{url}", tls: tls, timeout_ms: 5000 }})?
    println("${{plain.timings == None}}")
    Ok(())
}}
"#,
        ca = testdata("ca.pem"),
    );
    client(&src, addr).await
}

#[tokio::test]
async fn traced_send_over_http_times_every_moment_but_a_handshake() {
    let addr = serve(ROUTES).await;

    assert_eq!(
        traced(&format!("http://{addr}/hello"), &addr).await,
        "200 connect=true tls=false ordered=true reused=false\ntrue"
    );
}

#[tokio::test]
async fn traced_send_over_https_times_every_moment() {
    let addr = tls_server(false);
    let port = addr.rsplit(':').next().unwrap();

    assert_eq!(
        traced(&format!("https://localhost:{port}/"), &addr).await,
        "200 connect=true tls=true ordered=true reused=false\ntrue"
    );
}

/// A server that answers each request on one connection with the next of
/// `answers`, each written in parts with `pause` before every part.
fn answering_in_parts(answers: Vec<Vec<&'static str>>, pause: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        for parts in answers {
            let mut seen = Vec::new();
            let mut chunk = [0u8; 4096];
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut chunk).unwrap();
                if n == 0 {
                    return;
                }
                seen.extend_from_slice(&chunk[..n]);
            }
            for part in parts {
                std::thread::sleep(pause);
                stream.write_all(part.as_bytes()).unwrap();
                stream.flush().unwrap();
            }
        }
    });
    addr
}

#[tokio::test]
async fn traced_send_times_the_first_byte_apart_from_the_headers() {
    let addr = answering_in_parts(
        vec![vec![
            "HTTP/1.1 200 OK\r\n",
            "content-length: 2\r\nconnection: close\r\n\r\nok",
        ]],
        Duration::from_millis(200),
    );
    let src = r#"
use std/http::{Http, ClientRequest}

pub fn main() !Http {
    match Http.send(ClientRequest { url: "http://ADDR/", trace: true }) {
        Ok(res) => match res.timings {
            Some(t) => println("${t.first_byte_ms >= 200.0} ${t.headers_ms - t.first_byte_ms >= 100.0}"),
            None => println("untimed"),
        },
        Err(e) => println(e.message),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "true true");
}

#[tokio::test]
async fn traced_send_tells_a_redirect_reused_the_connection() {
    let addr = answering_in_parts(
        vec![
            vec!["HTTP/1.1 302 Found\r\nlocation: /next\r\ncontent-length: 0\r\n\r\n"],
            vec!["HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok"],
        ],
        Duration::ZERO,
    );
    let src = r#"
use std/http::{Http, ClientRequest}

pub fn main() !Http {
    match Http.send(ClientRequest { url: "http://ADDR/", trace: true }) {
        Ok(res) => match res.timings {
            Some(t) => println("${res.body} reused=${t.reused} connect=${t.connect_ms != None} ordered=${t.dns_ms <= t.first_byte_ms && t.first_byte_ms <= t.headers_ms}"),
            None => println("untimed"),
        },
        Err(e) => println(e.message),
    }
}
"#;

    assert_eq!(
        client(src, &addr).await,
        "ok reused=true connect=false ordered=true"
    );
}

#[tokio::test]
async fn send_refuses_a_server_whose_root_is_not_trusted() {
    let addr = tls_server(false);

    assert_eq!(send_over_tls(&addr, "Tls {}").await, "error");
}

#[tokio::test]
async fn send_trusts_a_server_signed_by_a_given_root_certificate() {
    let addr = tls_server(false);

    assert_eq!(
        send_over_tls(&addr, "Tls { root_certificates: root }").await,
        "200 ok"
    );
}

#[tokio::test]
async fn send_accepts_any_certificate_only_when_told_to() {
    let addr = tls_server(false);

    assert_eq!(
        send_over_tls(&addr, "Tls { insecure_accept_any_certificate: true }").await,
        "200 ok"
    );
}

#[tokio::test]
async fn send_proves_the_client_with_its_certificate() {
    let addr = tls_server(true);

    let without = send_over_tls(&addr, "Tls { root_certificates: root }").await;
    let with = send_over_tls(
        &addr,
        "Tls { root_certificates: root, client_certificate: certificate, client_key: key }",
    )
    .await;

    assert_eq!((without.as_str(), with.as_str()), ("error", "200 ok"));
}

#[tokio::test]
async fn send_refuses_a_server_below_the_min_version() {
    let addr = tls12_server();

    let default = send_over_tls(&addr, "Tls { root_certificates: root }").await;
    let tls13 = send_over_tls(
        &addr,
        "Tls { root_certificates: root, min_version: TlsVersion::Tls13 }",
    )
    .await;

    assert_eq!((default.as_str(), tls13.as_str()), ("200 ok", "error"));
}

#[tokio::test]
async fn connect_refuses_a_server_below_the_min_version() {
    let addr = tls12_server();
    let connect = |min_version: &str| {
        format!(
            r#"
use std/net::{{Net, Tls, TlsVersion, Error}}
use std/fs::{{Fs}}

pub fn main() -> Result<(), Error> !Net, !Fs {{
    let tls = Tls {{ root_certificates: Fs.read_text("{ca}")?, min_version: TlsVersion::{min_version} }}
    match Net.connect("localhost:{port}", 5000, Some(tls)) {{
        Ok(_) => println("connected"),
        Err(_) => println("error"),
    }}
    Ok(())
}}
"#,
            ca = testdata("ca.pem"),
            port = addr.rsplit(':').next().unwrap(),
        )
    };

    let tls12 = printed_by(connect("Tls12")).await;
    let tls13 = printed_by(connect("Tls13")).await;

    assert_eq!((tls12.as_str(), tls13.as_str()), ("connected", "error"));
}

/// What `main()` of `src` prints, run on a thread of its own.
async fn printed_by(src: String) -> String {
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

/// A TCP server on a free port that answers each line with it in capitals.
fn shouting_server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut buf = [0u8; 256];
                while let Ok(n) = stream.read(&mut buf) {
                    if n == 0 {
                        return;
                    }
                    let _ = stream.write_all(&buf[..n].to_ascii_uppercase());
                }
            });
        }
    });
    addr
}

#[tokio::test]
async fn net_connection_writes_and_reads_bytes_until_closed() {
    let addr = shouting_server();
    let src = format!(
        r#"
use std/net::{{Net, Connection, Error}}
use std/text

pub fn main() -> Result<(), Error> !Net {{
    let connection = Net.connect("{addr}", 2000)?
    Net.write(connection, Bytes.from_utf8("hello\n"))?
    let answer = Net.read(connection, 64, 2000)?
    Net.close(connection)
    let after = match Net.read(connection) {{
        Ok(_) => "still open",
        Err(e) => e.message,
    }}
    println("${{answer.to_utf8()}}|${{after.contains("is not open")}}")
    Ok(())
}}
"#
    );

    assert_eq!(printed_by(src).await, "HELLO\n|true");
}

#[tokio::test]
async fn net_lookup_of_localhost_has_a_loopback_address() {
    let src = r#"
use std/net::{Net, Error}
use std/list

pub fn main() -> Result<(), Error> !Net {
    let found = Net.lookup("localhost")?
    let numeric = Net.lookup("10.0.0.7")?
    println("${found.any(fn(ip) { ip.is_loopback })} ${numeric.len()} ${numeric[0]?.text ?? "-"}")
    Ok(())
}
"#;

    assert_eq!(printed_by(src.to_string()).await, "true 1 10.0.0.7");
}

#[tokio::test]
async fn net_exchange_datagram_answers_with_the_reply() {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = socket.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let mut buf = [0u8; 64];
        if let Ok((n, from)) = socket.recv_from(&mut buf) {
            let _ = socket.send_to(&buf[..n].to_ascii_uppercase(), from);
        }
    });
    let src = format!(
        r#"
use std/net::{{Net, Error}}

pub fn main() -> Result<(), Error> !Net {{
    let answer = Net.exchange_datagram("{addr}", Bytes.from_utf8("ping"), 2000)?
    println(answer.to_utf8())
    Ok(())
}}
"#
    );

    assert_eq!(printed_by(src).await, "PING");
}

#[tokio::test]
async fn net_connect_to_a_closed_port_is_an_error() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let src = format!(
        r#"
use std/net::{{Net, Error}}

pub fn main() !Net {{
    match Net.connect("127.0.0.1:{port}", 2000) {{
        Ok(_) => println("connected"),
        Err(e) => println("${{e.kind}}"),
    }}
}}
"#
    );

    assert_eq!(printed_by(src).await, "ErrorKind::Internal");
}

/// A plain SMTP server on a free port that takes one mail and hands over
/// every line the client sent.
fn smtp_server() -> (String, std::sync::mpsc::Receiver<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (sender, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else {
            return;
        };
        let _ = sender.send(smtp_session(stream));
    });
    (addr, received)
}

/// An SMTP server on a free port that starts with TLS, as on port 465,
/// with `config`; it takes one mail and hands over every line the client
/// sent.
fn smtp_tls_server(
    config: Arc<rustls::ServerConfig>,
) -> (String, std::sync::mpsc::Receiver<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (sender, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok((stream, _)) = listener.accept() else {
            return;
        };
        let Ok(connection) = rustls::ServerConnection::new(config) else {
            return;
        };
        let _ = sender.send(smtp_session(rustls::StreamOwned::new(connection, stream)));
    });
    (addr, received)
}

/// Answers one SMTP session on `stream`; every line the client sent.
fn smtp_session(stream: impl Read + Write) -> Vec<String> {
    use std::io::{BufRead, BufReader};

    let mut reader = BufReader::new(stream);
    let mut seen = Vec::new();
    let answer_with = |reader: &mut BufReader<_>, answer: &[u8]| {
        let stream: &mut dyn Write = reader.get_mut();
        let _ = stream.write_all(answer);
        let _ = stream.flush();
    };
    answer_with(&mut reader, b"220 test ready\r\n");
    let mut in_data = false;
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 0 {
        let text = line.trim_end().to_string();
        line.clear();
        seen.push(text.clone());
        let answer: &[u8] = if in_data {
            if text != "." {
                continue;
            }
            in_data = false;
            b"250 queued\r\n"
        } else if text.starts_with("EHLO") {
            b"250-test\r\n250 AUTH PLAIN LOGIN\r\n"
        } else if text.starts_with("AUTH") {
            b"235 ok\r\n"
        } else if text == "DATA" {
            in_data = true;
            b"354 go on\r\n"
        } else if text == "QUIT" {
            answer_with(&mut reader, b"221 bye\r\n");
            break;
        } else {
            b"250 ok\r\n"
        };
        answer_with(&mut reader, answer);
    }
    seen
}

/// What a program prints that sends one mail over TLS from the start to
/// the server at `addr`, checking it with `tls`.
async fn mail_over_tls(addr: &str, tls: &str) -> String {
    let src = format!(
        r#"
use std/mail::{{Mail, Message, Address, SmtpServer, Security, Tls, TlsVersion, Error}}
use std/fs::{{Fs}}

fn chosen(root: String) -> Tls {{
    {tls}
}}

pub fn main() -> Result<(), Error> !Mail, !Fs {{
    let server = SmtpServer {{ host: "localhost", port: {port}, security: Security::Tls, timeout_ms: 5000, tls: chosen(Fs.read_text("{ca}")?) }}
    let message = Message {{ from: Address {{ email: "registry@example.com" }}, to: [Address {{ email: "ada@example.com" }}], subject: "Hello", text: "Hi" }}
    match Mail.send(server, message) {{
        Ok(_) => println("sent"),
        Err(e) => println("error ${{e.kind}}"),
    }}
    Ok(())
}}
"#,
        ca = testdata("ca.pem"),
        port = addr.rsplit(':').next().unwrap(),
    );
    printed_by(src).await
}

#[tokio::test]
async fn mail_trusts_a_server_signed_by_a_given_root_certificate() {
    let (addr, received) = smtp_tls_server(test_server_config(false, rustls::DEFAULT_VERSIONS));

    let printed = mail_over_tls(&addr, "Tls { root_certificates: root }").await;
    let seen = received.recv_timeout(Duration::from_secs(5)).unwrap();

    assert_eq!(
        (
            printed.as_str(),
            seen.iter().any(|line| line == "Subject: Hello")
        ),
        ("sent", true)
    );
}

#[tokio::test]
async fn mail_refuses_a_server_whose_root_is_not_trusted() {
    let (addr, _received) = smtp_tls_server(test_server_config(false, rustls::DEFAULT_VERSIONS));

    assert_eq!(
        mail_over_tls(&addr, "Tls {}").await,
        "error ErrorKind::Internal"
    );
}

#[tokio::test]
async fn mail_refuses_a_server_below_the_min_version() {
    let (addr, _received) = smtp_tls_server(test_server_config(false, &[&rustls::version::TLS12]));

    assert_eq!(
        mail_over_tls(
            &addr,
            "Tls { root_certificates: root, min_version: TlsVersion::Tls13 }"
        )
        .await,
        "error ErrorKind::Internal"
    );
}

#[tokio::test]
async fn mail_with_a_root_that_is_no_pem_is_invalid() {
    assert_eq!(
        mail_over_tls("127.0.0.1:9", r#"Tls { root_certificates: "not pem" }"#).await,
        "error ErrorKind::Invalid"
    );
}

#[tokio::test]
async fn mail_is_sent_over_smtp_with_login_and_every_recipient() {
    let (addr, received) = smtp_server();
    let port = addr.rsplit(':').next().unwrap().to_string();
    let src = format!(
        r#"
use std/mail::{{Mail, Message, Address, Attachment, SmtpServer, Security, Error}}

pub fn main() !Mail {{
    let server = SmtpServer {{ host: "127.0.0.1", port: {port}, security: Security::Plain, user: "app", password: "pw", timeout_ms: 5000 }}
    let message = Message {{
        from: Address {{ name: "Registry", email: "registry@example.com" }},
        to: [Address {{ email: "ada@example.com" }}],
        bcc: [Address {{ email: "audit@example.com" }}],
        subject: "Your grades",
        text: "See the attachment.",
        attachments: [Attachment {{ filename: "grades.csv", content_type: "text/csv", data: Bytes.from_utf8("a,b") }}],
    }}
    match Mail.send(server, message) {{
        Ok(_) => println("sent"),
        Err(e) => println("error ${{e.message}}"),
    }}
}}
"#
    );

    let printed = printed_by(src).await;
    let seen = received.recv_timeout(Duration::from_secs(5)).unwrap();
    let has = |wanted: &str| seen.iter().any(|line| line.contains(wanted));

    assert_eq!(
        (
            printed.as_str(),
            has("AUTH"),
            has("RCPT TO:<ada@example.com>"),
            has("RCPT TO:<audit@example.com>"),
            has("Subject: Your grades"),
            has("Bcc:"),
            has("grades.csv"),
        ),
        ("sent", true, true, true, true, false, true)
    );
}

#[tokio::test]
async fn stopped_server_answers_the_request_it_is_running_and_takes_no_new_one() {
    let program = compile(
        r#"
use std/http::{Request, Response, Error}
use std/clock::{Clock}

pub fn routes(req: Request) -> Result<Response, Error> !Clock {
    Clock.sleep_ms(300)
    Ok(http::text("finished ${req.path}"))
}
"#,
    );
    let make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync> =
        Arc::new(move || new_vm(&program));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(crate::serve_http_until(listener, None, make_vm, async {
        let _ = stopped.await;
    }));
    let running = tokio::spawn({
        let addr = addr.clone();
        async move { get(&addr, "/slow").await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;

    let _ = stop.send(());
    let answer = running.await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    let refused = std::net::TcpStream::connect(&addr).is_err();

    assert!(
        answer.starts_with("HTTP/1.1 200") && answer.ends_with("finished /slow") && refused,
        "{answer} {refused}"
    );
}

const ECHO_LENGTH: &str = r#"
use std/http::{Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> {
    Ok(Response { status: 200, body: "got ${req.body.len()}" })
}
"#;

/// Serves `ECHO_LENGTH` with `settings` on a free port; the address.
async fn serve_with(settings: crate::ServerSettings) -> String {
    serve_program_with(ECHO_LENGTH, settings).await
}

/// Serves `routes` of `src` with `settings` on a free port; the address.
async fn serve_program_with(src: &str, settings: crate::ServerSettings) -> String {
    let program = compile(src);
    let make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync> =
        Arc::new(move || new_vm(&program));
    serve_vms_with(make_vm, settings).await
}

/// Serves the VMs `make_vm` gives with `settings` on a free port; the
/// address.
async fn serve_vms_with(
    make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync>,
    settings: crate::ServerSettings,
) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(
        async move { crate::server::serve_http_on_with(listener, make_vm, settings).await },
    );
    addr
}

fn https_settings() -> crate::ServerSettings {
    crate::ServerSettings {
        tls: Some(crate::ServerTls {
            certificate: testdata("server.pem").into(),
            key: testdata("server.key").into(),
            client_ca: None,
        }),
        ..crate::ServerSettings::default()
    }
}

#[tokio::test]
async fn server_with_a_certificate_answers_https() {
    let addr = serve_with(https_settings()).await;

    assert_eq!(
        send_over_tls(&addr, "Tls { root_certificates: root }").await,
        "200 got 0"
    );
}

/// Answers with the size of the client certificate, `none` without one.
const CLIENT_CERT_SIZE: &str = r#"
use std/http::{Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> {
    match req.client_cert {
        Some(der) => Ok(Response { status: 200, body: "${der.len()}" }),
        None => Ok(Response { status: 200, body: "none" }),
    }
}
"#;

fn mutual_tls_settings() -> crate::ServerSettings {
    let mut settings = https_settings();
    if let Some(tls) = settings.tls.as_mut() {
        tls.client_ca = Some(testdata("ca.pem").into());
    }
    settings
}

#[tokio::test]
async fn server_with_client_cas_hands_the_client_certificate_to_routes() {
    let addr = serve_program_with(CLIENT_CERT_SIZE, mutual_tls_settings()).await;
    let expected = certificates("client.pem")[0].len();

    assert_eq!(
        send_over_tls(
            &addr,
            "Tls { root_certificates: root, client_certificate: certificate, client_key: key }"
        )
        .await,
        format!("200 {expected}")
    );
}

#[tokio::test]
async fn server_with_client_cas_refuses_a_client_without_a_certificate() {
    let addr = serve_program_with(CLIENT_CERT_SIZE, mutual_tls_settings()).await;

    assert_eq!(
        send_over_tls(&addr, "Tls { root_certificates: root }").await,
        "error"
    );
}

#[tokio::test]
async fn server_without_client_cas_hands_no_client_certificate_to_routes() {
    let addr = serve_program_with(CLIENT_CERT_SIZE, https_settings()).await;

    assert_eq!(
        send_over_tls(
            &addr,
            "Tls { root_certificates: root, client_certificate: certificate, client_key: key }"
        )
        .await,
        "200 none"
    );
}

/// What `Http.send` to the TLS server at `addr` prints when it trusts only
/// the certificates in the PEM file `root`.
async fn send_trusting(addr: &str, root: &str) -> String {
    let src = format!(
        r#"
use std/http::{{Http, ClientRequest, Tls, Error}}
use std/fs::{{Fs}}

pub fn main() -> Result<(), Error> !Http, !Fs {{
    let tls = Tls {{ root_certificates: Fs.read_text("{root}")? }}
    match Http.send(ClientRequest {{ url: "https://localhost:{port}/", tls: tls, timeout_ms: 5000 }}) {{
        Ok(res) => println("${{res.status}}"),
        Err(_) => println("error"),
    }}
    Ok(())
}}
"#,
        port = addr.rsplit(':').next().unwrap(),
    );
    client(&src, addr).await
}

#[tokio::test]
async fn server_takes_a_renewed_certificate_without_a_restart() {
    let dir = std::env::temp_dir().join(format!("rsc_cert_reload_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (certificate, key) = (dir.join("cert.pem"), dir.join("key.pem"));
    std::fs::copy(testdata("server.pem"), &certificate).unwrap();
    std::fs::copy(testdata("server.key"), &key).unwrap();
    let addr = serve_with(crate::ServerSettings {
        tls: Some(crate::ServerTls {
            certificate: certificate.clone(),
            key: key.clone(),
            client_ca: None,
        }),
        ..crate::ServerSettings::default()
    })
    .await;
    let before = send_trusting(&addr, &testdata("ca.pem")).await;
    std::fs::write(&certificate, b"being renewed").unwrap();
    let while_broken = send_trusting(&addr, &testdata("ca.pem")).await;
    std::fs::copy(testdata("other.pem"), &certificate).unwrap();
    std::fs::copy(testdata("other.key"), &key).unwrap();
    let after = send_trusting(&addr, &testdata("other.pem")).await;
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        (before, while_broken, after),
        ("200".into(), "200".into(), "200".into())
    );
}

#[test]
fn client_cas_without_a_certificate_are_refused() {
    let args = ["--tls-client-ca".to_string(), "ca.pem".to_string()];

    assert!(crate::ServerSettings::from_args_and_env(&args).is_err());
}

#[tokio::test]
async fn server_with_a_certificate_answers_no_plain_http() {
    let addr = serve_with(https_settings()).await;
    let src = r#"
use std/http::{Http, ClientRequest}

pub fn main() !Http {
    match Http.send(ClientRequest { url: "http://ADDR/", timeout_ms: 2000 }) {
        Ok(res) => println("${res.status}"),
        Err(_) => println("error"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "error");
}

/// Answers with the host, the cookies and the size of the body it got,
/// and streams two events on `/stream`.
const H2_ROUTES: &str = r#"
use std/http::{Request, Response, SseEvent, Error}

fn tick(t: Int) -> SseEvent? {
    if t >= 2 { return None }
    Some(SseEvent { event: "tick", data: "n${t}" })
}

pub fn routes(req: Request) -> Result<Response, Error> {
    match req.segments {
        ["stream"] => Ok(http::sse_stream(tick)),
        _ => Ok(Response { status: 200, body: "${req.headers["host"] ?? "-"} ${req.headers["cookie"] ?? "-"} ${req.body.len()}" }),
    }
}
"#;

/// A TLS connection to the test server at `addr` whose client offers
/// `protocols` in the handshake.
async fn tls_stream(
    addr: &str,
    protocols: &[&[u8]],
) -> tokio_rustls::client::TlsStream<tokio::net::TcpStream> {
    let mut roots = rustls::RootCertStore::empty();
    for root in certificates("ca.pem") {
        roots.add(root).unwrap();
    }
    let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    config.alpn_protocols = protocols.iter().map(|protocol| protocol.to_vec()).collect();
    let stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(
            rustls::pki_types::ServerName::try_from("localhost").unwrap(),
            stream,
        )
        .await
        .unwrap()
}

/// Sends `request` to the TLS server at `addr` over HTTP/2; the answer.
async fn send_over_http2(
    addr: &str,
    request: axum::http::Request<axum::body::Body>,
) -> axum::http::Response<hyper::body::Incoming> {
    let tls = tls_stream(addr, &[b"h2"]).await;
    let (mut sender, connection) = hyper::client::conn::http2::handshake(
        hyper_util::rt::TokioExecutor::new(),
        hyper_util::rt::TokioIo::new(tls),
    )
    .await
    .unwrap();
    tokio::spawn(connection);
    sender.send_request(request).await.unwrap()
}

/// The version, status and body of the HTTP/2 answer to `request`.
async fn answer_over_http2(addr: &str, request: axum::http::Request<axum::body::Body>) -> String {
    let response = send_over_http2(addr, request).await;
    let (version, status) = (response.version(), response.status().as_u16());
    let body = axum::body::to_bytes(axum::body::Body::new(response.into_body()), usize::MAX)
        .await
        .unwrap();
    format!("{version:?} {status} {}", String::from_utf8_lossy(&body))
}

fn http2_request(addr: &str, path: &str) -> axum::http::request::Builder {
    let port = addr.rsplit(':').next().unwrap();
    axum::http::Request::builder().uri(format!("https://localhost:{port}{path}"))
}

#[tokio::test]
async fn server_with_a_certificate_answers_http2_with_host_and_cookies() {
    let addr = serve_program_with(H2_ROUTES, https_settings()).await;
    let port = addr.rsplit(':').next().unwrap().to_string();
    let request = http2_request(&addr, "/")
        .header("cookie", "a=1")
        .header("cookie", "b=2")
        .body(axum::body::Body::empty())
        .unwrap();

    assert_eq!(
        answer_over_http2(&addr, request).await,
        format!("HTTP/2.0 200 localhost:{port} a=1; b=2 0")
    );
}

#[tokio::test]
async fn server_with_a_certificate_answers_http1_when_the_client_offers_only_it() {
    let addr = serve_program_with(H2_ROUTES, https_settings()).await;
    let mut tls = tls_stream(&addr, &[b"http/1.1"]).await;
    tokio::io::AsyncWriteExt::write_all(
        &mut tls,
        b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    )
    .await
    .unwrap();
    let mut answer = Vec::new();
    let _ = tokio::io::AsyncReadExt::read_to_end(&mut tls, &mut answer).await;
    let answer = String::from_utf8_lossy(&answer);

    assert!(
        answer.starts_with("HTTP/1.1 200") && answer.ends_with("x - 0"),
        "{answer}"
    );
}

#[tokio::test]
async fn plain_server_answers_no_http2() {
    let addr = serve(H2_ROUTES).await;
    let mut stream = tokio::net::TcpStream::connect(&addr).await.unwrap();
    tokio::io::AsyncWriteExt::write_all(
        &mut stream,
        b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n\x00\x00\x00\x04\x00\x00\x00\x00\x00",
    )
    .await
    .unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::io::AsyncReadExt::read_to_end(&mut stream, &mut answer),
    )
    .await;
    // An HTTP/2 server would answer with its SETTINGS frame, type 4.
    let settings_frame = answer.len() >= 9 && answer[3] == 4;

    assert!(!settings_frame, "{answer:?}");
}

#[tokio::test]
async fn server_streams_events_over_http2() {
    let addr = serve_program_with(H2_ROUTES, https_settings()).await;
    let request = http2_request(&addr, "/stream")
        .body(axum::body::Body::empty())
        .unwrap();

    let answer = answer_over_http2(&addr, request).await;

    assert!(
        answer.starts_with("HTTP/2.0 200")
            && answer.ends_with("event: tick\ndata: n0\n\nevent: tick\ndata: n1\n\n"),
        "{answer}"
    );
}

#[tokio::test]
async fn server_refuses_a_body_over_its_limit_over_http2() {
    let addr = serve_program_with(
        H2_ROUTES,
        crate::ServerSettings {
            body_limit: 4,
            ..https_settings()
        },
    )
    .await;
    let request = |body: &'static str| {
        http2_request(&addr, "/")
            .method("POST")
            .body(axum::body::Body::from(body))
            .unwrap()
    };

    let small = answer_over_http2(&addr, request("abcd")).await;
    let large = answer_over_http2(&addr, request("abcde")).await;

    assert_eq!(
        (small.ends_with(" 4"), large.starts_with("HTTP/2.0 400")),
        (true, true),
        "{small} {large}"
    );
}

#[tokio::test]
async fn request_past_its_time_limit_is_answered_503_over_http2() {
    let addr = serve_program_with(
        SLOW_THEN_WRITE,
        crate::ServerSettings {
            request_timeout: Some(Duration::from_millis(100)),
            ..https_settings()
        },
    )
    .await;
    let file = marker_file("past-http2");
    let request = http2_request(&addr, &format!("/400?file={}", file.display()))
        .body(axum::body::Body::empty())
        .unwrap();

    let answer = answer_over_http2(&addr, request).await;

    assert!(answer.starts_with("HTTP/2.0 503"), "{answer}");
}

#[tokio::test]
async fn stopped_server_answers_the_http2_request_it_is_running() {
    let program = compile(
        r#"
use std/http::{Request, Response, Error}
use std/clock::{Clock}

pub fn routes(req: Request) -> Result<Response, Error> !Clock {
    Clock.sleep_ms(300)
    Ok(http::text("finished ${req.path}"))
}
"#,
    );
    let make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync> =
        Arc::new(move || new_vm(&program));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(crate::server::serve_http_until_with(
        listener,
        make_vm,
        https_settings(),
        async {
            let _ = stopped.await;
        },
    ));
    let running = tokio::spawn({
        let addr = addr.clone();
        async move {
            let request = http2_request(&addr, "/slow")
                .body(axum::body::Body::empty())
                .unwrap();
            answer_over_http2(&addr, request).await
        }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;

    let _ = stop.send(());
    let answer = running.await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(5), server).await;
    let refused = std::net::TcpStream::connect(&addr).is_err();

    assert!(
        answer == "HTTP/2.0 200 finished /slow" && refused,
        "{answer} {refused}"
    );
}

#[tokio::test]
async fn server_refuses_a_body_over_its_limit() {
    let addr = serve_with(crate::ServerSettings {
        body_limit: 4,
        ..crate::ServerSettings::default()
    })
    .await;
    let src = r#"
use std/http::{Http, ClientRequest, Method}

pub fn main() !Http {
    let small = Http.send(ClientRequest { method: Method::Post, url: "http://ADDR/", body: Bytes.from_utf8("abcd") })
    let large = Http.send(ClientRequest { method: Method::Post, url: "http://ADDR/", body: Bytes.from_utf8("abcde") })
    match (small, large) {
        (Ok(a), Ok(b)) => println("${a.status} ${a.body} ${b.status}"),
        _ => println("error"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "200 got 4 400");
}

#[test]
fn a_flag_without_its_value_is_refused() {
    let args = ["--body-limit".to_string()];

    assert!(crate::ServerSettings::from_args_and_env(&args).is_err());
}

#[test]
fn a_certificate_without_a_key_is_refused() {
    let args = ["--tls-cert".to_string(), "cert.pem".to_string()];

    assert!(crate::ServerSettings::from_args_and_env(&args).is_err());
}

/// Sleeps for the milliseconds of the path, then writes the file named in
/// the query: the write shows whether the program went on.
const SLOW_THEN_WRITE: &str = r#"
use std/http::{Request, Response, Error}
use std/clock::{Clock}
use std/fs::{Fs}

pub fn routes(req: Request) -> Result<Response, Error> !Clock, !Fs {
    let ms = Int.parse(req.segments[0] ?? "0") ?? 0
    Clock.sleep_ms(ms)
    Fs.write_text(req.query["file"] ?? "", "done")?
    Ok(Response { status: 200, body: "finished" })
}
"#;

fn timeout_settings(ms: u64) -> crate::ServerSettings {
    crate::ServerSettings {
        request_timeout: Some(Duration::from_millis(ms)),
        ..crate::ServerSettings::default()
    }
}

fn marker_file(name: &str) -> std::path::PathBuf {
    let path =
        std::env::temp_dir().join(format!("rsc_request_timeout_{name}_{}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

#[tokio::test]
async fn request_within_its_time_limit_is_answered() {
    let addr = serve_program_with(SLOW_THEN_WRITE, timeout_settings(2000)).await;
    let file = marker_file("within");
    let answer = raw(
        &addr,
        &format!(
            "GET /0?file={} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
            file.display()
        ),
    )
    .await;
    let written = std::fs::remove_file(&file).is_ok();

    assert!(answer.starts_with("HTTP/1.1 200") && written, "{answer}");
}

#[tokio::test]
async fn request_past_its_time_limit_is_answered_503() {
    let addr = serve_program_with(SLOW_THEN_WRITE, timeout_settings(100)).await;
    let file = marker_file("past");
    let answer = raw(
        &addr,
        &format!(
            "GET /400?file={} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
            file.display()
        ),
    )
    .await;

    assert!(
        answer.starts_with("HTTP/1.1 503")
            && answer.ends_with("{\"error\":\"the request took too long\"}"),
        "{answer}"
    );
}

#[tokio::test]
async fn request_past_its_time_limit_stops_at_its_next_capability_call() {
    let addr = serve_program_with(SLOW_THEN_WRITE, timeout_settings(100)).await;
    let file = marker_file("stopped");
    raw(
        &addr,
        &format!(
            "GET /300?file={} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
            file.display()
        ),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(800)).await;

    assert!(!file.exists());
}

#[test]
fn request_timeout_is_read_in_milliseconds() {
    let args = ["--request-timeout".to_string(), "250".to_string()];

    assert_eq!(
        crate::ServerSettings::from_args_and_env(&args)
            .unwrap()
            .request_timeout,
        Some(Duration::from_millis(250))
    );
}

#[test]
fn request_timeout_of_zero_is_refused() {
    let args = ["--request-timeout".to_string(), "0".to_string()];

    assert!(crate::ServerSettings::from_args_and_env(&args).is_err());
}

#[test]
fn request_timeout_that_is_not_a_number_is_refused() {
    let args = ["--request-timeout".to_string(), "30s".to_string()];

    assert!(crate::ServerSettings::from_args_and_env(&args).is_err());
}

#[tokio::test]
async fn request_that_keeps_calling_capabilities_past_its_time_limit_is_answered_503() {
    let src = r#"
use std/http::{Request, Response, Error}
use std/clock::{Clock}

pub fn routes(req: Request) -> Result<Response, Error> !Clock {
    var total = 0
    for _ in 0..1000000000 {
        total = total + Clock.unix_ms() % 2
    }
    Ok(Response { status: 200, body: "${total}" })
}
"#;
    let addr = serve_program_with(src, timeout_settings(50)).await;
    let answer = raw(
        &addr,
        "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    )
    .await;

    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
}

#[tokio::test]
async fn transaction_of_a_request_past_its_time_limit_is_not_committed() {
    let database = std::env::temp_dir().join(format!(
        "rsc_request_timeout_transaction_{}.db",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&database);
    rusqlite::Connection::open(&database)
        .unwrap()
        .execute("CREATE TABLE t (n INTEGER)", [])
        .unwrap();
    let src = r#"
use std/http::{Request, Response, Error}
use std/clock::{Clock}
use std/sql::{Sql}

fn insert_slowly() -> Result<Int, Error> !Sql, !Clock {
    Sql.execute("INSERT INTO t (n) VALUES (1)")?
    Clock.sleep_ms(300)
    Ok(1)
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql, !Clock {
    let n = Sql.transaction(insert_slowly)?
    Ok(Response { status: 200, body: "${n}" })
}
"#;
    let program = compile(src);
    let path = database.clone();
    let make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync> = Arc::new(move || {
        let mut vm = Vm::from_arc(Arc::clone(&program));
        attach_std_leafs(&mut vm, SqlState::open_file(&path)?);
        Ok(vm)
    });
    let addr = serve_vms_with(make_vm, timeout_settings(100)).await;
    raw(
        &addr,
        "GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let rows: i64 = rusqlite::Connection::open(&database)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM t", [], |row| row.get(0))
        .unwrap();
    let _ = std::fs::remove_file(&database);

    assert_eq!(rows, 0);
}

const UPSTREAM_ROUTES: &str = r#"
use std/http::{Method, Request, Response, Error, SseEvent}

pub fn routes(req: Request) -> Result<Response, Error> {
    match req.segments {
        ["v1", "echo"] => Ok(http::text("${req.method} ${req.path} ${req.query_all} host=${req.headers["host"] ?? "-"} x=${req.headers["x-a"] ?? "-"} body=${req.body}")),
        ["v1", "moved"] => Ok(http::redirect("/v1/landing")),
        ["v1", "who"] => Ok(http::text("for=${req.headers["x-forwarded-for"] ?? "-"} host=${req.headers["x-forwarded-host"] ?? "-"} proto=${req.headers["x-forwarded-proto"] ?? "-"}")),
        ["v1", "stream"] => Ok(http::sse_stream(tick)),
        _ => Ok(http::not_found()),
    }
}

fn tick(t: Int) -> SseEvent? {
    if t < 2 { Some(SseEvent { data: "t${t}" }) } else { None }
}
"#;

/// A server whose every request goes on to `upstream` below `/v1`.
async fn proxy_to(upstream: &str) -> String {
    serve(
        &r#"
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    Http.send(http::forward(req, "http://UPSTREAM/v1/"))
}
"#
        .replace("UPSTREAM", upstream),
    )
    .await
}

#[tokio::test]
async fn forward_sends_method_path_query_body_and_headers_on_without_the_host() {
    let upstream = serve(UPSTREAM_ROUTES).await;
    let proxy = proxy_to(&upstream).await;

    let answer = raw(
        &proxy,
        "POST /echo?a=1&a=2 HTTP/1.1\r\nHost: proxy.test\r\nX-A: 7\r\nConnection: close, x-a\r\nContent-Length: 5\r\n\r\nhello",
    )
    .await;

    assert!(
        answer.ends_with(&format!(
            r#"Method::Post /v1/echo {{"a": ["1", "2"]}} host={upstream} x=- body=hello"#
        )),
        "{answer}"
    );
}

#[tokio::test]
async fn forward_adds_the_client_address_host_and_scheme() {
    let proxy = proxy_to(&serve(UPSTREAM_ROUTES).await).await;

    let answer = raw(
        &proxy,
        "GET /who HTTP/1.1\r\nHost: shop.test\r\nX-Forwarded-For: 203.0.113.9\r\nConnection: close\r\n\r\n",
    )
    .await;

    assert!(
        answer.ends_with("for=203.0.113.9, 127.0.0.1 host=shop.test proto=http"),
        "{answer}"
    );
}

#[tokio::test]
async fn forward_passes_a_redirect_back_instead_of_following_it() {
    let proxy = proxy_to(&serve(UPSTREAM_ROUTES).await).await;

    let answer = get(&proxy, "/moved").await;

    assert!(
        answer.starts_with("HTTP/1.1 302") && answer.contains("location: /v1/landing"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_streamed_answer_passes_through_a_proxy_whole() {
    let proxy = proxy_to(&serve(UPSTREAM_ROUTES).await).await;

    let answer = get(&proxy, "/stream").await;

    assert!(
        answer.ends_with("data: t0\n\nevent: message\ndata: t1\n\n"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_proxy_whose_server_is_down_answers_500() {
    let (down, listener) = silent_server();
    drop(listener);
    let proxy = proxy_to(&down).await;

    let answer = get(&proxy, "/echo").await;

    assert!(answer.starts_with("HTTP/1.1 500"), "{answer}");
}

/// A server whose every request goes through `Http.proxy` to `upstream`.
async fn streaming_proxy_to(upstream: &str) -> String {
    serve(
        &r#"
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    Ok(Http.proxy(req, "http://UPSTREAM/v1/").with_header("x-via", "proxy"))
}
"#
        .replace("UPSTREAM", upstream),
    )
    .await
}

/// A server that answers its first request with `head`, then writes each
/// of `chunks` after waiting its delay, and closes.
fn scripted_server(head: &'static str, chunks: Vec<(Duration, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request);
        stream.write_all(head.as_bytes()).unwrap();
        for (delay, chunk) in chunks {
            std::thread::sleep(delay);
            if stream.write_all(&chunk).is_err() {
                return;
            }
        }
    });
    addr
}

#[tokio::test]
async fn proxy_sends_the_first_event_before_the_server_there_ends() {
    let upstream = scripted_server(
        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n",
        vec![
            (Duration::ZERO, b"data: first\n\n".to_vec()),
            (Duration::from_secs(3), b"data: second\n\n".to_vec()),
        ],
    );
    let proxy = streaming_proxy_to(&upstream).await;

    let first = tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(&proxy).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
            .write_all(b"GET /events HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .unwrap();
        let started = std::time::Instant::now();
        let mut seen = Vec::new();
        let mut chunk = [0u8; 1024];
        while !String::from_utf8_lossy(&seen).contains("data: first") {
            let n = stream.read(&mut chunk).unwrap();
            assert!(n > 0, "{}", String::from_utf8_lossy(&seen));
            seen.extend_from_slice(&chunk[..n]);
        }
        (
            started.elapsed(),
            String::from_utf8_lossy(&seen).into_owned(),
        )
    })
    .await
    .unwrap();

    assert!(
        first.0 < Duration::from_secs(2) && first.1.contains("x-via: proxy"),
        "{first:?}"
    );
}

#[tokio::test]
async fn proxy_passes_a_large_body_through_whole() {
    let body = (0..4_000_000u32)
        .map(|i| b'a' + (i % 26) as u8)
        .collect::<Vec<u8>>();
    let head: &'static str = Box::leak(
        format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/octet-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        )
        .into_boxed_str(),
    );
    let upstream = scripted_server(head, vec![(Duration::ZERO, body.clone())]);
    let proxy = streaming_proxy_to(&upstream).await;

    let answer = tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(&proxy).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
            .write_all(b"GET /big HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        answer
    })
    .await
    .unwrap();
    let start = answer
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(0, |p| p + 4);

    assert!(
        answer[start..] == body[..],
        "{} bytes",
        answer.len() - start
    );
}

#[tokio::test]
async fn proxy_passes_status_headers_and_redirects_of_the_server_back() {
    let proxy = streaming_proxy_to(&serve(UPSTREAM_ROUTES).await).await;

    let answer = get(&proxy, "/moved").await;

    assert!(
        answer.starts_with("HTTP/1.1 302") && answer.contains("location: /v1/landing"),
        "{answer}"
    );
}

#[tokio::test]
async fn proxy_sends_the_request_on_with_the_forwarded_headers() {
    let proxy = streaming_proxy_to(&serve(UPSTREAM_ROUTES).await).await;

    let answer = raw(
        &proxy,
        "GET /who HTTP/1.1\r\nHost: shop.test\r\nConnection: close\r\n\r\n",
    )
    .await;

    assert!(
        answer.ends_with("for=127.0.0.1 host=shop.test proto=http"),
        "{answer}"
    );
}

#[tokio::test]
async fn proxy_whose_server_is_down_answers_502() {
    let (down, listener) = silent_server();
    drop(listener);
    let proxy = streaming_proxy_to(&down).await;

    let answer = get(&proxy, "/echo").await;

    assert!(answer.starts_with("HTTP/1.1 502"), "{answer}");
}

fn gzipped(text: &str) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(text.as_bytes()).unwrap();
    encoder.finish().unwrap()
}

/// A server that answers its first request with `body` gzip-encoded.
fn gzip_server(body: &[u8]) -> String {
    let head: &'static str = Box::leak(
        format!(
            "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-encoding: gzip\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            body.len()
        )
        .into_boxed_str(),
    );
    scripted_server(head, vec![(Duration::ZERO, body.to_vec())])
}

#[tokio::test]
async fn proxy_passes_a_gzip_body_on_as_the_server_encoded_it() {
    let body = gzipped("hello, compressed world");
    let proxy = streaming_proxy_to(&gzip_server(&body)).await;

    let answer = tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(&proxy).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
            .write_all(
                b"GET /z HTTP/1.1\r\nHost: x\r\nAccept-Encoding: gzip\r\nConnection: close\r\n\r\n",
            )
            .unwrap();
        let mut answer = Vec::new();
        let _ = stream.read_to_end(&mut answer);
        answer
    })
    .await
    .unwrap();
    let start = answer
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(0, |p| p + 4);
    let head = String::from_utf8_lossy(&answer[..start]).to_ascii_lowercase();

    assert!(
        head.contains("content-encoding: gzip") && answer[start..] == body[..],
        "{head}"
    );
}

#[tokio::test]
async fn send_decodes_a_gzip_body() {
    let addr = gzip_server(&gzipped("hello, compressed world"));
    let src = r#"
use std/http::{Http, ClientRequest}

pub fn main() !Http {
    match Http.send(ClientRequest { url: "http://ADDR/z" }) {
        Ok(res) => println("${res.body} ${res.headers["content-encoding"] ?? "none"}"),
        Err(e) => println("error ${e.message}"),
    }
}
"#;

    assert_eq!(client(src, &addr).await, "hello, compressed world none");
}

/// A server that answers its first request `200` and hands what it
/// received over `received`, header names lowercase.
fn recording_server() -> (String, std::sync::mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (sender, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = stream.read(&mut chunk).unwrap_or(0);
            request.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&request).into_owned();
            if let Some(end) = text.find("\r\n\r\n") {
                let length = text[..end]
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length: ")
                            .map(|n| n.trim().parse::<usize>().unwrap())
                    })
                    .unwrap_or(0);
                if n == 0 || request.len() >= end + 4 + length {
                    break;
                }
            } else if n == 0 {
                break;
            }
        }
        let _ =
            stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        let text = String::from_utf8_lossy(&request).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let mut lines = head.split("\r\n");
        let mut normalized = format!("{}\r\n", lines.next().unwrap_or_default());
        for line in lines {
            let (name, value) = line.split_once(": ").unwrap_or((line, ""));
            normalized.push_str(&format!("{}: {value}\r\n", name.to_ascii_lowercase()));
        }
        normalized.push_str("\r\n");
        normalized.push_str(body);
        let _ = sender.send(normalized);
    });
    (addr, received)
}

#[tokio::test]
async fn dump_client_request_is_what_send_writes() {
    let (addr, received) = recording_server();
    let src = r#"
use std/http::{Http, ClientRequest, Method}
use std/text

pub fn main() !Http {
    let req = ClientRequest { method: Method::Put, url: "http://user:pw@ADDR/items?q=a%20b", body: Bytes.from_utf8("hello"), headers: { "x-trace": "7" } }
    print(http::dump_client_request(req))
    let _ = Http.send(req)
}
"#;

    let dumped = client(src, &addr).await;
    let sent = received.recv_timeout(Duration::from_secs(5)).unwrap();

    assert_eq!(dumped, sent);
}

/// A server that reads one request, tells `first_body_byte` as soon as a
/// byte of its body came, and answers with how many body bytes it got.
fn counting_upstream(first_body_byte: std::sync::mpsc::Sender<()>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut seen = Vec::new();
        let mut chunk = [0u8; 4096];
        let mut told = false;
        loop {
            let head_end = seen.windows(4).position(|w| w == b"\r\n\r\n");
            if let Some(end) = head_end {
                let head = String::from_utf8_lossy(&seen[..end]).to_ascii_lowercase();
                let length: usize = head
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length:"))
                    .and_then(|value| value.trim().parse().ok())
                    .unwrap_or(0);
                let body = seen.len() - end - 4;
                if body > 0 && !told {
                    told = true;
                    let _ = first_body_byte.send(());
                }
                if body >= length {
                    let text = body.to_string();
                    let answer = format!(
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}",
                        text.len()
                    );
                    let _ = stream.write_all(answer.as_bytes());
                    return;
                }
            }
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => seen.extend_from_slice(&chunk[..n]),
            }
        }
    });
    addr
}

#[tokio::test]
async fn proxy_sends_the_body_on_before_the_client_has_sent_it_all() {
    let (first_body_byte, came) = std::sync::mpsc::channel();
    let proxy = streaming_proxy_to(&counting_upstream(first_body_byte)).await;

    let (came_early, answer) = tokio::task::spawn_blocking(move || {
        let mut stream = std::net::TcpStream::connect(&proxy).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream
            .write_all(b"POST /up HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 10\r\n\r\nfirst")
            .unwrap();
        let came_early = came.recv_timeout(Duration::from_secs(5)).is_ok();
        stream.write_all(b"-last").unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        (came_early, answer)
    })
    .await
    .unwrap();

    assert!(came_early && answer.ends_with("\r\n\r\n10"), "{answer}");
}

#[tokio::test]
async fn proxy_refuses_a_streamed_body_over_the_limit() {
    let upstream = serve(UPSTREAM_ROUTES).await;
    let proxy = serve_program_with(
        &r#"
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    Ok(Http.proxy(req, "http://UPSTREAM/v1/"))
}
"#
        .replace("UPSTREAM", &upstream),
        crate::ServerSettings {
            body_limit: 4,
            ..crate::ServerSettings::default()
        },
    )
    .await;

    let answer = raw(
        &proxy,
        "POST /echo HTTP/1.1\r\nHost: x\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n",
    )
    .await;

    assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
}

#[tokio::test]
async fn a_route_that_reads_the_body_and_then_proxies_sends_it_whole() {
    let upstream = serve(UPSTREAM_ROUTES).await;
    let proxy = serve(
        &r#"
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    let size = req.body.len()
    Ok(Http.proxy(req, "http://UPSTREAM/v1/").with_header("x-size", "${size}"))
}
"#
        .replace("UPSTREAM", &upstream),
    )
    .await;

    let answer = raw(
        &proxy,
        "POST /echo HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 5\r\n\r\nhello",
    )
    .await;

    assert!(
        answer.contains("x-size: 5") && answer.ends_with("body=hello"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_route_still_reads_the_body_it_proxied() {
    let upstream = serve(UPSTREAM_ROUTES).await;
    let proxy = serve(
        &r#"
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    let answer = Http.proxy(req, "http://UPSTREAM/v1/")
    Ok(answer.with_header("x-body", req.body))
}
"#
        .replace("UPSTREAM", &upstream),
    )
    .await;

    let answer = raw(
        &proxy,
        "POST /echo HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 5\r\n\r\nhello",
    )
    .await;

    assert!(
        answer.contains("x-body: hello") && answer.ends_with("body=hello"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_body_read_on_demand_compares_and_encodes_as_before() {
    let addr = serve(
        r#"
use std/http::{Request, Response, Error}
use std/json

pub fn routes(req: Request) -> Result<Response, Error> {
    let copy = Request { ...req, path: "/other" }
    let same = copy.raw_body == Bytes.from_utf8("hello")
    Ok(http::text("${same} ${json::encode(copy.body)} ${req == req}"))
}
"#,
    )
    .await;

    let answer = raw(
        &addr,
        "POST / HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 5\r\n\r\nhello",
    )
    .await;

    assert!(answer.ends_with("true \"hello\" true"), "{answer}");
}

#[tokio::test]
async fn a_chunked_body_over_the_limit_is_refused_when_the_route_never_reads_it() {
    let addr = serve_program_with(
        r#"
use std/http::{Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> {
    Ok(http::text("ignored ${req.path}"))
}
"#,
        crate::ServerSettings {
            body_limit: 4,
            ..crate::ServerSettings::default()
        },
    )
    .await;

    let answer = raw(
        &addr,
        "POST / HTTP/1.1\r\nHost: x\r\nConnection: close\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n3\r\ndef\r\n0\r\n\r\n",
    )
    .await;

    assert!(answer.starts_with("HTTP/1.1 400"), "{answer}");
}

/// Serves `routes` of `src` with a request time limit of two seconds.
async fn serve_with_a_time_limit(src: &str) -> String {
    serve_program_with(
        src,
        crate::ServerSettings {
            request_timeout: Some(Duration::from_secs(2)),
            ..crate::ServerSettings::default()
        },
    )
    .await
}

#[tokio::test]
async fn a_route_with_a_time_limit_reads_the_body() {
    let addr = serve_with_a_time_limit(ECHO_LENGTH).await;

    let answer = raw(
        &addr,
        "POST / HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 5\r\n\r\nhello",
    )
    .await;

    assert!(answer.ends_with("got 5"), "{answer}");
}

#[tokio::test]
async fn a_proxy_with_a_time_limit_sends_the_body_on() {
    let upstream = serve(UPSTREAM_ROUTES).await;
    let proxy = serve_with_a_time_limit(
        &r#"
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    Ok(Http.proxy(req, "http://UPSTREAM/v1/"))
}
"#
        .replace("UPSTREAM", &upstream),
    )
    .await;

    let answer = raw(
        &proxy,
        "POST /echo HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 5\r\n\r\nhello",
    )
    .await;

    assert!(answer.ends_with("body=hello"), "{answer}");
}

#[tokio::test]
async fn a_body_that_stalls_past_the_time_limit_is_answered_503() {
    let addr = serve_with_a_time_limit(ECHO_LENGTH).await;

    let answer = raw(
        &addr,
        "POST / HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: 5\r\n\r\nhe",
    )
    .await;

    assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");
}
