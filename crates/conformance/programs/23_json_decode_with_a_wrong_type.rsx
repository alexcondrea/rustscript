// expect: error: expected Int, got "seven"
use std/json::{Json}
pub struct P { pub n: Int }
pub fn main() -> String {
    match json::decode<P>("{\"n\": \"seven\"}") {
        Ok(p) => "decoded ${p.n}",
        Err(message) => "error: ${message}",
    }
}
