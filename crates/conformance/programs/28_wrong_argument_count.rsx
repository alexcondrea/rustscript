// expect error: `add` expects 2 arguments, found 1
fn add(a: Int, b: Int) -> Int { a + b }
pub fn main() -> String { "${add(1)}" }
