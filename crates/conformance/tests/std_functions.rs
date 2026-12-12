//! What a standard module does without touching the outside world is a
//! function of the module, called through it with `::`: `http::json(...)`,
//! `crypto::hash(...)`, `json::decode<T>(...)`. A call on a capability
//! (`Http.get(...)`) always has an effect. The former spellings on the
//! capability are one error each whose help shows the call to write.

use rsc_conformance::{ProjectFixture, check_source, run_source, run_test_source};

fn messages(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn only_help(source: &str) -> String {
    let mut helps: Vec<String> = check_source(source)
        .into_iter()
        .map(|diagnostic| diagnostic.help.unwrap_or_default())
        .collect();
    assert_eq!(helps.len(), 1, "{:?}", messages(source));
    helps.remove(0)
}

fn message_and_help(source: &str) -> (Vec<String>, String) {
    (messages(source), only_help(source))
}

fn project_messages(project: &ProjectFixture) -> Vec<String> {
    project
        .check()
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

const APP_MANIFEST: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n";

#[test]
fn functions_of_the_standard_modules_run() {
    let source = r#"
use std/http::{Request, Response}
use std/json
use std/crypto

struct Degree {
    id: Int,
    title: String,
}

fn page(req: Request) -> Response {
    let title = req.query["title"] ?? "none"
    let raw = json::encode(Degree { id: 1, title: title })
    match json::decode<Degree>(raw) {
        Ok(degree) => http::json(degree, 201),
        Err(error) => http::bad_request(error.message),
    }
}

pub fn main() {
    let res = page(Request.get("/degrees?title=Law"))
    let digest = crypto::hash(Bytes.from_utf8("a"))
    println("${res.status} ${res.body} ${digest.len()} ${http::not_found().status}")
}
"#;

    assert_eq!(
        run_source(source),
        Ok("201 {\"id\":1,\"title\":\"Law\"} 32 404".to_string())
    );
}

#[test]
fn function_of_a_standard_module_is_passed_as_a_value() {
    let source = r#"
use std/crypto
use std/list

pub fn main() {
    println("${[Bytes.from_utf8("a"), Bytes.from_utf8("b")].group_by(crypto::hash).len()}")
}
"#;

    assert_eq!(run_source(source), Ok("2".to_string()));
}

#[test]
fn variable_may_have_the_name_of_a_standard_module() {
    let source = r#"
use std/json

pub fn main() {
    let json = json::encode([1, 2])
    println("${json.len()}")
}
"#;

    assert_eq!(run_source(source), Ok("5".to_string()));
}

#[test]
fn method_named_like_a_moved_function_stays_legal_on_a_type_of_the_program() {
    let source = r#"
struct Page {
    title: String,
}

impl Page {
    fn json(self) -> String {
        "{\"title\":\"${self.title}\"}"
    }
}

pub fn main() {
    println(Page { title: "Home" }.json())
}
"#;

    assert_eq!(run_source(source), Ok("{\"title\":\"Home\"}".to_string()));
}

#[test]
fn capability_of_the_program_with_the_name_of_a_standard_one_keeps_its_methods() {
    let source = r#"
pub capability Crypto {
    fn sha256(input: String) -> String
}

fn digest(raw: String) -> String !Crypto {
    Crypto.sha256(raw)
}

test "the program's own capability is replaced" {
    let found = mock Crypto {
        sha256(input) => "x${input}"
    } in {
        digest("a")
    }
    assert_eq(found, "xa")
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn json_stays_the_type_of_a_value_of_unknown_shape() {
    let source = r#"
use std/json::{Json, Error}

fn parsed(raw: String) -> Result<Json, Error> {
    json::parse(raw)
}

pub fn main() {
    println("${parsed("{\"n\": 1}") != Err(Error { message: "x" })}")
}
"#;

    assert_eq!(run_source(source), Ok("true".to_string()));
}

#[test]
fn capability_in_the_braces_without_a_use_of_it_is_accepted() {
    let source = r#"
use std/http::{Http, Response}

pub fn page() -> Response {
    http::text("ok")
}
"#;

    assert_eq!(messages(source), Vec::<String>::new());
}

#[test]
fn capability_method_declared_without_an_effect_still_requires_its_capability() {
    let source = r#"
capability Store {
    fn size() -> Int
    fn put(key: String) -> Int
}

fn count() -> Int {
    Store.size()
}
"#;

    assert_eq!(
        messages(source),
        vec![
            "function `count` uses capability `Store`, which requires `!Store` in its signature"
                .to_string()
        ]
    );
}

#[test]
fn static_file_reads_from_disk_and_requires_the_http_effect() {
    let source = r#"
use std/http::{Http, Request, Response}

pub fn logo() -> Response {
    Http.static_file("./web", Request.get("/logo.png")) ?? http::not_found()
}
"#;

    assert_eq!(
        messages(source),
        vec![
            "function `logo` uses capability `Http`, which requires `!Http` in its signature"
                .to_string()
        ]
    );
}

#[test]
fn static_file_is_replaced_by_a_mock_of_http() {
    let output = run_test_source(
        r#"
use std/http::{Http, Request, Response}

fn logo() -> Response !Http {
    Http.static_file("./web", Request.get("/logo.png")) ?? http::not_found()
}

test "static file" {
    let body = mock Http {
        static_file(_dir, _req) => Some(http::text("mocked"))
    } in {
        logo().body_text()
    }
    println(body)
}
"#,
    );

    assert_eq!(output, Ok("mocked".into()));
}

#[test]
fn effect_of_a_capability_method_is_still_required() {
    let source = r#"
use std/http::{Http, Response, Error}

pub fn fetch() -> Result<Response, Error> {
    Http.get("http://example.test")
}
"#;

    assert_eq!(
        messages(source),
        vec![
            "function `fetch` uses capability `Http`, which requires `!Http` in its signature"
                .to_string()
        ]
    );
}

#[test]
fn function_called_on_the_http_capability_shows_the_module_call() {
    let source = r#"
use std/http::{Http, Response}

struct Degree {
    id: Int,
}

pub fn page(body: Degree) -> Response {
    Http.json(body, 201)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec![
                "`json` is a function of the module `std/http`, not a method of `Http`"
                    .to_string()
            ],
            "write `http::json(body, 201)`: a function without an effect is called through its module".to_string()
        )
    );
}

#[test]
fn every_function_that_moved_out_of_http_is_reported_on_the_capability() {
    let functions = [
        "json",
        "html",
        "text",
        "bytes",
        "sse",
        "sse_stream",
        "parse_query",
        "parse_multipart",
        "bad_request",
        "not_found",
        "redirect",
    ];

    let reported: Vec<&str> = functions
        .into_iter()
        .filter(|function| {
            let source = format!(
                "use std/http::{{Http}}\n\npub fn probe() {{\n    let _ = Http.{function}()\n}}\n"
            );
            messages(&source).first()
                == Some(&format!(
                    "`{function}` is a function of the module `std/http`, not a method of `Http`"
                ))
        })
        .collect();

    assert_eq!(reported, functions);
}

#[test]
fn function_called_on_the_crypto_capability_shows_the_import_too() {
    let source = r#"
pub fn digest(raw: Bytes) -> Bytes {
    Crypto.hash(raw)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec![
                "`hash` is a function of the module `std/crypto`, not a method of `Crypto`"
                    .to_string()
            ],
            "write `crypto::hash(raw)` after `use std/crypto`: a function without an effect is called through its module".to_string()
        )
    );
}

#[test]
fn every_function_that_moved_out_of_crypto_is_reported_on_the_capability() {
    let functions = ["hash", "hmac", "verify_password"];

    let reported: Vec<&str> = functions
        .into_iter()
        .filter(|function| {
            let source = format!(
                "use std/crypto::{{Crypto}}\n\npub fn probe() {{\n    let _ = Crypto.{function}()\n}}\n"
            );
            messages(&source).first()
                == Some(&format!(
                    "`{function}` is a function of the module `std/crypto`, not a method of `Crypto`"
                ))
        })
        .collect();

    assert_eq!(reported, functions);
}

#[test]
fn function_called_on_the_json_type_keeps_its_type_argument_in_the_help() {
    let source = r#"
use std/json::{Json, Error}

struct Degree {
    id: Int,
}

pub fn read(raw: String) -> Result<Degree, Error> {
    Json.decode<Degree>(raw)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec![
                "`decode` is a function of the module `std/json`, not a method of `Json`"
                    .to_string()
            ],
            "write `json::decode<Degree>(raw)`: a function without an effect is called through its module".to_string()
        )
    );
}

#[test]
fn every_function_of_json_is_reported_on_the_type() {
    let functions = ["encode", "decode", "parse"];

    let reported: Vec<&str> = functions
        .into_iter()
        .filter(|function| {
            let source = format!(
                "use std/json\n\npub fn probe() {{\n    let _ = Json.{function}(\"1\")\n}}\n"
            );
            messages(&source).first()
                == Some(&format!(
                    "`{function}` is a function of the module `std/json`, not a method of `Json`"
                ))
        })
        .collect();

    assert_eq!(reported, functions);
}

#[test]
fn help_for_an_argument_that_is_no_name_leaves_the_arguments_out() {
    let source = r#"
use std/http::{Response}
use std/list

pub fn page(ids: List<Int>) -> Response {
    Http.json(ids.sort_by_key(fn(id) { id }))
}
"#;

    assert_eq!(
        only_help(source),
        "write `http::json(...)`: a function without an effect is called through its module"
    );
}

#[test]
fn call_into_a_standard_module_that_is_not_imported_names_the_use_line() {
    let source = r#"
pub fn digest(raw: Bytes) -> Bytes {
    crypto::hash(raw)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["module `std/crypto` is not imported in this file".to_string()],
            "add `use std/crypto` at the top of the file; `crypto::hash(...)` then calls the function".to_string()
        )
    );
}

