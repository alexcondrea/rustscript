//! Frozen `.rsx` capability & type contracts for RustScript standard Leafs
//! (`std/sql`, `std/http`, `std/json`, `std/crypto`, `std/fs`, `std/env`,
//! `std/clock`, `std/proc`, `std/log`).
//!
//! Used both by `rsc doc` to inspect standard Leaf APIs and by the compiler
//! pipeline (`preamble_for_imports`) to inject deduplicated declarations for
//! `use std/*::{...}` imports.

use rsc_diagnostics::Diagnostic;
use rsc_parser::ast::{Item, Module, UseDecl};
use rsc_parser::{NOT_AN_IMPORT_HELP, not_an_import_message, parse_source};

const ERROR_DECL: &str = r#"pub struct Error {
    pub message: String,
}"#;

const SQL_CONTRACT_BODY: &str = r#"pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
}"#;

const HTTP_CONTRACT_BODY: &str = r#"pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Options,
    Head,
}

pub struct Request {
    pub method: Method,
    pub path: String,
    pub segments: List<String>,
    pub query: Map<String, String>,
    pub headers: Map<String, String>,
    pub body: String = "",
    pub raw_body: Bytes = Bytes.from_utf8(""),
}

impl Request {
    pub fn get(url: String) -> Request {
        let parts = url.split("?")
        let path = parts[0] ?? "/"
        var segments: List<String> = []
        for seg in path.split("/") {
            if !seg.is_empty() {
                segments.push(seg)
            }
        }
        Request {
            method: Method::Get,
            path: path,
            segments: segments,
            query: http::parse_query(parts[1] ?? ""),
            headers: {},
            body: "",
        }
    }

    pub fn post(url: String, body: String = "") -> Request {
        let base = Request.get(url)
        Request { ...base, method: Method::Post, body: body, raw_body: Bytes.from_utf8(body) }
    }

    pub fn with_header(self, name: String, value: String) -> Request {
        var next_headers = self.headers
        next_headers[name] = value
        Request { ...self, headers: next_headers }
    }

    pub fn accepts_html(self) -> Bool {
        let accept = self.headers["accept"] ?? self.headers["Accept"] ?? ""
        accept.contains("text/html")
    }
}

pub struct Response {
    pub status: Int = 200,
    pub headers: Map<String, String> = {},
    pub body: String = "",
    pub raw_body: Bytes? = None,
}

impl Response {
    pub fn body_text(self) -> String {
        self.body
    }

    pub fn with_header(self, name: String, value: String) -> Response {
        var next_headers = self.headers
        next_headers[name] = value
        Response { ...self, headers: next_headers }
    }
}

pub struct SseEvent {
    pub event: String = "message",
    pub data: String,
    pub id: String = "",
}

pub struct MultipartPart {
    pub name: String,
    pub filename: String? = None,
    pub content_type: String = "text/plain",
    pub text: String = "",
    pub data: Bytes,
}

pub fn json<T>(data: T, status: Int = 200) -> Response
pub fn html(markup: Html, status: Int = 200) -> Response
pub fn text(body: String, status: Int = 200) -> Response
pub fn bytes(data: Bytes, content_type: String = "application/octet-stream", status: Int = 200) -> Response
pub fn sse(events: List<SseEvent>) -> Response
pub fn sse_stream(producer: fn(Int) -> SseEvent?) -> Response
pub fn parse_query(query: String) -> Map<String, String>
pub fn parse_multipart(req: Request) -> Result<List<MultipartPart>, Error>
pub fn bad_request(message: String) -> Response
pub fn not_found(message: String = "Not found") -> Response
pub fn redirect(location: String, status: Int = 302) -> Response

pub capability Http {
    fn static_file(dir: String, req: Request) -> Response?
    fn get(url: String, headers: Map<String, String> = {}) -> Result<Response, Error>
    fn post_json<T, R>(url: String, body: T) -> Result<R, Error>
}"#;

const CRYPTO_CONTRACT_BODY: &str = r#"pub fn sha256(input: String) -> String
pub fn hmac_sha256(key: String, message: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error>
    fn random_token(bytes: Int = 32) -> String
}"#;

