// expect: 201 {"id":7,"title":"Law"} | 400 | 64
// tests: 2
use std/http::{Request}
use std/crypto
use web

pub fn main() -> String {
    let created = web::create(Request.post("/degrees", "{\"id\":7,\"title\":\"Law\"}"))
    let rejected = web::create(Request.post("/degrees", "not json"))
    "${created.status} ${created.body} | ${rejected.status} | ${crypto::sha256(created.body).len()}"
}

test "a module answers with a function of std/http" {
    assert_eq(web::create(Request.post("/degrees", "{}")).status, 400)
}
