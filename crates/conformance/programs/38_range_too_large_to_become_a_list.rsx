// expect error: range `0..9000000000000000000` has 9000000000000000000 elements; as a list it may have at most 10000000 (a `for` loop over a range builds no list)
pub fn main() {
    let numbers = 0..9000000000000000000
    println("${numbers.len()}")
}