const FS_CONTRACT_BODY: &str = r#"pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    fn write_text(path: String, content: String) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes) -> Result<(), Error>
    fn exists(path: String) -> Bool
    fn list_dir(path: String) -> Result<List<String>, Error>
    fn create_dir_all(path: String) -> Result<(), Error>
    fn remove(path: String) -> Result<(), Error>
    fn temp_dir() -> String
}"#;

const ENV_CONTRACT_BODY: &str = r#"pub capability Env {
    fn get(key: String) -> String?
    fn require(key: String) -> Result<String, Error>
    fn args() -> List<String>
    fn cwd() -> Result<String, Error>
}"#;

const CLOCK_CONTRACT_BODY: &str = r#"pub capability Clock {
    fn now() -> DateTime
    fn unix_ms() -> Int
    fn sleep_ms(ms: Int)
}"#;

const PROC_CONTRACT_BODY: &str = r#"pub struct ProcOutput {
    pub status: Int,
    pub stdout: String,
    pub stderr: String,
}

pub capability Proc {
    fn run(program: String, args: List<String> = []) -> Result<ProcOutput, Error>
}"#;

const LOG_CONTRACT_BODY: &str = r#"pub capability Log {
    fn info(message: String, fields: Map<String, String> = {})
    fn warn(message: String, fields: Map<String, String> = {})
    fn error(message: String, fields: Map<String, String> = {})
    fn debug(message: String, fields: Map<String, String> = {})
}"#;

const SQL_FULL_CONTRACT: &str = r#"pub struct Error {
    pub message: String,
}

pub capability Sql {
    fn query<T>(sql: String, params: List<SqlParam> = []) -> Result<List<T>, Error>
    fn query_optional<T>(sql: String, params: List<SqlParam> = []) -> Result<T?, Error>
    fn execute(sql: String, params: List<SqlParam> = []) -> Result<Int, Error>
}
"#;

const HTTP_FULL_CONTRACT: &str = r#"use std/text

pub struct Error {
    pub message: String,
}

pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Options,
    Head,
}

pub struct Request {
    pub method: Method,
    pub path: String,
    pub segments: List<String>,
    pub query: Map<String, String>,
    pub headers: Map<String, String>,
    pub body: String = "",
    pub raw_body: Bytes = Bytes.from_utf8(""),
}

impl Request {
    pub fn get(url: String) -> Request {
        let parts = url.split("?")
        let path = parts[0] ?? "/"
        var segments: List<String> = []
        for seg in path.split("/") {
            if !seg.is_empty() {
                segments.push(seg)
            }
        }
        Request {
            method: Method::Get,
            path: path,
            segments: segments,
            query: http::parse_query(parts[1] ?? ""),
            headers: {},
            body: "",
        }
    }

    pub fn post(url: String, body: String = "") -> Request {
        let base = Request.get(url)
        Request { ...base, method: Method::Post, body: body, raw_body: Bytes.from_utf8(body) }
    }

    pub fn with_header(self, name: String, value: String) -> Request {
        var next_headers = self.headers
        next_headers[name] = value
        Request { ...self, headers: next_headers }
    }

    pub fn accepts_html(self) -> Bool {
        let accept = self.headers["accept"] ?? self.headers["Accept"] ?? ""
        accept.contains("text/html")
    }
}

pub struct Response {
    pub status: Int = 200,
    pub headers: Map<String, String> = {},
    pub body: String = "",
    pub raw_body: Bytes? = None,
}

impl Response {
    pub fn body_text(self) -> String {
        self.body
    }

    pub fn with_header(self, name: String, value: String) -> Response {
        var next_headers = self.headers
        next_headers[name] = value
        Response { ...self, headers: next_headers }
    }
}

pub struct SseEvent {
    pub event: String = "message",
    pub data: String,
    pub id: String = "",
}

pub struct MultipartPart {
    pub name: String,
    pub filename: String? = None,
    pub content_type: String = "text/plain",
    pub text: String = "",
    pub data: Bytes,
}

