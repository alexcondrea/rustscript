# HTTP & JSON (`std/http`, `std/json`)

## `std/http`

What builds a response or reads a request has no effect and is a **function of the module**, called as `http::name(...)`: `http::json`, `http::html`, `http::text`, `http::bytes`, `http::bad_request`, `http::not_found`, `http::redirect`, `http::sse`, `http::sse_stream`, `http::parse_query`, `http::parse_multipart`. What touches the outside world is a **method of the capability `Http`**: the client (`Http.get`, `Http.post_json`) and `Http.static_file`, which reads a file. Each of them requires `!Http`.

`use std/http` makes `http::` usable. The braces list the types and the capability a file names, never a function: `use std/http::{Request, Response, Error}`, and `Http` only in a file that calls `Http.get`, `Http.post_json` or `Http.static_file`. `Http.json(body)` is one error whose help says to write `http::json(body)`.

### Contract

<!-- ignore: the contract of std/http, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/http::{Http, Method, Request, Response, SseEvent, MultipartPart, Error}

pub enum Method { Get, Post, Put, Patch, Delete, Options, Head }

pub struct Request {
    pub method: Method,
    pub path: String,
    pub segments: List<String>,
    pub query: Map<String, String>,
    pub headers: Map<String, String>,
    pub body: String = "",
    pub raw_body: Bytes = Bytes.from_utf8(""),
}
// Helpers: Request.get(url), Request.post(url, body = ""), req.with_header(k, v), req.accepts_html()
// `query` is URL-decoded in tests and in `rsc dev` alike: `?q=a+b&l=Sci%20ence` gives "a b" and "Sci ence".
// `http::parse_query(raw)` decodes a form body (`application/x-www-form-urlencoded`) the same way.

pub struct Response {
    pub status: Int = 200,
    pub headers: Map<String, String> = {},
    pub body: String = "",
    pub raw_body: Bytes? = None,
}
// Helpers: res.body_text(), res.with_header(k, v)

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

// Functions of the module: no effect, called as `http::json(...)`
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

// Methods of the capability: called as `Http.get(...)`
pub capability Http {
    fn static_file(dir: String, req: Request) -> Response?

    // Outbound network (!Http required)
    fn get(url: String, headers: Map<String, String> = {}) -> Result<Response, Error>
    fn post_json<T, R>(url: String, body: T) -> Result<R, Error>
}
```

### Server-Sent Events (SSE) & Multipart Uploads

```rust
# use std/http::{Method, Request, Response, SseEvent, Error}
# fn route(req: Request) -> Result<Response, Error> {
# match (req.method, req.segments) {
// Streaming SSE endpoint
(Method::Get, ["events"]) => {
    Ok(http::sse_stream(fn(tick: Int) -> SseEvent? {
        if tick >= 5 { return None }
        Some(SseEvent { event: "tick", data: "event #${tick}", id: "${tick}" })
    }))
}

// Multipart file upload
(Method::Post, ["upload"]) => {
    let parts = http::parse_multipart(req)?
    Ok(http::json({ "uploaded": parts.len() }))
}
# _ => Ok(http::not_found()),
# }
# }
```

---

## `std/json`

Zero-boilerplate JSON serialization for any `struct`, `enum` (flat `{ "type": "Variant", ... }`), `List`, `Map`, and `Decimal`:

JSON keys are the field names exactly as written. For a camelCase API, name the field in camelCase (`pub isActive: Bool`); it is encoded and decoded as `isActive`, `rsc types` exports it as `isActive`, and SQL rows fill it from a column alias (`SELECT is_active AS isActive ...`).

<!-- ignore: the contract of std/json, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/json::{Json, Error}

// Functions of the module: no effect, called as `json::encode(...)`
pub fn encode<T>(val: T) -> String
pub fn decode<T>(raw: String) -> Result<T, Error>
pub fn parse(raw: String) -> Result<Json, Error>
```

`std/json` has no capability. `Json` is the built-in type of a JSON value whose shape is not known in advance; it is a type of this module and is imported by name, `use std/json::{Json}`; without that line the compiler gives one error that names it.

`json::decode` and `json::parse` fail with the `Error` that every standard module returns (`pub struct Error { pub message: String }`), so `?` passes their error on in a function that returns `Result<T, Error>`:

```rust
# use std/json::{Error}
# struct Degree { code: String }
# fn roundtrip(degree: Degree) -> Result<Degree, Error> {
let raw = json::encode(degree)
let back = json::decode<Degree>(raw)?
# Ok(back)
# }
```

- **Text** is escaped as JSON requires: `"`, `\`, `\n`, `\r`, `\t` with a backslash, every other control character as `\u00XX`. `http::json` writes its body the same way.
- **A `Float` that is not a number** (`NaN`, `inf`, `-inf`) has no JSON form: `json::encode` and `http::json` stop the program with a runtime error (`cannot encode NaN as JSON`) at the call.
- **A missing field with a default** gets its default, whatever the default is: `status: Status = Status::Active` and `raw: Bytes = Bytes.from_utf8("")` alike. A missing `T?` field is `None`.
- **`json::parse`** keeps a whole number that fits an `Int` as an `Int` (`9007199254740993` stays exact); any other number is a `Float`.
