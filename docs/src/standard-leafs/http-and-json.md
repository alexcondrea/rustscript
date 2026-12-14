# HTTP & JSON (`std/http`, `std/json`)

## `std/http`

What builds a response or reads a request has no effect and is a **function of the module**, called as `http::name(...)`: `http::json`, `http::html`, `http::text`, `http::bytes`, `http::bad_request`, `http::not_found`, `http::redirect`, `http::sse`, `http::sse_stream`, `http::parse_query`, `http::parse_multipart`. What touches the outside world is a **method of the capability `Http`**: the server `Http.serve`, the client (`Http.get`, `Http.post_json`, `Http.put_json`, `Http.patch_json`, `Http.delete`, `Http.send`), the reverse proxy `Http.proxy` and `Http.static_file`, which reads a file. Each of them requires `!Http`.

`use std/http` makes `http::` usable. The braces list the types and the capability a file names, never a function: `use std/http::{Request, Response, Error}`, and `Http` only in a file that calls a method of it, such as `Http.get` or `Http.static_file`. `Http.json(body)` is one error whose help says to write `http::json(body)`.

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
    pub query_all: Map<String, List<String>> = {},
    pub client_cert: Bytes? = None,
    pub remote_addr: String = "",
    pub secure: Bool = false,
}
// `remote_addr` is the client's `ip:port` and `secure` whether it came over TLS; a request a test
// builds has `""` and `false`.
// `client_cert` is the DER certificate the client proved itself with on a server whose `HttpTls`
// has `client_ca` (mutual TLS); `None` otherwise. `crypto_pki::parse_certificate` of the leaf `crypto_pki` reads it.
// Helpers: Request.get(url), Request.post(url, body = ""), req.with_header(k, v), req.accepts_html()
// `query` is URL-decoded in tests and by `Http.serve` alike: `?q=a+b&l=Sci%20ence` gives "a b" and "Sci ence".
// A key that comes more than once has its last value in `query` and every value in `query_all`:
// `?tag=a&tag=b` gives query["tag"] == "b" and query_all["tag"] == ["a", "b"].
// `segments` are percent-decoded after the path is split at `/`: `/items/a%20b+c%2Fd` gives ["items", "a b+c/d"].
// Header names are lowercase: `Http.serve` gives them so, and `with_header("Authorization", v)` stores "authorization".
// `http::parse_query(raw)` decodes a form body (`application/x-www-form-urlencoded`) the same way.

pub struct Response {
    pub status: Int = 200,
    pub headers: Map<String, String> = {},
    pub body: String = "",
    pub raw_body: Bytes? = None,
    pub set_cookies: List<String> = [],
    pub timings: Timings? = None,       // set by `Http.send` with `trace: true`
}
// Helpers: res.body_text(), res.with_header(k, v)
// `set_cookies` holds one `set-cookie` value per cookie, sent and received as one header line each;
// `with_header("set-cookie", v)` adds `v` to it, and a received response has no "set-cookie" in `headers`.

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

// A cookie jar: `http::store_cookies` keeps what responses set, `http::cookie_header` gives what a request sends.
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub host_only: Bool,
    pub path: String,
    pub expires_ms: Int?,
    pub secure: Bool,
    pub created_ms: Int,
}
pub struct CookieJar {
    pub cookies: List<Cookie> = [],
}

// What `Http.send` sends; every field but `url` has a default.
pub struct ClientRequest {
    pub method: Method = Method::Get,
    pub url: String,
    pub body: Bytes = Bytes.from_utf8(""),
    pub headers: Map<String, String> = {},
    pub timeout_ms: Int = 30000,
    pub redirects: Int = 5,
    pub tls: Tls = Tls {},
    pub trace: Bool = false,
}

