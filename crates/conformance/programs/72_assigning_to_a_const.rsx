// expect error: `MAX` is a `const`
const MAX: Int = 1
pub fn main() {
    MAX = 2
    println("${MAX}")
}