pub fn json<T>(data: T, status: Int = 200) -> Response
pub fn html(markup: Html, status: Int = 200) -> Response
pub fn text(body: String, status: Int = 200) -> Response
pub fn bytes(data: Bytes, content_type: String = "application/octet-stream", status: Int = 200) -> Response
pub fn sse(events: List<SseEvent>) -> Response
pub fn sse_stream(producer: fn(Int) -> SseEvent?) -> Response
pub fn parse_query(query: String) -> Map<String, String>
pub fn parse_multipart(req: Request) -> Result<List<MultipartPart>, Error>
pub fn bad_request(message: String) -> Response
pub fn not_found(message: String = "Not found") -> Response
pub fn redirect(location: String, status: Int = 302) -> Response

pub capability Http {
    fn static_file(dir: String, req: Request) -> Response?
    fn get(url: String, headers: Map<String, String> = {}) -> Result<Response, Error>
    fn post_json<T, R>(url: String, body: T) -> Result<R, Error>
}
"#;

const CRYPTO_FULL_CONTRACT: &str = r#"pub struct Error {
    pub message: String,
}

pub fn sha256(input: String) -> String
pub fn hmac_sha256(key: String, message: String) -> String
pub fn verify_password(password: String, hash: String) -> Bool

pub capability Crypto {
    fn hash_password(password: String) -> Result<String, Error>
    fn random_token(bytes: Int = 32) -> String
}
"#;

const JSON_FULL_CONTRACT: &str = r#"// The JSON codec, built into the compiler. `Json` is the type of a JSON
// value whose shape is not known in advance; it needs no import.
pub fn encode<T>(val: T) -> String
pub fn decode<T>(raw: String) -> Result<T, String>
pub fn parse(raw: String) -> Result<Json, String>
"#;

const FS_FULL_CONTRACT: &str = r#"pub struct Error {
    pub message: String,
}

pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    fn write_text(path: String, content: String) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes) -> Result<(), Error>
    fn exists(path: String) -> Bool
    fn list_dir(path: String) -> Result<List<String>, Error>
    fn create_dir_all(path: String) -> Result<(), Error>
    fn remove(path: String) -> Result<(), Error>
    fn temp_dir() -> String
}
"#;

const ENV_FULL_CONTRACT: &str = r#"pub struct Error {
    pub message: String,
}

pub capability Env {
    fn get(key: String) -> String?
    fn require(key: String) -> Result<String, Error>
    fn args() -> List<String>
    fn cwd() -> Result<String, Error>
}
"#;

const CLOCK_FULL_CONTRACT: &str = r#"pub capability Clock {
    fn now() -> DateTime
    fn unix_ms() -> Int
    fn sleep_ms(ms: Int)
}
"#;

const PROC_FULL_CONTRACT: &str = r#"pub struct Error {
    pub message: String,
}

pub struct ProcOutput {
    pub status: Int,
    pub stdout: String,
    pub stderr: String,
}

pub capability Proc {
    fn run(program: String, args: List<String> = []) -> Result<ProcOutput, Error>
}
"#;

const LOG_FULL_CONTRACT: &str = r#"pub capability Log {
    fn info(message: String, fields: Map<String, String> = {})
    fn warn(message: String, fields: Map<String, String> = {})
    fn error(message: String, fields: Map<String, String> = {})
    fn debug(message: String, fields: Map<String, String> = {})
}
"#;

const LIST_CONTRACT: &str = r#"impl<T> List {
    pub fn all(self, f: fn(T) -> Bool) -> Bool
    pub fn any(self, f: fn(T) -> Bool) -> Bool
    pub fn contains(self, x: T) -> Bool
    pub fn find(self, f: fn(T) -> Bool) -> T?
    pub fn fold<A>(self, init: A, f: fn(A, T) -> A) -> A
    pub fn group_by<K>(self, f: fn(T) -> K) -> Map<K, List<T>>
    pub fn is_empty(self) -> Bool
    pub fn join(self, sep: String) -> String
    pub fn sort_by(self, f: fn(T, T) -> Int) -> List<T>
    pub fn sort_by_key<K>(self, f: fn(T) -> K) -> List<T>
    pub fn sum(self) -> T
}
"#;