#[test]
fn missing_import_is_reported_once_per_module() {
    let source = r#"
pub fn digests(raw: Bytes) -> Int {
    let first = crypto::hash(raw)
    let second = crypto::hmac(raw, raw)
    first.len() + second.len()
}
"#;

    assert_eq!(messages(source).len(), 1);
}

#[test]
fn capability_method_called_through_the_module_points_to_the_capability() {
    let source = r#"
use std/http::{Response, Error, Http}

pub fn fetch(url: String) -> Result<Response, Error> !Http {
    http::get(url)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec![
                "`get` is a method of the capability `Http`, not a function of the module `std/http`"
                    .to_string()
            ],
            "write `Http.get(url)`: what touches the outside world is called on its capability"
                .to_string()
        )
    );
}

#[test]
fn unknown_function_of_a_standard_module_lists_what_it_has() {
    let source = r#"
use std/crypto

pub fn digest(raw: Bytes) -> Bytes {
    crypto::hasj(raw)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["module `std/crypto` has no function `hasj`".to_string()],
            "did you mean `crypto::hash`? `std/crypto` has the functions `checksum`, `constant_time_equal`, `create_certificate`, `create_crl`, `create_csr`, `crl_issued_by`, `decrypt`, `hash`, `hkdf`, `hmac`, `issued_by`, `open`, `parse_certificate`, `parse_crl`, `parse_csr`, `parse_private_key`, `parse_public_key`, `pbkdf2`, `public_key`, `shake`, `shared_secret`, `system_roots`, `verify`, `verify_chain` and `verify_password`".to_string()
        )
    );
}

