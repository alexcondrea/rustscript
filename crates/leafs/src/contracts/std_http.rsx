use std/text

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
