// expect: [0, 1, 2] | [1, 2] | true
pub fn main() -> String {
    let n = 4
    "${0..n - 1} | ${n - 3..n - 1} | ${0..2 == [0, 1]}"
}
