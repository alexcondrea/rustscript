// expect: 2 3 -3 -2 7 7 -1 0 0 1
pub fn main() {
    let up = 2.5d
    let down = 0d - 2.5d
    let whole = 7.00d
    let tiny = -0.000000000000000000000000000000000000000001d
    let small = 0.000000000000000000000000000000000000000001d
    println("${up.floor()} ${up.ceil()} ${down.floor()} ${down.ceil()} ${whole.floor()} ${whole.ceil()} ${tiny.floor()} ${tiny.ceil()} ${small.floor()} ${small.ceil()}")
}
