// test/app_bench_test.gleam
// Main test suite: Starter Router tests + Leaf Contract tests + Compiled Rosetta Stone Cheat-Sheet.

import app/router
import gleam/int
import gleam/list
import gleam/option.{None, Some}
import gleam/result
import gleeunit
import gleeunit/should
import leafs/crypto
import leafs/fx.{type Effect}
import leafs/http.{Get, Post}
import leafs/json
import leafs/sql
import leafs/ui

pub fn main() {
  gleeunit.main()
}

// ============================================================================
// 1. Starter App Router Tests
// ============================================================================

pub fn starter_home_route_test() {
  let world = fx.default_world(sql.open(":memory:"))
  let res = fx.run_world(router.handle(http.test_get("/")), world)
  res.status |> should.equal(200)
}

pub fn starter_health_route_test() {
  let world = fx.default_world(sql.open(":memory:"))
  let res = fx.run_world(router.handle(http.test_get("/health")), world)
  res.status |> should.equal(200)
  res.body |> should.equal("{\"status\":\"ok\"}")
}

pub fn starter_not_found_route_test() {
  let world = fx.default_world(sql.open(":memory:"))
  let res = fx.run_world(router.handle(http.test_get("/does-not-exist")), world)
  res.status |> should.equal(404)
}

// ============================================================================
// 2. Leaf Contract Tests (http, sql, crypto, json, ui, fx)
// ============================================================================

pub fn http_form_and_cookie_contract_test() {
  let req =
    http.test_post_form("/login", [
      #("email", "alice@example.com"),
      #("name", "Alice Smith"),
    ])
    |> http.test_with_cookie("session_id", "sec_123")
    |> http.test_with_bearer("tok_abc")

  http.get_form_field(req, "email") |> should.equal(Ok("alice@example.com"))
  http.get_form_field(req, "name") |> should.equal(Ok("Alice Smith"))
  http.get_cookie(req, "session_id") |> should.equal(Ok("sec_123"))
  http.get_bearer_token(req) |> should.equal(Ok("tok_abc"))
}

pub fn sql_and_fx_contract_test() {
  let db = sql.open(":memory:")
  let world =
    fx.default_world(db)
    |> fx.with_env("API_SECRET", "top_secret")
    |> fx.with_fake_fetch(fn(outbound) {
      Ok(http.json(
        200,
        json.object([#("echo_url", json.string(outbound.url))])
          |> json.to_string,
      ))
    })

  let program = {
    use _ <- fx.sql_exec(
      "CREATE TABLE items (id TEXT PRIMARY KEY, qty INT, note TEXT);",
    )
    use _ <- fx.sql_run("INSERT INTO items VALUES (?, ?, ?)", [
      sql.Text("itm_1"),
      sql.Int(42),
      sql.Null,
    ])
    use rows_res <- fx.sql_query("SELECT id, qty, note FROM items WHERE id = ?", [
      sql.Text("itm_1"),
    ])
    use secret_opt <- fx.env("API_SECRET")
    use fetch_res <- fx.fetch(http.outbound_get("https://example.com/api", []))
    fx.done(#(rows_res, secret_opt, fetch_res))
  }

  let #(rows_res, secret_opt, fetch_res) = fx.run_world(program, world)
  secret_opt |> should.equal(Some("top_secret"))

  let assert Ok([row]) = rows_res
  sql.get_string(row, "id") |> should.equal(Ok("itm_1"))
  sql.get_int(row, "qty") |> should.equal(Ok(42))
  sql.get_optional_string(row, "note") |> should.equal(None)

  let assert Ok(resp) = fetch_res
  resp.status |> should.equal(200)
}

pub fn crypto_contract_test() {
  let hash = crypto.sha256("hello")
  hash
  |> should.equal(
    "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
  )

  let pw_hash = crypto.hash_password("hunter2")
  crypto.verify_password("hunter2", pw_hash) |> should.be_true()
  crypto.verify_password("wrong", pw_hash) |> should.be_false()
}

pub fn json_contract_test() {
  let encoded =
    json.object([
      #("title", json.string("Engineer")),
      #("count", json.int(3)),
      #("tags", json.array([json.string("gleam"), json.string("bun")])),
    ])
    |> json.to_string

  let assert Ok(parsed) = json.parse(encoded)
  json.get_string(parsed, "title") |> should.equal(Ok("Engineer"))
  json.get_int(parsed, "count") |> should.equal(Ok(3))
  json.get_optional_string(parsed, "count") |> should.equal(None)
  let assert Ok(tags) = json.get_list(parsed, "tags")
  list.length(tags) |> should.equal(2)
}

pub fn ui_contract_test() {
  let view =
    ui.page_shell(
      "Dashboard",
      "Acme",
      [#("Home", "/"), #("Items", "/items")],
      "/items",
      ui.div([ui.class("card"), ui.hx_get("/items")], [
        ui.h1([], [ui.text("Items <List>")]),
      ]),
    )
  let html_str = ui.render(view)
  should.be_true(html_str != "")
}

// ============================================================================
// 3. Compiled Rosetta Stone Examples (Verified in CI so docs never drift!)
// ============================================================================

pub type Priority {
  Low
  Medium
  High
}

pub type Task {
  Task(id: String, title: String, priority: Priority)
}

pub fn score_task(task: Task) -> Int {
  case task.priority {
    Low -> 10
    Medium -> 20
    High -> 50
  }
}

pub fn total_score(tasks: List(Task)) -> Int {
  tasks
  |> list.map(score_task)
  |> int.sum
}

pub fn create_task(title: String) -> Task {
  let id = "tsk_123"
  Task(id: id, title: title, priority: Medium)
}

pub fn parse_input(raw: String) -> Result(Task, String) {
  use payload <- result.try(
    json.parse(raw) |> result.replace_error("Invalid JSON"),
  )
  use title <- result.try(
    json.get_string(payload, "title")
    |> result.replace_error("Missing title"),
  )
  Ok(create_task(title))
}

pub fn rosetta_stone_examples_test() {
  let res = parse_input("{\"title\":\"Write tests\"}")
  let assert Ok(task) = res
  total_score([task]) |> should.equal(20)
  parse_input("{}") |> should.equal(Error("Missing title"))

  let req = http.test_post("/tasks", "{\"title\":\"Ship\"}")
  let effect: Effect(http.Response) = case req.method, req.path_segments {
    Post, ["tasks"] -> {
      use task <- fx.try(parse_input(req.body), fn(msg) {
        http.json(
          422,
          json.object([#("error", json.string(msg))]) |> json.to_string,
        )
      })
      fx.done(
        http.json(
          201,
          json.object([#("id", json.string(task.id))]) |> json.to_string,
        ),
      )
    }
    Get, _ -> fx.done(http.text(200, "ok"))
    _, _ -> fx.done(http.text(404, "not found"))
  }

  let world = fx.default_world(sql.open(":memory:"))
  let response = fx.run_world(effect, world)
  response.status |> should.equal(201)
}
