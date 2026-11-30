// expect: [] | [] | 0
pub fn main() -> String {
    var rounds = 0
    for i in 5..2 {
        rounds += 1
    }
    "${3..3} | ${5..2} | ${rounds}"
}
