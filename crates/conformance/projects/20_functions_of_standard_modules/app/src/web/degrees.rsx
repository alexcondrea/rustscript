use std/http::{Request, Response}
use std/json
use catalog::{Degree}

pub fn create(req: Request) -> Response {
    match json::decode<Degree>(req.body) {
        Ok(degree) => http::json(degree, 201),
        Err(message) => http::bad_request(message),
    }
}

test "the body is read into a type of another module" {
    assert_eq(create(Request.post("/degrees", "{\"id\":1,\"title\":\"x\"}")).status, 201)
}
