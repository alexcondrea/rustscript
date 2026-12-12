// expect: error: field `n`: expected Int, got "seven"
use std/json::{Json}
pub struct P { pub n: Int }
pub fn main() {
    let text = match json::decode<P>("{\"n\": \"seven\"}") {
        Ok(p) => "decoded ${p.n}",
        Err(error) => "error: ${error.message}",
    }
    println(text)
}
