// expect error: the `Result<Int, String>` of this expression is ignored
fn risky() -> Result<Int, String> { Err("boom") }
pub fn main() {
    risky()
    println("nobody looked at the error")
}
