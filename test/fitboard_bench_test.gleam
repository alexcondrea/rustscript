import gleeunit
import gleeunit/should
import leafs/http
import leafs/sql
import app/router.{Context}

pub fn main() {
  gleeunit.main()
}

pub fn openapi_endpoint_test() {
  let db = sql.open(":memory:")
  let ctx = Context(db: db, xai_api_key: "", base_url: "http://localhost:3000")
  let req = http.test_get("/api/openapi.json")
  let res = router.handle(req, ctx)

  res.status |> should.equal(200)
}

pub fn agents_instructions_test() {
  let db = sql.open(":memory:")
  let ctx = Context(db: db, xai_api_key: "", base_url: "http://localhost:3000")
  let req = http.test_get("/agents.md")
  let res = router.handle(req, ctx)

  res.status |> should.equal(200)
}

pub fn not_found_route_test() {
  let db = sql.open(":memory:")
  let ctx = Context(db: db, xai_api_key: "", base_url: "http://localhost:3000")
  let req = http.test_get("/random/unknown/path")
  let res = router.handle(req, ctx)

  res.status |> should.equal(404)
}
