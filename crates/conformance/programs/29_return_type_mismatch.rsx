// expect error: type mismatch: expected `Int`, found `String`
fn name() -> Int { "text" }
pub fn main() {
    println("${name()}")
}
