// framework/leafs/src/leafs/http.gleam
// Platform Leaf: HTTP Request/Response types, cookies, form parsing, outbound requests, and test builders.

import gleam/list
import gleam/result
import gleam/string

pub type Method {
  Get
  Post
  Patch
  Put
  Delete
  Options
  Head
  Other(String)
}

pub type Request {
  Request(
    method: Method,
    path: String,
    path_segments: List(String),
    headers: List(#(String, String)),
    query: List(#(String, String)),
    body: String,
  )
}

pub type Response {
  Response(
    status: Int,
    headers: List(#(String, String)),
    body: String,
  )
}

pub type OutboundRequest {
  OutboundRequest(
    method: Method,
    url: String,
    headers: List(#(String, String)),
    body: String,
  )
}

@external(javascript, "./http_ffi.mjs", "url_decode")
pub fn url_decode(raw: String) -> String

@external(javascript, "./http_ffi.mjs", "url_encode")
pub fn url_encode(raw: String) -> String

// Outbound request constructors (used with fx.fetch)
pub fn outbound_get(
  url: String,
  headers: List(#(String, String)),
) -> OutboundRequest {
  OutboundRequest(method: Get, url: url, headers: headers, body: "")
}

pub fn outbound_post(
  url: String,
  headers: List(#(String, String)),
  body: String,
) -> OutboundRequest {
  OutboundRequest(method: Post, url: url, headers: headers, body: body)
}

// Response constructors
pub fn text(status: Int, body: String) -> Response {
  Response(
    status: status,
    headers: [#("content-type", "text/plain; charset=utf-8")],
    body: body,
  )
}

pub fn json(status: Int, body: String) -> Response {
  Response(
    status: status,
    headers: [#("content-type", "application/json; charset=utf-8")],
    body: body,
  )
}

pub fn html(status: Int, body: String) -> Response {
  Response(
    status: status,
    headers: [#("content-type", "text/html; charset=utf-8")],
    body: body,
  )
}

pub fn redirect(to: String) -> Response {
  Response(
    status: 302,
    headers: [#("location", to)],
    body: "",
  )
}

pub fn set_header(res: Response, key: String, val: String) -> Response {
  Response(..res, headers: [#(string.lowercase(key), val), ..res.headers])
}

// Header, Origin & Query accessors
pub fn get_header(req: Request, key: String) -> Result(String, Nil) {
  let target = string.lowercase(key)
  use #(k, v) <- list.find_map(req.headers)
  case string.lowercase(k) == target {
    True -> Ok(v)
    False -> Error(Nil)
  }
}

pub fn base_url(req: Request) -> String {
  let proto =
    get_header(req, "x-forwarded-proto")
    |> result.unwrap("http")
  let host =
    get_header(req, "x-forwarded-host")
    |> result.lazy_or(fn() { get_header(req, "host") })
    |> result.unwrap("localhost:3000")
  proto <> "://" <> host
}

pub fn get_query(req: Request, key: String) -> Result(String, Nil) {
  use #(k, v) <- list.find_map(req.query)
  case k == key {
    True -> Ok(v)
    False -> Error(Nil)
  }
}

pub fn get_bearer_token(req: Request) -> Result(String, Nil) {
  use auth <- result.try(get_header(req, "authorization"))
  case string.starts_with(auth, "Bearer ") {
    True -> {
      let token = string.drop_start(auth, 7) |> string.trim
      case token {
        "" -> Error(Nil)
        _ -> Ok(token)
      }
    }
    False -> Error(Nil)
  }
}

// Form parsing (application/x-www-form-urlencoded)
pub fn parse_form(body: String) -> List(#(String, String)) {
  case string.trim(body) {
    "" -> []
    trimmed ->
      trimmed
      |> string.split("&")
      |> list.filter_map(fn(pair) {
        case string.split_once(pair, "=") {
          Ok(#(k, v)) -> Ok(#(url_decode(k), url_decode(v)))
          Error(Nil) ->
            case pair {
              "" -> Error(Nil)
              k -> Ok(#(url_decode(k), ""))
            }
        }
      })
  }
}

pub fn get_form_field(req: Request, key: String) -> Result(String, Nil) {
  let fields = parse_form(req.body)
  use #(k, v) <- list.find_map(fields)
  case k == key {
    True -> Ok(v)
    False -> Error(Nil)
  }
}

// Cookie helpers
pub fn get_cookie(req: Request, name: String) -> Result(String, Nil) {
  use cookie_header <- result.try(get_header(req, "cookie"))
  cookie_header
  |> string.split(";")
  |> list.find_map(fn(part) {
    let trimmed = string.trim(part)
    case string.split_once(trimmed, "=") {
      Ok(#(k, v)) ->
        case string.trim(k) == name {
          True -> Ok(url_decode(string.trim(v)))
          False -> Error(Nil)
        }
      Error(Nil) -> Error(Nil)
    }
  })
}

pub fn set_cookie(res: Response, name: String, val: String) -> Response {
  let cookie_val =
    name <> "=" <> url_encode(val) <> "; Path=/; HttpOnly; SameSite=Lax"
  set_header(res, "set-cookie", cookie_val)
}

pub fn clear_cookie(res: Response, name: String) -> Response {
  let cookie_val = name <> "=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax"
  set_header(res, "set-cookie", cookie_val)
}

// In-memory test request builders
pub fn test_get(path: String) -> Request {
  build_request(Get, path, "", [])
}

pub fn test_post(path: String, body: String) -> Request {
  build_request(Post, path, body, [#("content-type", "application/json")])
}

pub fn test_post_form(path: String, fields: List(#(String, String))) -> Request {
  let encoded =
    fields
    |> list.map(fn(pair) {
      let #(k, v) = pair
      url_encode(k) <> "=" <> url_encode(v)
    })
    |> string.join("&")
  build_request(Post, path, encoded, [
    #("content-type", "application/x-www-form-urlencoded"),
  ])
}

pub fn test_patch(path: String, body: String) -> Request {
  build_request(Patch, path, body, [#("content-type", "application/json")])
}

pub fn test_with_header(req: Request, key: String, val: String) -> Request {
  Request(..req, headers: [#(key, val), ..req.headers])
}

pub fn test_with_bearer(req: Request, token: String) -> Request {
  test_with_header(req, "authorization", "Bearer " <> token)
}

pub fn test_with_cookie(req: Request, name: String, val: String) -> Request {
  test_with_header(req, "cookie", name <> "=" <> url_encode(val))
}

fn build_request(
  method: Method,
  raw_path: String,
  body: String,
  headers: List(#(String, String)),
) -> Request {
  let #(clean_path, query_str) = case string.split_once(raw_path, "?") {
    Ok(#(p, q)) -> #(p, q)
    Error(Nil) -> #(raw_path, "")
  }
  let segments =
    clean_path
    |> string.split("/")
    |> list.filter(fn(s) { s != "" })

  let query_params = parse_form(query_str)

  Request(
    method: method,
    path: clean_path,
    path_segments: segments,
    headers: headers,
    query: query_params,
    body: body,
  )
}
