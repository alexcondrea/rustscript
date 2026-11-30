// expect error: the `Result<Int, String>` of this expression is ignored
fn risky() -> Result<Int, String> { Err("boom") }
pub fn main() -> String {
    risky()
    "nobody looked at the error"
}
