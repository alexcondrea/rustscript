// expect error: cannot mutate immutable binding `x`
pub fn main() -> String {
    let x = 1
    x = 2
    "${x}"
}