// When a traced `Http.send` reached each moment, in milliseconds since it started
// (Go's `net/http/httptrace`).
pub struct Timings {
    pub dns_ms: Float,
    pub connect_ms: Float?,       // `None` on a reused connection
    pub tls_ms: Float?,           // `https` only, `None` on a reused connection
    pub first_byte_ms: Float = 0.0,
    pub headers_ms: Float,
    pub total_ms: Float,
    pub reused: Bool = false,     // a connection an earlier request of the call left open
}

// How `Http.send` checks the server over TLS; PEM text.
pub enum TlsVersion { Tls12, Tls13 }
pub struct Tls {
    pub root_certificates: String = "",
    pub client_certificate: String = "",
    pub client_key: String = "",
    pub insecure_accept_any_certificate: Bool = false,
    pub min_version: TlsVersion = TlsVersion::Tls12,
}

// Where and how `Http.serve` serves; `tls` names PEM files.
pub struct HttpServer {
    pub address: String = "127.0.0.1:3000",
    pub tls: HttpTls? = None,
    pub body_limit: Int = 10485760,       // bytes; a larger request body is a `400`
    pub request_timeout_ms: Int? = None,  // a request that runs longer is a `503`
}
pub struct HttpTls {
    pub certificate: String,
    pub key: String,
    pub client_ca: String? = None,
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
pub fn build_multipart(parts: List<MultipartPart>) -> (String, Bytes)
pub fn content_type_of(file_name: String) -> String?
pub fn extension_of(content_type: String) -> String?
pub fn forward(req: Request, base_url: String) -> ClientRequest
pub fn store_cookies(jar: CookieJar, url: String, res: Response, now_ms: Int) -> CookieJar
pub fn cookie_header(jar: CookieJar, url: String, now_ms: Int) -> String
pub fn dump_request(req: Request) -> String
pub fn dump_client_request(request: ClientRequest) -> String
pub fn dump_response(res: Response) -> String
pub fn bad_request(message: String) -> Response
pub fn not_found(message: String = "Not found") -> Response
pub fn redirect(location: String, status: Int = 302) -> Response

// Methods of the capability: called as `Http.get(...)`
pub capability Http {
    // The server: answers every request with `handle` until Ctrl-C or SIGTERM
    fn serve(handle: fn(Request) -> Result<Response, Error>, server: HttpServer = HttpServer {}) -> Result<(), Error>
    fn static_file(dir: String, req: Request) -> Response?

    // Outbound network (!Http required)
    fn get(url: String, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<Response, Error>
    fn post_json<T, R>(url: String, body: T, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<R, Error>
    fn put_json<T, R>(url: String, body: T, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<R, Error>
    fn patch_json<T, R>(url: String, body: T, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<R, Error>
    fn delete(url: String, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<Response, Error>
    fn send(request: ClientRequest) -> Result<Response, Error>
    fn proxy(req: Request, base_url: String) -> Response
}
```

### The Client: `Http.get`, `Http.delete` and the `_json` Methods

- **`Http.get` and `Http.delete` answer with the response, whatever its status.** A `404` is `Ok(Response { status: 404, ... })`; the caller looks at `status`. `Err` means no response: the connection failed, the body could not be read to its end, or the timeout passed.
- **`Http.post_json`, `Http.put_json` and `Http.patch_json` send `body` as JSON and answer with the body decoded into `R`.** Only a `2xx` response has an `R`, so any other status is an `Err` whose message has the status and the body: `HTTP 422: {"error":"invalid"}`. A `Patch<T>` field that is `Patch::Absent` is left out of the body, as `json::encode` leaves it out.
- **An answer without a body**, such as `204 No Content`, is `Ok(())` when `R` is `()`, written as in `Http.put_json<Change, ()>(url, change)` or inferred, as in a function `-> Result<(), Error>` whose last expression is `Http.put_json(url, change)`. For any other `R` it is an `Err`.
- **The type arguments can be left out** where the program fixes them: `let degree: Degree = Http.post_json(url, change)?` decodes into `Degree` as `Http.post_json<Change, Degree>(url, change)?` does. An `R` that nothing fixes is a compile error whose help writes the call with its types.
- **All take `headers`**, sent as given (`{ "authorization": "Bearer ${token}" }`); the `_json` methods send `content-type: application/json` unless `headers` names another.
- **All give up after `timeout_ms`** (30 seconds unless given) for connecting, sending and reading each: `Err` with the message `timeout after 30000 ms`. A timeout of `0` or less is refused.
- **A body that is not UTF-8** is in `raw_body` as it came; `body` has it with the bad bytes replaced.
- **`Http.send(ClientRequest { ... })` sends anything else:** any `Method`, a body of `Bytes` (such as the one `http::build_multipart` builds, with its content type in `headers`), any headers. Like `get`, any status is an `Ok(Response)`. The bytes of an answer are `res.raw_body ?? Bytes.from_utf8(res.body)`.
- **`trace: true` times the call** (Go's `net/http/httptrace`): the `Response` has `timings`, the moment each httptrace hook would fire, in milliseconds as `Float` since the call started: `dns_ms` when the name lookup is done (`DNSDone`), `connect_ms` when the TCP connection is up (`ConnectDone`), `tls_ms` when the TLS handshake is done (`TLSHandshakeDone`, `None` for plain `http`), `first_byte_ms` when the first byte of the answer arrives (`GotFirstResponseByte`), `headers_ms` when the status line and the headers are read and `total_ms` when the body is. Being moments, not phase lengths, they come in order: `dns_ms <= connect_ms <= tls_ms <= first_byte_ms <= headers_ms <= total_ms`; a phase is the difference of two, such as `first_byte_ms - (t.tls_ms ?? t.connect_ms ?? t.dns_ms)` for the server's think time. A call that follows redirects reports its last request, still counted from the start. `reused` (`GotConnInfo.Reused`) is `true` when that request went out on a connection an earlier request of the same call left open, a redirect to the same server; it then has no `connect_ms` or `tls_ms`. No connection is kept from one call to the next, so a single request is never reused. Without `trace`, and from a `mock Http` that gives none, `timings` is `None`.
- **Redirects:** `send` follows up to `redirects` of them (5 unless given), `get` and the others follow 5; `redirects: 0` answers with the `3xx` itself and its `location` header. A value below 0 is refused.
- **A response has no headers of the connection it came over** (`connection`, `keep-alive`, `transfer-encoding`, …), since its body is read whole; a route can answer with it as it is.
- **Cookies across calls live in a `CookieJar`:** `http::store_cookies(jar, url, res, now_ms)` adds the cookies a response to `url` sets, `http::cookie_header(jar, url, now_ms)` is the `cookie` header the next request to a URL sends (`""` when none matches). They follow RFC 6265 as Go's `net/http/cookiejar` does: a cookie without `Domain` goes back to its host only, one with `Domain` to the subdomains too (a `Domain` the host is not in is refused), `Path` matches whole segments and defaults to the folder of the URL, `Max-Age` wins over `Expires`, an expired cookie removes the one it replaces, and a `Secure` one goes over `https` only. The jar is a plain value: keep it in `State` between calls. Public suffixes are not known, so a server can set `Domain=com` for every `.com` host; talk to servers you choose. `Http.send` follows redirects inside one call, so a cookie a redirect sets is stored only with `redirects: 0` and the program following them.

```rust
use std/http::{Http, Response, CookieJar, Error}
use std/state::{State}
use std/clock::{Clock}

fn get_with_cookies(url: String) -> Result<Response, Error> !Http, !State, !Clock {
    let jar: CookieJar = State.get("cookies") ?? CookieJar {}
    let res = Http.get(url, { "cookie": http::cookie_header(jar, url, Clock.unix_ms()) })?
    State.set("cookies", http::store_cookies(jar, url, res, Clock.unix_ms()))
    Ok(res)
}
```

- **A proxy is a route that sends the request on:** `http::forward(req, base_url)` is the `ClientRequest` for it, with the method, the query, the body and the headers of `req` and the path added to the path of `base_url`. `host`, `content-length` and the headers of the connection stay behind, and `redirects` is `0`, so a redirect goes back to the caller. It tells the next server who asked, as Go's `httputil.ReverseProxy` does: `x-forwarded-for` gets the client IP of `req.remote_addr` added after the one `req` came with, `x-forwarded-host` is the `host` of `req` and `x-forwarded-proto` is `https` when `req.secure`, else `http`. Two ways to send it, one for each job (both send the whole request body, up to the body limit):
  - **`Http.proxy(req, base_url)` answers with what the server there answers**, as Go's `httputil.ReverseProxy` does: its status and headers at once, then the body to the client as it arrives, so an SSE stream goes on event by event and a large download is never held in memory. The body goes on as the server encoded it: a gzip or br body stays compressed, with its `content-encoding`, for the client to decode (`Http.send` decodes a gzip body itself). The body is not in `body` (that is `""`), so a route can add headers (`.with_header(...)`) or change the status, not read the body. A server that cannot be reached is a `502` with the cause in the log. It waits 30 seconds for the connection and as long as the server needs to answer. The request body goes on the same way, as the client sends it: an upload reaches the server there while it is still coming in, with the client's `content-length` (without one, in chunks of up to 16 KB). `req.body` and `req.raw_body` are still the whole body for a route that reads them before or after `Http.proxy`, and a body past the body limit is still a `400`. Under `mock Http` it answers with the whole `Response` the mock gives.
  - **`Http.send(http::forward(req, base_url))` gives the answer whole**, for a route that reads or changes the body, or sends with its own `timeout_ms`, `redirects` or `tls` (`ClientRequest { ...http::forward(req, base), timeout_ms: 5000 }`); an SSE stream reaches the client when it ends.
- **Dumps for a log or a test:** `http::dump_request(req)` is the HTTP/1.1 text of a request (request line, `host` first, the headers, an empty line, the body as UTF-8), `http::dump_response(res)` that of a response (status line, the headers, one `set-cookie` line per cookie, `content-length` unless a header gives it, the body), as Go's `httputil.DumpRequest` and `DumpResponse` write them. `http::dump_client_request(request)` is the text `Http.send` writes for a `ClientRequest` (Go's `DumpRequestOut`): in the order the client writes them, the `content-length` of a body, the `user-agent` (`rsc/<version>`), `accept: */*`, `host` and an `authorization` from a `user:password@` in the URL that the client adds unless the request sets them, then its headers and `accept-encoding: gzip` unless it names an encoding or a range; redirects and TLS are not in it. Header names are lowercase in all three. A body that is not UTF-8 has its bad bytes replaced.

```rust
use std/http::{Http, Request, Response, Error}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    match req.segments {
        ["api", ..] => Ok(Http.proxy(req, "http://127.0.0.1:8081")),
        _ => Ok(http::not_found()),
    }
}
```

- **TLS:** `send` trusts the built-in roots unless `tls.root_certificates` names its own, proves the client with `tls.client_certificate` and `tls.client_key` when a server asks for one, with `tls.min_version: TlsVersion::Tls13` refuses a server that offers only TLS 1.2 (the default `Tls12` takes 1.2 and 1.3; the cipher suites are those of rustls), and with `tls.insecure_accept_any_certificate: true` takes any certificate, for a test server only. PEM text that holds no certificate or key, or a certificate given without its key, is `Invalid`.
- **Not built in:** basic auth (a header: `"Basic ${Bytes.from_utf8("${user}:${password}").to_base64()}"`), a proxy from `HTTP_PROXY`.

```rust
use std/http::{Http, ClientRequest, Method, MultipartPart, Error}
use std/json::{Patch}

pub struct DegreeChange { pub title: Patch<String>, pub note: Patch<String> }
pub struct Degree { pub code: String, pub title: String }

// Sends `{"title":"..."}`: `note` is `Absent`, so it is left out.
pub fn rename(base: String, code: String, title: String) -> Result<Degree, Error> !Http {
    let change = DegreeChange { title: Patch::Set(title), note: Patch::Absent }
    Http.patch_json<DegreeChange, Degree>("${base}/degrees/${code}", change)
}

// The server answers `204 No Content`.
pub fn archive(base: String, code: String) -> Result<(), Error> !Http {
    Http.put_json<Map<String, Bool>, ()>("${base}/degrees/${code}/archived", { "archived": true })
}

// An upload: the multipart body is sent as it was built.
pub fn upload(base: String, report: Bytes) -> Result<Int, Error> !Http {
    let (content_type, body) = http::build_multipart([
        MultipartPart { name: "report", filename: Some("q1.pdf"), content_type: "application/pdf", data: report },
    ])
    let res = Http.send(ClientRequest { method: Method::Post, url: "${base}/reports", body: body, headers: { "content-type": content_type } })?
    Ok(res.status)
}

pub fn remove(base: String, code: String) -> Result<Bool, Error> !Http {
    let res = Http.delete("${base}/degrees/${code}")?
    Ok(res.status == 204 || res.status == 404)
}
```

### The Server: `Http.serve`

A server is a call of `main`, as in Go's `http.ListenAndServe` or Node's `server.listen()`: `Http.serve(handle)` answers every request with `handle`, a function `fn(Request) -> Result<Response, Error>`, until the program is told to stop. `rsc dev`, `rsc run` and a built executable all run `main`; the handler is a plain function, so a test calls it with `Request.get(...)` and no server.

```rust
use std/http::{Http, HttpServer, HttpTls, Method, Request, Response, Error}
use std/sql::{Sql}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["health"]) => Ok(http::text("ok")),
        _ => Ok(http::not_found()),
    }
}

pub fn main() -> Result<(), Error> !Http, !Sql {
    Sql.execute("CREATE TABLE IF NOT EXISTS visit (id INTEGER PRIMARY KEY)")?
    let tls = HttpTls { certificate: "cert.pem", key: "key.pem" }
    Http.serve(routes, HttpServer { address: "0.0.0.0:8443", tls: Some(tls), request_timeout_ms: Some(30000) })
}
```

- **`HttpServer` says where and how.** `address` is the host and port to listen on (`127.0.0.1:3000` unless given; port `0` lets the system choose). `Http.serve` logs the address it got at `info`: `[INFO] serving HTTP address=http://127.0.0.1:3000`. An address in use is an `Err` of kind `Conflict`, one not of this machine `Invalid`.
- **A request runs in a VM of its own**, with the full call depth, so a runaway recursion fails that request only. The effects of the handler are required of `main`, where `Http.serve` is called, as for every function passed to a capability.
- **The body limit:** a request body larger than `body_limit` bytes (10 MiB unless given) is a `400`.
- **The time limit:** with `request_timeout_ms: Some(ms)` a request still running after that time is answered `503` with `{"error":"the request took too long"}`, and its program, also the tasks of `concurrent` it started, stops with a runtime error at its next capability call, so no effect of it happens after the answer; an open `Sql.transaction` rolls back. Work that calls no capability (a long loop) runs to its end, and a capability call that has started (a `Clock.sleep_ms`, a query) finishes first; a streamed answer (`http::sse_stream`) is not limited once the handler has returned it. A `body_limit` or `request_timeout_ms` below 1 is an `Err` of kind `Invalid`.
- **TLS:** with `tls: Some(HttpTls { certificate, key })`, paths of PEM files (the key PKCS#8, PKCS#1 or SEC1), the server answers HTTPS only (TLS 1.2 and 1.3), with HTTP/2 for a client that picks `h2` in the handshake (ALPN) and HTTP/1.1 for any other; plain HTTP is HTTP/1.1 only. The files are read again at the first handshake after either changed, so a renewed certificate is served without a restart; a pair that cannot be read or does not fit is logged and the previous one served. With `client_ca: Some(path)` the server takes only a client that proves itself with a certificate one of those authorities signed (mutual TLS), and the handler gets it as DER in `req.client_cert`. Files that cannot be read at the start are an `Err` of kind `Invalid`.
- **Ctrl-C or SIGTERM stops every server of the program at once**, `Http.serve` and `Net.serve_tcp` alike: each takes no new connection, answers the requests already running and returns `Ok(())`, and the program goes on after the call. A second signal while handlers still run ends the program.
- **Servers and other work run next to each other with `concurrent`:** `concurrent(fn() !Http { Http.serve(web) }, fn() !Net { Net.serve_tcp(listener, echo) })`, or a server next to a worker that keeps `State` up to date. `Http.serve` inside a request is a runtime error of that request.
- **A frontend is served from the last arm:** `_ => Ok(Http.static_file("web/dist", req) ?? http::not_found())`, after the API routes (see [Frontend Interop](../ecosystem/frontend-interop.md)).
- **Under `mock Http`** the arm `serve(handle, server)` gets the handler and the server and answers for the call, so a test of `main` runs no server.

### What `Http.serve` Sends for What the Handler Answers

- **A status from 100 to 599 only.** `http::text("x", 42)` is a runtime error at the call, and so is building `Response { status: 1000 }` or `Response { ...base, status: code }` with such a status, or assigning one to `.status`; the error names that place. Inside the handler it becomes a `500`.
- **Header names and values as HTTP allows them.** A name with a space or a value with a line break becomes a `500`.
- **An `Err` from the handler whose `kind` is the client's is sent with its message.** `ErrorKind::Invalid` is a `400`, `ErrorKind::NotFound` a `404` and `ErrorKind::Conflict` a `409`, each with the body `{"error":"<message>"}`; the log of the server gets the method, the path, the status and the message: ``POST /degrees: 400 Bad Request: field `code` is missing``. A `json::decode` error is `Invalid`, so a body that does not decode is a `400` when the handler passes the error on with `?`. An error of `Fs` or `Proc` names a path, a program or a folder of the server, so the client gets only what its status says (`{"error":"not found"}`, `"invalid request"`, `"conflict"`) and the log the whole message; a message the program writes itself (`Error { ...error, message: "report ${name} not found" }`) is sent as written. The status and the body come from the outermost error: `Error { message: "report ${name}", kind: error.kind, cause: Some(error) }` is a `404` with `{"error":"report q1"}`, its causes are never sent, and the log gets the messages of the whole chain.
- **An `Err` of kind `Internal` and a runtime error become a `500` whose body is `{"error":"internal error"}`.** `Internal` is the kind of an `Error { message }` that names none and of every other error of a standard module. The message, which can hold SQL or file paths, goes to the log of the server with the method, the path and, for a runtime error, the place: `GET /x: runtime error: ... at app.rsx:12:9`.
- **A method that `Method` has no variant for** (`PROPFIND`, `TRACE`) is answered with `405` without calling the handler.
- **A header sent more than once** is one entry with the values joined by `, ` (by `; ` for `cookie`). The client joins a repeated header of a response the same way.
- **Every cookie of `set_cookies` is its own `set-cookie` line**, since a cookie's date holds a comma: `http::text("in").with_header("set-cookie", "a=1").with_header("set-cookie", "b=2")` sends two lines, and `Http.get` reads both back into `res.set_cookies`.

A handler that answers with a client error names its kind:

```rust
use std/http::{Response, Error, ErrorKind}
use std/sql::{Sql}

pub struct Degree { pub id: String, pub title: String }

fn get_degree(id: String) -> Result<Response, Error> !Sql {
    let degree = Sql.query_optional<Degree>("SELECT id, title FROM degree WHERE id = ?", [id])?
    match degree {
        Some(d) => Ok(http::json(d)),
        None => Err(Error { message: "degree ${id} not found", kind: ErrorKind::NotFound }),
    }
}
```

### Content Types & Building Multipart Bodies

- **`http::content_type_of(file_name)`** is the content type of a file by its extension, in any case: `"Report.PDF"` gives `Some("application/pdf")`, a text type has `; charset=utf-8`, an unknown extension is `None`. `Http.static_file` answers with the same types.
- **`http::extension_of(content_type)`** is the usual extension, without the dot: `"image/jpeg"` gives `Some("jpg")`; parameters after `;` are ignored.
- **`http::build_multipart(parts)`** gives the `content-type` (with its boundary) and the body of a `multipart/form-data` upload, each part sent with its `name`, `filename`, `content_type` and `data`; `text` is not read. The boundary is made from the parts, so the same parts give the same body, and `http::parse_multipart` reads it back.

```rust
use std/http::{MultipartPart}

fn upload(name: String, data: Bytes) -> (String, Bytes) {
    let content_type = http::content_type_of(name) ?? "application/octet-stream"
    http::build_multipart([MultipartPart { name: "file", filename: Some(name), content_type: content_type, data: data }])
}
```

### Server-Sent Events (SSE) & Multipart Uploads

`data` is sent line by line; `event` and `id` are one line each, so a line break in them is a runtime error instead of a forged line. A stream stays with its response through `with_header` and through `Response { ...res, status: 201 }`.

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

Zero-boilerplate JSON serialization for any `struct`, `enum` (flat `{ "type": "Variant", ... }`; an enum whose variants all carry no data is the text of the variant name), `List`, `Map`, `Decimal` and `BigInt` (a string of its digits; a JSON number is read into a `BigInt` when it fits 64 bits):

JSON keys are the field names exactly as written. For a camelCase API, name the field in camelCase (`pub isActive: Bool`); it is encoded and decoded as `isActive`, `rsc types` exports it as `isActive`, and SQL rows fill it from a column alias (`SELECT is_active AS isActive ...`).

<!-- ignore: the contract of std/json, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/json::{Json, Error}

// Functions of the module: no effect, called as `json::encode(...)`
pub fn encode<T>(val: T, indent: String = "") -> String
pub fn decode<T>(raw: String) -> Result<T, Error>
pub fn parse(raw: String) -> Result<Json, Error>

// A field of a JSON Merge Patch body
pub enum Patch<T> {
    Absent,
    Null,
    Set(T),
}
```

`std/json` has no capability. `Json` is the built-in type of a JSON value whose shape is not known in advance; it is a type of this module and is imported by name, `use std/json::{Json}`; without that line the compiler gives one error that names it.

`json::decode` and `json::parse` fail with the `Error` that every standard module returns (`pub struct Error { pub message: String, pub kind: ErrorKind = ErrorKind::Internal, pub cause: Error? = None }`), so `?` passes their error on in a function that returns `Result<T, Error>`. A `json::decode` error has the kind `ErrorKind::Invalid`, whether the text is no JSON or does not fit `T`; a `json::parse` error and the decode errors of `Http.post_json` and the other client methods stay `Internal`:

```rust
# use std/json::{Error}
# struct Degree { code: String }
# fn roundtrip(degree: Degree) -> Result<Degree, Error> {
let raw = json::encode(degree)
let back = json::decode<Degree>(raw)?
# Ok(back)
# }
```

- **A `json::decode` error names the field it is about** by its path from the top, in `message`: `` field `items[0].owner.name`: expected String, got 5 ``. A list item is `[1]`, a map value `["eur"]`, and a required field that is absent is `` field `owner.name` is missing ``. A value that is not inside a field (`json::decode<Int>("\"b\"")`) has no `field` part: `expected Int, got "b"`. The answer of `Http.post_json` is decoded the same way.
- **`<T>` can be left out** where the program fixes `T`: `let back: Degree = json::decode(raw)?`, a function that returns `Result<Degree, Error>` or an argument of type `Degree` decode into `Degree` as `json::decode<Degree>(raw)` does. A `T` that nothing fixes, as in `let back = json::decode(raw)?` with no later use that names it, is a compile error.
- **Text** is escaped as JSON requires: `"`, `\`, `\n`, `\r`, `\t` with a backslash, every other control character as `\u00XX`. `http::json` writes its body the same way.
- **A `Float` that is not a number** (`NaN`, `inf`, `-inf`) has no JSON form: `json::encode` and `http::json` stop the program with a runtime error (`cannot encode NaN as JSON`) at the call.
- **An enum whose variants all carry no data is its variant name**, as written and as SQL stores it: `Status::Active` → `"Active"`, in `json::encode` and `http::json` alike. `json::decode<T>` reads the text back where `T` expects the enum, in the same case; any other text, a number or an object is an `Err`: `` field `status`: `actv` is not a `Status` (Draft, Active) ``. `json::parse` keeps the text a `String`. An enum with a variant that carries data is a flat `{ "type": "Variant", ... }` object for every variant, `Shape::Dot` → `{"type":"Dot"}`.
- **A missing field with a default** gets its default, whatever the default is: `status: Status = Status::Active` and `raw: Bytes = Bytes.from_utf8("")` alike. A missing `T?` field without a default is `None`.
- **A key that comes twice in one object keeps its last value**: `{"a":1,"a":2}` decodes as `{"a": 2}`, for a `Map`, a struct field and `json::parse` alike.
- **`json::encode(value, "  ")` indents**: every element of an object or a list on a line of its own, `indent` once more for each level, a space after each `:`; an empty object or list stays `{}` or `[]`. The default `""` is the compact form, the one `http::json` sends.
- **A `Json` is encoded as the JSON it holds**: `json::encode(json::parse(raw)?)` writes `raw` back compact, with the keys of each object in sorted order, so `json::parse` checks that a text is JSON (an `Err` when it is not) and the pair compacts it.
- **`json::parse`** keeps a whole number that fits an `Int` as an `Int` (`9007199254740993` stays exact); any other number is a `Float`.

### PATCH bodies: `Patch<T>`

A `T?` field reads `{}` and `{"note": null}` both as `None`. A PATCH body under JSON Merge Patch (RFC 7386) needs the difference: an absent field leaves the value alone, `null` clears it. A `Patch<T>` field keeps the three apart:

```rust
use std/json::{Patch, Error}

pub struct DegreePatch { pub title: Patch<String>, pub note: Patch<String> }

pub fn note_after(raw: String, note: String?) -> Result<String?, Error> {
    let patch = json::decode<DegreePatch>(raw)?
    let next = match patch.note {
        Patch::Absent => note,
        Patch::Null => None,
        Patch::Set(value) => Some(value),
    }
    Ok(next)
}
```

- **Decoded**, a missing field is `Patch::Absent`, `null` is `Patch::Null` and any other value is `Patch::Set(value)`; a value of the wrong type is an `Err` with its path, `` field `note`: expected String, got 5 ``. A `Patch<T>` field is never missing.
- **Encoded**, an `Absent` field is left out of its object, `Null` is `null` and `Set(value)` is `value`: `DegreePatch { title: Patch::Absent, note: Patch::Null }` → `{"note":null}`.
- **Outside a field** (the whole body, a list item, a map value) `null` is `Null` and a value is `Set`; `Absent` cannot come out of `json::decode` there and is encoded as `null`.
- **`Patch<String?>` is a compile error**: `null` already is `Patch::Null`. `Patch` is not a `SqlParam`: `match` it and pass the value.
- **`rsc types`** writes a `Patch<T>` field as `field?: T | null`.
