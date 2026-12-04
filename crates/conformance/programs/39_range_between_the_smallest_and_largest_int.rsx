// expect: 2
pub fn main() {
    var rounds = 0
    for _ in -9223372036854775807..9223372036854775807 {
        if rounds == 2 { break }
        rounds += 1
    }
    println("${rounds}")
}
