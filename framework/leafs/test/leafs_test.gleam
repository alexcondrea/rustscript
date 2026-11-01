// framework/leafs/test/leafs_test.gleam
// Standalone contract test suite for all framework Leafs.

import gleam/list
import gleam/option.{None, Some}
import gleeunit
import gleeunit/should
import leafs/crypto
import leafs/fx
import leafs/http
import leafs/json
import leafs/sql
import leafs/ui

pub fn main() {
  gleeunit.main()
}

pub fn http_contract_test() {
  let req =
    http.test_post_form("/login", [
      #("email", "alice@example.com"),
      #("name", "Alice Smith"),
    ])
    |> http.test_with_cookie("session_id", "sec_123")
    |> http.test_with_bearer("tok_abc")
    |> http.test_with_header("host", "fitboard.example")
    |> http.test_with_header("x-forwarded-proto", "https")

  http.get_form_field(req, "email") |> should.equal(Ok("alice@example.com"))
  http.get_form_field(req, "name") |> should.equal(Ok("Alice Smith"))
  http.get_cookie(req, "session_id") |> should.equal(Ok("sec_123"))
  http.get_bearer_token(req) |> should.equal(Ok("tok_abc"))
  http.base_url(req) |> should.equal("https://fitboard.example")
}

pub fn sql_and_batch_transaction_contract_test() {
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
      "CREATE TABLE jobs (id TEXT PRIMARY KEY, title TEXT); CREATE TABLE reqs (job_id TEXT, text TEXT);",
    )
    use batch_res <- fx.sql_batch([
      sql.statement("INSERT INTO jobs VALUES (?, ?)", [
        sql.Text("job_1"),
        sql.Text("Engineer"),
      ]),
      sql.statement("INSERT INTO reqs VALUES (?, ?)", [
        sql.Text("job_1"),
        sql.Text("Gleam"),
      ]),
      sql.statement("INSERT INTO reqs VALUES (?, ?)", [
        sql.Text("job_1"),
        sql.Text("SQLite"),
      ]),
    ])
    use rows_res <- fx.sql_query("SELECT text FROM reqs WHERE job_id = ?", [
      sql.Text("job_1"),
    ])
    use secret_opt <- fx.env("API_SECRET")
    use fetch_res <- fx.fetch(http.outbound_get("https://example.com/api", []))
    use _ <- fx.log("Tested batch and fetch")
    fx.done(#(batch_res, rows_res, secret_opt, fetch_res))
  }

  let #(batch_res, rows_res, secret_opt, fetch_res) =
    fx.run_world(program, world)
  batch_res |> should.equal(Ok(3))
  secret_opt |> should.equal(Some("top_secret"))

  let assert Ok(rows) = rows_res
  list.length(rows) |> should.equal(2)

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
      #("missing", json.array([json.string("company"), json.string("reqs")])),
    ])
    |> json.to_string

  let assert Ok(parsed) = json.parse(encoded)
  json.get_string(parsed, "title") |> should.equal(Ok("Engineer"))
  json.get_int(parsed, "count") |> should.equal(Ok(3))
  json.get_optional_string(parsed, "count") |> should.equal(None)

  let assert Ok(missing_vals) = json.get_list(parsed, "missing")
  let decoded_strings = list.filter_map(missing_vals, json.as_string)
  decoded_strings |> should.equal(["company", "reqs"])

  // Top-level array decoding
  let assert Ok(top_arr_val) = json.parse("[10, 20, 30]")
  let assert Ok(top_items) = json.as_list(top_arr_val)
  list.filter_map(top_items, json.as_int) |> should.equal([10, 20, 30])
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
