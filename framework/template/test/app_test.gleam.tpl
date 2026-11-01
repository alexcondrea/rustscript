// test/__APP_NAME___test.gleam
// Application unit tests using fx.run_world (deterministic, zero network calls).

import app/router
import gleeunit
import gleeunit/should
import leafs/fx
import leafs/http
import leafs/sql

pub fn main() {
  gleeunit.main()
}

pub fn home_route_test() {
  let world = fx.default_world(sql.open(":memory:"))
  let res = fx.run_world(router.handle(http.test_get("/")), world)
  res.status |> should.equal(200)
}

pub fn health_route_test() {
  let world = fx.default_world(sql.open(":memory:"))
  let res = fx.run_world(router.handle(http.test_get("/health")), world)
  res.status |> should.equal(200)
  res.body |> should.equal("{\"status\":\"ok\"}")
}

pub fn not_found_route_test() {
  let world = fx.default_world(sql.open(":memory:"))
  let res = fx.run_world(router.handle(http.test_get("/does-not-exist")), world)
  res.status |> should.equal(404)
}
