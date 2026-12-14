// expect error: cannot use `?` on `Int?` in function `parse` returning `Int`
fn parse(raw: String) -> Int {
    let n = Int.parse(raw)?
    n
}
pub fn main() {
    println("${parse("x")}")
}
