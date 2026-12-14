use std/text

pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
    pub cause: Error? = None,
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
    // A key that comes more than once has its last value in `query` and
    // every value, in order, in `query_all`.
    pub query: Map<String, String>,
    pub headers: Map<String, String>,
    pub body: String = "",
    pub raw_body: Bytes = Bytes.from_utf8(""),
    pub query_all: Map<String, List<String>> = {},
    // The DER certificate the client proved itself with, on a server
    // started with `--tls-client-ca`; `None` without one.
    pub client_cert: Bytes? = None,
    // The address of the client, `ip:port`, and whether it came over TLS;
    // `""` and `false` for a request a test builds.
    pub remote_addr: String = "",
    pub secure: Bool = false,
}

impl Request {
    pub fn get(url: String) -> Request {
        let parts = url.split("?")
        let path = parts[0] ?? "/"
        var segments: List<String> = []
        for seg in path.split("/") {
            if !seg.is_empty() {
                // Decoded like a query value, except that `+` stays a plus.
                let escaped = seg.replace("+", "%2B").replace("&", "%26")
                segments.push(http::parse_query("s=${escaped}")["s"] ?? seg)
            }
        }
        var query_all: Map<String, List<String>> = {}
        for pair in (parts[1] ?? "").split("&") {
            for (key, value) in http::parse_query(pair) {
                var values = query_all[key] ?? []
                values.push(value)
                query_all[key] = values
            }
        }
        Request {
            method: Method::Get,
            path: path,
            segments: segments,
            query: http::parse_query(parts[1] ?? ""),
            headers: {},
            body: "",
            query_all: query_all,
        }
    }

    pub fn post(url: String, body: String = "") -> Request {
        let base = Request.get(url)
        Request { ...base, method: Method::Post, body: body, raw_body: Bytes.from_utf8(body) }
    }

    // Header names of a request are lowercase, as `Http.serve` gives them.
    pub fn with_header(self, name: String, value: String) -> Request {
        var next_headers = self.headers
        next_headers[name.to_lower()] = value
        Request { ...self, headers: next_headers }
    }

    pub fn accepts_html(self) -> Bool {
        let accept = self.headers["accept"] ?? ""
        accept.contains("text/html")
    }
}

pub struct Response {
    pub status: Int = 200,
    pub headers: Map<String, String> = {},
    pub body: String = "",
    pub raw_body: Bytes? = None,
    // The values of the `set-cookie` headers, one cookie each: a cookie's
    // date holds a comma, so these cannot be joined into `headers`.
    pub set_cookies: List<String> = [],
    // How long the call took, for an `Http.send` with `trace: true`;
    // `None` otherwise.
    pub timings: Timings? = None,
}

// When an `Http.send` with `trace: true` reached each moment that Go's
// `net/http/httptrace` hooks report, in milliseconds since the call
// started, so `dns_ms <= connect_ms <= tls_ms <= first_byte_ms <=
// headers_ms <= total_ms`: the name lookup done (`DNSDone`), the TCP
// connection up (`ConnectDone`), the TLS handshake done for an `https` URL
// (`TLSHandshakeDone`, `None` for plain `http`), the first byte of the
// answer (`GotFirstResponseByte`), the status line and headers read and
// the body read. A call that follows redirects gives the moments of its
// last request, still counted from the start. `reused` tells that the
// request went out on a connection an earlier request of the same call
// left open (a redirect to the same server); it then has no
// `connect_ms` or `tls_ms`. No connection is kept from one call to the
// next.
pub struct Timings {
    pub dns_ms: Float,
    pub connect_ms: Float?,
    pub tls_ms: Float?,
    pub first_byte_ms: Float = 0.0,
    pub headers_ms: Float,
    pub total_ms: Float,
    pub reused: Bool = false,
}

impl Response {
    pub fn body_text(self) -> String {
        self.body
    }

