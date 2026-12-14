// expect error: Int overflow in `abs`
pub fn main() {
    let smallest = -9223372036854775807 - 1
    println("${smallest.abs()}")
}
