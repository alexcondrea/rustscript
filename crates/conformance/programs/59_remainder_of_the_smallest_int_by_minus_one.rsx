// expect: 0
pub fn main() {
    let smallest = 0 - 9223372036854775807 - 1
    println("${smallest % (0 - 1)}")
}
