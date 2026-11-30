// expect error: Int overflow in `+`
pub fn main() -> String {
    let big = 9223372036854775807
    "${big + 1}"
}