const MAP_CONTRACT: &str = r#"impl<K, V> Map {
    pub fn contains_key(self, key: K) -> Bool
    pub fn is_empty(self) -> Bool
    pub fn keys(self) -> List<K>
    pub fn values(self) -> List<V>
}
"#;

const TEXT_CONTRACT: &str = r#"impl String {
    pub fn chars(self) -> List<String>
    pub fn contains(self, part: String) -> Bool
    pub fn ends_with(self, end: String) -> Bool
    pub fn is_empty(self) -> Bool
    pub fn replace(self, from: String, to: String) -> String
    pub fn split(self, sep: String) -> List<String>
    pub fn starts_with(self, start: String) -> Bool
    pub fn to_lower(self) -> String
    pub fn to_upper(self) -> String
    pub fn trim(self) -> String
}
"#;

/// What tells [`crate::parse_std_preamble`] which module a function of the
/// preamble belongs to: several modules have a function of the same name
/// (`is_empty`), so the name alone does not say.
pub(crate) const SECTION_MARKER: &str = "// std/";

const STD_LEAFS: &[&str] = &[
    "std/sql",
    "std/http",
    "std/json",
    "std/crypto",
    "std/fs",
    "std/env",
    "std/clock",
    "std/proc",
    "std/log",
    "std/list",
    "std/map",
    "std/text",
];

/// Returns the list of standard Capability Leaf module paths.
pub fn list_std_leafs() -> &'static [&'static str] {
    STD_LEAFS
}

/// Returns the canonical `.rsx` contract for a standard Leaf module path.
pub fn leaf_contract(module_path: &str) -> Option<&'static str> {
    match module_path {
        "std/sql" => Some(SQL_FULL_CONTRACT),
        "std/http" => Some(HTTP_FULL_CONTRACT),
        "std/crypto" => Some(CRYPTO_FULL_CONTRACT),
        "std/json" => Some(JSON_FULL_CONTRACT),
        "std/fs" => Some(FS_FULL_CONTRACT),
        "std/env" => Some(ENV_FULL_CONTRACT),
        "std/clock" => Some(CLOCK_FULL_CONTRACT),
        "std/proc" => Some(PROC_FULL_CONTRACT),
        "std/log" => Some(LOG_FULL_CONTRACT),
        "std/list" => Some(LIST_CONTRACT),
        "std/map" => Some(MAP_CONTRACT),
        "std/text" => Some(TEXT_CONTRACT),
        _ => None,
    }
}

/// One error for every `use` line of `module` that imports neither a
/// standard module nor one of `packages` (the names under `[dependencies]`
/// of the package the file belongs to; none for a single file). Without
/// this a line such as `use std::fmt;` would pass and do nothing.
pub fn check_imports(module: &Module, packages: &[String]) -> Vec<Diagnostic> {
    module
        .items
        .iter()
        .flat_map(|item| {
            let Item::Use(import) = item else {
                return Vec::new();
            };
            let path = import.path.join("/");
            if let Some(contract) = leaf_contract(&path) {
                let (contract_module, _) = parse_source(0, contract);
                let functions: Vec<&str> = contract_module
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        Item::FnSig(sig) => Some(sig.name.as_str()),
                        _ => None,
                    })
                    .collect();
                let mut exports: Vec<Export> = exports_of(&contract_module.items)
                    .into_iter()
                    .filter(|(name, _)| !functions.contains(&name.as_str()))
                    .collect();
                if path == "std/json" {
                    // The type of a JSON value is built in and belongs to this module.
                    exports.push(("Json".to_string(), true));
                }
                return imported_name_errors(
                    import,
                    &format!("`{path}`"),
                    &path,
                    &exports,
                    &functions,
                );
            }
            let is_package = matches!(import.path.as_slice(), [name] if packages.contains(name));
            if is_package {
                return Vec::new();
            }

            let imported_name = import.symbols.last().map(String::as_str);
            let built_in_message = not_an_import_message(imported_name);
            let (message, help) = if built_in_message != not_an_import_message(None)
                || import.path == ["std"]
            {
                (built_in_message, NOT_AN_IMPORT_HELP.to_string())
            } else if import.path.first().is_some_and(|first| first == "std") {
                (
                    format!("`{path}` is not a standard module"),
                    "the standard modules are `std/sql`, `std/http`, `std/json`, `std/crypto`, `std/fs`, `std/env`, `std/clock`, `std/proc`, `std/log`, `std/list`, `std/map` and `std/text`; built-in types and functions need no import".to_string(),
                )
            } else {
                (
                    format!(
                        "`{path}` is neither a standard module nor a package this project declares"
                    ),
                    format!(
                        "{NOT_AN_IMPORT_HELP}; a package is imported by the name it has under `[dependencies]` in `rsc.toml`"
                    ),
                )
            };
            vec![Diagnostic::error("imports", message, import.span).with_help(help)]
        })
        .collect()
}

