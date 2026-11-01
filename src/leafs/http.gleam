// src/leafs/http.gleam
// Platform Leaf: HTTP Request and Response types, constructors, and routing primitives.

import gleam/list
import gleam/string
import gleam/result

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

pub fn get_header(req: Request, key: String) -> Result(String, Nil) {
  let target = string.lowercase(key)
  use #(k, v) <- list.find_map(req.headers)
  case string.lowercase(k) == target {
    True -> Ok(v)
    False -> Error(Nil)
  }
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
    True -> Ok(string.drop_start(auth, 7) |> string.trim)
    False -> Error(Nil)
  }
}

// In-memory test request builders (sub-millisecond unit tests)
pub fn test_get(path: String) -> Request {
  build_request(Get, path, "", [])
}

pub fn test_post(path: String, body: String) -> Request {
  build_request(Post, path, body, [#("content-type", "application/json")])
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

fn build_request(
  method: Method,
  raw_path: String,
  body: String,
  headers: List(#(String, String)),
) -> Request {
  let parts = string.split(raw_path, "?")
  let clean_path = case parts {
    [p, ..] -> p
    [] -> raw_path
  }
  let query_str = case parts {
    [_, q, ..] -> q
    _ -> ""
  }
  let segments =
    clean_path
    |> string.split("/")
    |> list.filter(fn(s) { s != "" })

  let query_params = case query_str {
    "" -> []
    _ ->
      query_str
      |> string.split("&")
      |> list.filter_map(fn(pair) {
        case string.split(pair, "=") {
          [k, v, ..] -> Ok(#(k, v))
          [k] -> Ok(#(k, ""))
          _ -> Error(Nil)
        }
      })
  }

  Request(
    method: method,
    path: clean_path,
    path_segments: segments,
    headers: headers,
    query: query_params,
    body: body,
  )
}
