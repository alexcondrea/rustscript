// expect error: cannot mutate immutable binding `x`
pub fn main() {
    let x = 1
    x = 2
    println("${x}")
}