/// The public types and capabilities of every standard module, each with
/// the module that declares it and whether it is a capability. A name
/// several modules share (`Error`) is listed once per module.
pub fn std_exports() -> Vec<(String, &'static str, bool)> {
    let mut found = Vec::new();
    for &path in STD_LEAFS {
        let Some(contract) = leaf_contract(path) else {
            continue;
        };
        let (contract_module, _) = parse_source(0, contract);
        let functions: Vec<&str> = contract_module
            .items
            .iter()
            .filter_map(|item| match item {
                Item::FnSig(sig) => Some(sig.name.as_str()),
                _ => None,
            })
            .collect();
        for item in &contract_module.items {
            let (name, is_pub, is_capability) = match item {
                Item::Struct(decl) => (&decl.name, decl.is_pub, false),
                Item::Enum(decl) => (&decl.name, decl.is_pub, false),
                Item::Interface(decl) => (&decl.name, decl.is_pub, false),
                Item::Capability(decl) => (&decl.name, decl.is_pub, true),
                _ => continue,
            };
            if is_pub && !functions.contains(&name.as_str()) {
                found.push((name.clone(), path, is_capability));
            }
        }
        if path == "std/json" {
            found.push(("Json".to_string(), path, false));
        }
    }
    found
}

/// A top-level name of a module or package, and whether it is `pub`.
pub type Export = (String, bool);

