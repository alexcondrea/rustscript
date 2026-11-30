# HTTP & JSON (`std/http`, `std/json`)

## `std/http`

Response builders (`Http.json`, `Http.html`, `Http.text`, `Http.bytes`, `Http.bad_request`, `Http.not_found`, `Http.redirect`, `Http.static_file`, `Http.parse_query`, `Http.parse_multipart`, `Http.sse`, `Http.sse_stream`) are **pure** and do **not** require `!Http`. Outbound network requests (`Http.get`, `Http.post_json`) require `!Http`.

### Contract

```rust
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
// `Http.parse_query(raw)` decodes a form body (`application/x-www-form-urlencoded`) the same way.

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

pub capability Http {
    // Pure builders
    fn json<T>(data: T, status: Int = 200) -> Response
    fn html(markup: Html, status: Int = 200) -> Response
    fn text(body: String, status: Int = 200) -> Response
    fn bytes(data: Bytes, content_type: String = "application/octet-stream", status: Int = 200) -> Response
    fn sse(events: List<SseEvent>) -> Response
    fn sse_stream(producer: fn(Int) -> SseEvent?) -> Response
    fn parse_query(query: String) -> Map<String, String>
    fn parse_multipart(req: Request) -> Result<List<MultipartPart>, Error>
    fn bad_request(message: String) -> Response
    fn not_found(message: String = "Not found") -> Response
    fn redirect(location: String, status: Int = 302) -> Response
    fn static_file(dir: String, req: Request) -> Response?

    // Outbound network (!Http required)
    fn get(url: String, headers: Map<String, String> = {}) -> Result<Response, Error> !Http
    fn post_json<T, R>(url: String, body: T) -> Result<R, Error> !Http
}
```

### Server-Sent Events (SSE) & Multipart Uploads

```rust
// Streaming SSE endpoint
(Method::Get, ["events"]) => {
    Ok(Http.sse_stream(fn(tick: Int) -> SseEvent? {
        if tick >= 5 { return None }
        Some(SseEvent { event: "tick", data: "event #${tick}", id: "${tick}" })
    }))
}

// Multipart file upload
(Method::Post, ["upload"]) => {
    let parts = Http.parse_multipart(req)?
    Ok(Http.json({ "uploaded": parts.len() }))
}
```

---

## `std/json` (Pure)

Zero-boilerplate JSON serialization for any `struct`, `enum` (flat `{ "type": "Variant", ... }`), `List`, `Map`, and `Decimal`:

JSON keys are the field names exactly as written. For a camelCase API, name the field in camelCase (`pub isActive: Bool`); it is encoded and decoded as `isActive`, `rsc types` exports it as `isActive`, and SQL rows fill it from a column alias (`SELECT is_active AS isActive ...`).

```rust
use std/json::{Json}

pub capability Json {
    fn encode<T>(val: T) -> String
    fn decode<T>(raw: String) -> Result<T, String>
    fn parse(raw: String) -> Result<Json, String>
}
```