#[test]
fn call_through_a_standard_module_without_functions_points_to_its_capability() {
    let source = r#"
use std/clock::{Clock}

pub fn stamp() -> Int !Clock {
    clock::unix_ms()
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec![
                "`unix_ms` is a method of the capability `Clock`, not a function of the module `std/clock`"
                    .to_string()
            ],
            "write `Clock.unix_ms()`: what touches the outside world is called on its capability"
                .to_string()
        )
    );
}

#[test]
fn function_in_the_braces_of_a_standard_module_is_called_through_the_module() {
    let source = r#"
use std/http::{Response, json}

pub fn page() -> Response {
    http::json(1)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["`json` is a function: a function is not imported by name".to_string()],
            "call it through its module: `use std/http::{Response}` and then `http::json(...)`; the braces of a `use` line hold types and capabilities, never functions".to_string()
        )
    );
}

#[test]
fn dot_after_a_standard_module_points_to_the_double_colon() {
    let source = r#"
use std/http::{Response}

pub fn page() -> Response {
    http.text("ok")
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["`http` is a module: its functions are called with `::`".to_string()],
            "write `http::text(...)`; `use std/http` imports the module".to_string()
        )
    );
}

#[test]
fn wrong_number_of_arguments_names_the_function_through_its_module() {
    let source = r#"
use std/http::{Response}

pub fn page() -> Response {
    http::json(1, 2, 3)
}
"#;

    assert_eq!(
        messages(source),
        vec!["`http::json` expects 1 to 2 arguments, found 3".to_string()]
    );
}

#[test]
fn mock_arm_for_a_function_of_the_module_is_not_a_method_of_the_capability() {
    let source = r#"
use std/http::{Http, Response}

test "a page" {
    let status = mock Http {
        json(data, status) => http::text("x")
    } in {
        http::text("y").status
    }
    assert_eq(status, 200)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec![
                "`json` is a function of the module `std/http`, not a method of the capability `Http`"
                    .to_string()
            ],
            "only the methods of a capability can be replaced in a test; a function of a module is called as it is".to_string()
        )
    );
}

