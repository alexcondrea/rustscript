// expect: 0
pub fn main() -> Int {
    let smallest = 0 - 9223372036854775807 - 1
    smallest % (0 - 1)
}
