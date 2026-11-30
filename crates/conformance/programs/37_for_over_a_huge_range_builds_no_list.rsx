// expect: 3
pub fn main() -> Int {
    var last = 0
    for i in 0..9000000000000000000 {
        if i == 3 { break }
        last = i + 1
    }
    last
}