#[test]
fn mock_of_a_standard_module_names_its_capability() {
    let source = r#"
use std/http::{Response}

test "a page" {
    let status = mock http {
        json(data, status) => http::text("x")
    } in {
        http::text("y").status
    }
    assert_eq(status, 200)
}
"#;

    assert_eq!(
        message_and_help(source),
        (
            vec!["`http` is a module, not a capability".to_string()],
            "only the methods of a capability can be replaced in a test, as in `mock Http { ... } in { ... }`; a function of a module is called as it is".to_string()
        )
    );
}

#[test]
fn file_of_a_project_imports_the_standard_module_it_calls_into() {
    let project = ProjectFixture::new(&[
        ("app/rsc.toml", APP_MANIFEST),
        (
            "app/src/main.rsx",
            "use std/json\nuse codec\n\npub fn demo() -> String {\n    \"${json::encode(1)} ${codec::packed(2)}\"\n}\n",
        ),
        (
            "app/src/codec/pack.rsx",
            "pub fn packed(n: Int) -> String {\n    json::encode([n])\n}\n",
        ),
    ]);

    assert_eq!(
        project_messages(&project),
        vec!["module `std/json` is not imported in this file".to_string()]
    );
}

#[test]
fn former_spelling_in_a_module_of_a_project_is_one_error() {
    let project = ProjectFixture::new(&[
        ("app/rsc.toml", APP_MANIFEST),
        (
            "app/src/main.rsx",
            "use web\n\npub fn demo() -> Int {\n    web::page(\"x\").status\n}\n",
        ),
        (
            "app/src/web/pages.rsx",
            "use std/http::{Response}\n\npub fn page(title: String) -> Response {\n    Http.text(title)\n}\n",
        ),
    ]);

    assert_eq!(
        project_messages(&project),
        vec!["`text` is a function of the module `std/http`, not a method of `Http`".to_string()]
    );
}

#[test]
fn dot_after_a_standard_module_in_a_project_points_to_the_double_colon() {
    let project = ProjectFixture::new(&[
        ("app/rsc.toml", APP_MANIFEST),
        (
            "app/src/main.rsx",
            "use std/json\n\npub fn demo() -> String {\n    json.encode([1])\n}\n",
        ),
    ]);

    assert_eq!(
        project_messages(&project),
        vec!["`json` is a module: its functions are called with `::`".to_string()]
    );
}

#[test]
fn folder_and_standard_module_of_one_name_cannot_be_used_in_one_file() {
    let project = ProjectFixture::new(&[
        ("app/rsc.toml", APP_MANIFEST),
        (
            "app/src/main.rsx",
            "use http\nuse std/http::{Response}\n\npub fn demo() -> Int {\n    http::retries()\n}\n",
        ),
        (
            "app/src/http/client.rsx",
            "pub fn retries() -> Int {\n    3\n}\n",
        ),
    ]);

    assert_eq!(
        project_messages(&project),
        vec!["`http` names two modules in this file: `http` and `std/http`".to_string()]
    );
}

#[test]
fn folder_and_standard_module_clash_in_either_order_of_the_use_lines() {
    let project = ProjectFixture::new(&[
        ("app/rsc.toml", APP_MANIFEST),
        (
            "app/src/main.rsx",
            "use std/http::{Response}\nuse http\n\npub fn demo() -> Int {\n    http::retries()\n}\n",
        ),
        (
            "app/src/http/client.rsx",
            "pub fn retries() -> Int {\n    3\n}\n",
        ),
    ]);

    assert_eq!(
        project_messages(&project),
        vec!["`http` names two modules in this file: `std/http` and `http`".to_string()]
    );
}

#[test]
fn pure_package_calls_the_functions_of_standard_modules() {
    let project = ProjectFixture::new(&[
        (
            "app/rsc.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\ncodec = { path = \"../codec\" }\n",
        ),
        (
            "app/src/main.rsx",
            "use codec\n\npub fn main() {\n    println(codec::signed([1, 2]))\n}\n",
        ),
        (
            "codec/rsc.toml",
            "[package]\nname = \"codec\"\nversion = \"0.1.0\"\nkind = \"pure\"\n",
        ),
        (
            "codec/src/sign.rsx",
            "use std/json\nuse std/crypto\nuse std/http\n\npub fn signed(values: List<Int>) -> String {\n    let raw = json::encode(values)\n    let digest = crypto::hash(Bytes.from_utf8(raw)).to_hex()\n    \"${raw} ${digest.len()} ${http::text(raw).status}\"\n}\n",
        ),
    ]);

    assert_eq!(project.run(), Ok("[1,2] 64 200".to_string()));
}
