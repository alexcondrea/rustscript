// expect: [] | [] | 0
pub fn main() {
    var rounds = 0
    for _ in 5..2 {
        rounds += 1
    }
    println("${3..3} | ${5..2} | ${rounds}")
}
