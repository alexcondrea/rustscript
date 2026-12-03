// expect: 3 retries
use http

pub fn main() {
    println("${http::retries()} retries")
}
