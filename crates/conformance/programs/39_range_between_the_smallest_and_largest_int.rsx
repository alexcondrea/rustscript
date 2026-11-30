// expect: 2
pub fn main() -> Int {
    var rounds = 0
    for i in -9223372036854775807..9223372036854775807 {
        if rounds == 2 { break }
        rounds += 1
    }
    rounds
}