/// What `items` declare at the top level: types, interfaces, capabilities
/// and functions.
pub fn exports_of(items: &[Item]) -> Vec<Export> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Struct(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Enum(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Interface(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Capability(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Fn(decl) => Some((decl.sig.name.clone(), decl.sig.is_pub)),
            Item::FnSig(sig) => Some((sig.name.clone(), sig.is_pub)),
            Item::Use(_) | Item::Impl(_) | Item::Test(_) => None,
        })
        .collect()
}

/// `owner` is how a message names the source of the import (`` `std/sql` ``,
/// ``package `tags` ``), `path` how a `use` line writes it.
fn imported_name_errors(
    import: &UseDecl,
    owner: &str,
    path: &str,
    exports: &[Export],
    functions: &[&str],
) -> Vec<Diagnostic> {
    let mut public: Vec<&str> = exports
        .iter()
        .filter(|(_, is_pub)| *is_pub)
        .map(|(name, _)| name.as_str())
        .collect();
    public.sort_unstable();
    public.dedup();
    let has = match public.as_slice() {
        [] => format!("`{path}` has no types or capabilities to import by name"),
        [only] => format!("`{path}` has `{only}`"),
        [rest @ .., last] => format!(
            "`{path}` has {} and `{last}`",
            rest.iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };

    import
        .symbols
        .iter()
        .filter(|symbol| !public.contains(&symbol.as_str()))
        .map(|symbol| {
            let is_private = exports.iter().any(|(name, _)| name == symbol);
            let built_in_message = not_an_import_message(Some(symbol));
            let (message, help) = if functions.contains(&symbol.as_str()) {
                let qualifier = path.rsplit('/').next().unwrap_or(path);
                let kept: Vec<&str> = import
                    .symbols
                    .iter()
                    .map(String::as_str)
                    .filter(|name| !functions.contains(name))
                    .collect();
                let use_line = if kept.is_empty() {
                    format!("use {path}")
                } else {
                    format!("use {path}::{{{}}}", kept.join(", "))
                };
                (
                    format!("`{symbol}` is a function: a function is not imported by name"),
                    format!(
                        "call it through its module: `{use_line}` and then `{qualifier}::{symbol}(...)`; the braces of a `use` line hold types and capabilities, never functions"
                    ),
                )
            } else if is_private {
                (
                    format!("`{symbol}` is private to {owner}"),
                    format!(
                        "only `pub` items are imported: {has}; to import `{symbol}`, declare it `pub` in the package"
                    ),
                )
            } else if built_in_message != not_an_import_message(None) {
                (
                    built_in_message,
                    format!(
                        "remove `{symbol}` from the `use` line: built-in types are always available"
                    ),
                )
            } else if public.is_empty() {
                (format!("{owner} has no item `{symbol}`"), has.clone())
            } else {
                (
                    format!("{owner} has no item `{symbol}`"),
                    format!("{has}: `use {path}::{{{}}}`", public.join(", ")),
                )
            };
            Diagnostic::error("imports", message, import.span).with_help(help)
        })
        .collect()
}

/// Inspects `use` declarations in `module` and returns deduplicated `.rsx` preamble source
/// for any imported `std/*` Leafs so shared types like `Error` are never declared twice.
pub fn preamble_for_imports(module: &Module) -> String {
    let mut need_sql = false;
    let mut need_http = false;
    let mut need_crypto = false;
    let mut need_fs = false;
    let mut need_env = false;
    let mut need_clock = false;
    let mut need_proc = false;
    let mut need_log = false;
    let mut need_list = false;
    let mut need_map = false;
    let mut need_text = false;

    let user_declares_error = module.items.iter().any(|item| match item {
        Item::Struct(s) => s.name == "Error",
        Item::Enum(e) => e.name == "Error",
        _ => false,
    });

    for item in &module.items {
        if let Item::Use(u) = item {
            match u.path.join("/").as_str() {
                "std/sql" => need_sql = true,
                "std/http" => {
                    need_http = true;
                    // The bodies of its `Request` methods split and test texts.
                    need_text = true;
                }
                "std/crypto" => need_crypto = true,
                "std/fs" => need_fs = true,
                "std/env" => need_env = true,
                "std/clock" => need_clock = true,
                "std/proc" => need_proc = true,
                "std/log" => need_log = true,
                "std/list" => need_list = true,
                "std/map" => need_map = true,
                "std/text" => need_text = true,
                // `json::encode`, `json::decode` and `json::parse` are built directly into
                // the typechecker, IR, and VM, so no preamble declarations are needed.
                "std/json" => {}
                _ => {}
            }
        }
    }

    let mut sections: Vec<&'static str> = Vec::new();
    let mut marked: Vec<String> = Vec::new();
    if (need_sql || need_http || need_crypto || need_fs || need_env || need_proc)
        && !user_declares_error
    {
        sections.push(ERROR_DECL);
    }
    if need_sql {
        sections.push(SQL_CONTRACT_BODY);
    }
    if need_http {
        sections.push(HTTP_CONTRACT_BODY);
    }
    if need_crypto {
        sections.push(CRYPTO_CONTRACT_BODY);
    }
    if need_fs {
        sections.push(FS_CONTRACT_BODY);
    }
    if need_env {
        sections.push(ENV_CONTRACT_BODY);
    }
    if need_clock {
        sections.push(CLOCK_CONTRACT_BODY);
    }
    if need_proc {
        sections.push(PROC_CONTRACT_BODY);
    }
    if need_log {
        sections.push(LOG_CONTRACT_BODY);
    }
    for (needed, path, contract) in [
        (need_list, "std/list", LIST_CONTRACT),
        (need_map, "std/map", MAP_CONTRACT),
        (need_text, "std/text", TEXT_CONTRACT),
    ] {
        if needed {
            marked.push(format!("{SECTION_MARKER}{}\n{contract}", &path[4..]));
        }
    }

    let mut sections: Vec<String> = sections.iter().map(|section| section.to_string()).collect();
    sections.extend(marked);
    if sections.is_empty() {
        String::new()
    } else {
        let mut out = sections.join("\n\n");
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }
}
