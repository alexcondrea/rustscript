// expect: error: missing required field `name` on struct `P`
use std/json::{Json}
pub struct P { pub n: Int, pub name: String }
pub fn main() {
    let text = match json::decode<P>("{\"n\": 1}") {
        Ok(p) => "decoded ${p.n} [${p.name}]",
        Err(error) => "error: ${error.message}",
    }
    println(text)
}