    // A `set-cookie` header is added to `set_cookies`, so a response can
    // set several cookies.
    pub fn with_header(self, name: String, value: String) -> Response {
        if name.to_lower() == "set-cookie" {
            var cookies = self.set_cookies
            cookies.push(value)
            return Response { ...self, set_cookies: cookies }
        }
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

// What `Http.send` sends: any method, a body of bytes, such as the one
// `http::build_multipart` builds, and headers. Up to `redirects` redirects
// are followed, so `redirects: 0` answers with the redirect itself. With
// `trace: true` the response has `timings`.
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

// The oldest TLS version a client takes.
pub enum TlsVersion {
    Tls12,
    Tls13,
}

// How `Http.send`, `Net.connect` and `Mail.send` check the server they
// connect to over TLS. Certificates and the key are PEM text.
// `root_certificates` are trusted in place of the built-in roots when
// given; `client_certificate` with `client_key` proves the client to a
// server that asks; a server that offers no TLS version from `min_version`
// up is refused; `insecure_accept_any_certificate` checks nothing, for a
// test server only.
pub struct Tls {
    pub root_certificates: String = "",
    pub client_certificate: String = "",
    pub client_key: String = "",
    pub insecure_accept_any_certificate: Bool = false,
    pub min_version: TlsVersion = TlsVersion::Tls12,
}

// One cookie of a `CookieJar`: `domain` is the host it was set by when
// `host_only`, else the `Domain` it was set for, which its subdomains share;
// `expires_ms` is Unix milliseconds, `None` for a cookie of the session;
// `created_ms` orders cookies of the same path in the `cookie` header.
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

// The cookies a client got, kept as RFC 6265 says: `http::store_cookies`
// adds what a response sets, `http::cookie_header` gives what a request
// sends back. A plain value, so it can live in `State` or a file.
pub struct CookieJar {
    pub cookies: List<Cookie> = [],
}

// Where and how `Http.serve` serves: `address` is the host and port to
// listen on (`0.0.0.0:8080` for every interface, port `0` for one the
// system chooses), `tls` serves HTTPS, a request body larger than
// `body_limit` bytes is answered `400`, and a request that runs longer than
// `request_timeout_ms` is answered `503`; `None` is no time limit.
pub struct HttpServer {
    pub address: String = "127.0.0.1:3000",
    pub tls: HttpTls? = None,
    pub body_limit: Int = 10485760,
    pub request_timeout_ms: Int? = None,
}

// The PEM files `Http.serve` answers HTTPS with, by path: the certificate
// chain and its private key, read again when they change on disk. With
// `client_ca` every client has to prove itself with a certificate those
// authorities signed; the request carries it in `client_cert`.
pub struct HttpTls {
    pub certificate: String,
    pub key: String,
    pub client_ca: String? = None,
}

pub fn json<T>(data: T, status: Int = 200) -> Response
pub fn html(markup: Html, status: Int = 200) -> Response
pub fn text(body: String, status: Int = 200) -> Response
pub fn bytes(data: Bytes, content_type: String = "application/octet-stream", status: Int = 200) -> Response
pub fn sse(events: List<SseEvent>) -> Response
pub fn sse_stream(producer: fn(Int) -> SseEvent?) -> Response
pub fn parse_query(query: String) -> Map<String, String>
pub fn parse_multipart(req: Request) -> Result<List<MultipartPart>, Error>
// The content type and the body of a `multipart/form-data` upload of
// `parts`, each sent with its `data`; the same parts give the same body.
pub fn build_multipart(parts: List<MultipartPart>) -> (String, Bytes)
// The content type of a file name by its extension: `report.pdf` gives
// `application/pdf`; `None` for an extension without a known type.
pub fn content_type_of(file_name: String) -> String?
// The usual extension of a content type, without the dot and whatever
// parameters follow `;`: `image/jpeg` gives `jpg`.
pub fn extension_of(content_type: String) -> String?
// The request `req` sent on to `base_url`, for a route that passes
// requests to another server: the same method, query, body and headers,
// with the path added to the path of `base_url` (`"http://api:8080/v1"` and
// `/items` give `http://api:8080/v1/items`). The headers of the connection
// (`host`, `connection`, `transfer-encoding`, `content-length`, and those
// `connection` names) stay behind, and a redirect is not followed but comes
// back as the answer. Use it with `Http.send` when the route reads or
// changes the answer, or sends with its own `timeout_ms`, `redirects` or
// `tls` (`{ ...request, timeout_ms: 5000 }`): the answer comes whole. A
// route that answers with what the server answered uses `Http.proxy`.
//
// The headers `x-forwarded-for` (the client IP of `req.remote_addr` added
// to the one `req` came with), `x-forwarded-host` (its `host`) and
// `x-forwarded-proto` (`https` when `req.secure`, else `http`) tell the
// next server who asked.
pub fn forward(req: Request, base_url: String) -> ClientRequest
// The HTTP/1.1 text of a request as it came in: request line, `host`
// first, the headers, an empty line and the body as UTF-8 (Go's
// `httputil.DumpRequest`), for a log or a test.
pub fn dump_request(req: Request) -> String
// The HTTP/1.1 text `Http.send` writes for `request` (Go's
// `httputil.DumpRequestOut`), in the order the client writes it: request
// line, the `content-length` of a body, the `user-agent`, `accept`, `host`
// and URL `authorization` the client adds unless `request` sets them, its
// headers, `accept-encoding: gzip` unless it names an encoding or a range,
// an empty line and the body as UTF-8. Names are lowercase; redirects and
// TLS are not part of it.
pub fn dump_client_request(request: ClientRequest) -> String
// The HTTP/1.1 text of a response: status line, headers, a `set-cookie`
// line per cookie, `content-length` unless a header gives it, an empty
// line and the body as UTF-8 (Go's `httputil.DumpResponse`).
pub fn dump_response(res: Response) -> String
// `jar` with the cookies the `set_cookies` of `res`, the answer to a
// request to `url` at `now_ms` (`Clock.unix_ms()`), set: a `Domain` the
// host of `url` is not in is refused, a cookie without `Path` gets the
// folder of the URL path, `Max-Age` wins over `Expires`, and one already
// expired removes the cookie of its name, domain and path. Public
// suffixes are not known: `Domain=com` is taken from `example.com`.
pub fn store_cookies(jar: CookieJar, url: String, res: Response, now_ms: Int) -> CookieJar
// The value of the `cookie` header of a request to `url` at `now_ms`: the
// unexpired cookies whose domain and path match it, `Secure` ones over
// `https` only, longer paths first; `""` when none matches.
pub fn cookie_header(jar: CookieJar, url: String, now_ms: Int) -> String
pub fn bad_request(message: String) -> Response
pub fn not_found(message: String = "Not found") -> Response
pub fn redirect(location: String, status: Int = 302) -> Response

pub capability Http {
    // Serves HTTP as `server` says and answers every request with
    // `handle`, each in a VM of its own: an `Err` of kind `Invalid`,
    // `NotFound` or `Conflict` is a 400, 404 or 409 with its message, any
    // other `Err` or runtime error a 500 whose details go to the log only.
    // Logs the address it serves on, then runs until Ctrl-C or SIGTERM,
    // which stops every server of the program, answers the requests already
    // running and returns `Ok(())`. An address that cannot be held and TLS
    // files that cannot be read are an `Err`.
    fn serve(handle: fn(Request) -> Result<Response, Error>, server: HttpServer = HttpServer {}) -> Result<(), Error>
    // The file of the folder `dir` that `req.path` names, `index.html` for
    // `/` and for a path without an extension; `None` when there is none or
    // the path leaves the folder. In a built executable `dir` is the bundled
    // copy when it names the folder given to `rsc build --static`.
    fn static_file(dir: String, req: Request) -> Response?
    // Any status is an `Ok(Response)`; `Err` is a failed connection, a
    // body that cannot be read or the timeout.
    fn get(url: String, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<Response, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // The answer is decoded into `R`, so a status outside 200-299 is an
    // `Err` whose message has the status and the body. An empty answer,
    // such as a 204, is the `()` of `R = ()`, written or inferred.
    fn post_json<T, R>(url: String, body: T, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<R, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // Like `post_json`, sent as a PUT.
    fn put_json<T, R>(url: String, body: T, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<R, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // Like `post_json`, sent as a PATCH.
    fn patch_json<T, R>(url: String, body: T, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<R, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
    // Sends `request`. Any status is an `Ok(Response)`; a body that is not
    // UTF-8 is in `raw_body`. A gzip body is decoded, without its
    // `content-encoding` and `content-length`.
    fn send(request: ClientRequest) -> Result<Response, Error>
        requires request.timeout_ms > 0 else "a timeout is a positive number of milliseconds"
        requires request.redirects >= 0 else "redirects is how many redirects are followed, 0 or more"
    // `req` sent on to `base_url` as `http::forward` sends it, answered
    // with the status and the headers of the server there as soon as they
    // come; the body follows to the client as it arrives (an SSE stream
    // event by event), not in `body`, encoded as the server there sent it
    // (a gzip body stays gzip, with its `content-encoding`). A server that cannot be reached is a
    // `502` with the cause in the log; the server gets 30 seconds to take
    // the connection and as long as it needs to answer.
    fn proxy(req: Request, base_url: String) -> Response
    // Like `get`: any status is an `Ok(Response)`.
    fn delete(url: String, headers: Map<String, String> = {}, timeout_ms: Int = 30000) -> Result<Response, Error>
        requires timeout_ms > 0 else "a timeout is a positive number of milliseconds"
}
