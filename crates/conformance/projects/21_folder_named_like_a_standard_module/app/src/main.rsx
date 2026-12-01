// expect: 3 retries
use http

pub fn main() -> String {
    "${http::retries()} retries"
}
