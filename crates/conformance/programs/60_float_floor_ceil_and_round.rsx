// expect: 2 3 -3 -2 3 -3 7 7 2
pub fn main() -> String {
    let up = 2.5
    let down = 0.0 - 2.5
    let whole = 7.0
    "${up.floor()} ${up.ceil()} ${down.floor()} ${down.ceil()} ${up.round()} ${down.round()} ${whole.floor()} ${whole.ceil()} ${Int.from_float(up)}"
}
